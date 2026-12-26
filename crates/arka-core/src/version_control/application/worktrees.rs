//! Casos de uso de worktrees (F-16.1–F-16.5).

use std::sync::Arc;

use arka_contract::{
    CreateWorktree, EnsureWorktreeColors, FileChangeDto, LockWorktree, PrunableWorktreeDto,
    PruneWorktrees, RemoveAllWorktrees, RemoveWorktree, SetWorktreeColor, SetWorktreeRepoBase,
    UnlockWorktree, VcValidateWorktreeCreate, VcWorktreeDeletePreview, VcWorktreeLocation,
    VcWorktreePrunePreview, VcWorktreeSuggestedPath, VcWorktrees, WorktreeCreateValidationDto,
    WorktreeDeletePreviewDto, WorktreeDto, WorktreeLocationDto,
};
use async_trait::async_trait;
use futures::StreamExt;

use super::ports::{BranchWriter, WorkingTreeReader, WorktreeReader, WorktreeWriter};
use crate::settings::application::SettingsStore;
use crate::shared::{AppResult, Ctx, DocumentStore, DocumentStoreExt, DomainError, Handler, fail};
use crate::version_control::domain::{
    BranchName, Worktree, WorktreeColors, WorktreeLocations, WorktreePathState, WorktreeSet,
    effective_base, ensure_destination, normalize_base, suggest_path_with_base, validate_base_dir,
    validate_worktree_path,
};

/// F-16.6: almacén de colores por ruta de worktree.
pub type WorktreeColorStore = dyn DocumentStore<WorktreeColors>;

/// F-16.7: overrides de carpeta base por ruta de repositorio.
pub type WorktreeLocationStore = dyn DocumentStore<WorktreeLocations>;

/// Cambios sin commit de un worktree; `unknown` si `git status` no se pudo leer.
struct DirtyState {
    count: u32,
    unknown: bool,
}

fn dto(
    worktree: &Worktree,
    dirty: DirtyState,
    is_offline: bool,
    color: u8,
    color_persisted: bool,
) -> WorktreeDto {
    WorktreeDto {
        path: worktree.path.clone(),
        head: worktree.head.clone(),
        branch: worktree.branch.clone(),
        is_main: worktree.is_main,
        is_locked: worktree.is_locked,
        lock_reason: worktree.lock_reason.clone(),
        is_prunable: worktree.is_prunable,
        prunable_reason: worktree.prunable_reason.clone(),
        is_detached: worktree.is_detached,
        dirty_count: dirty.count,
        status_unknown: dirty.unknown,
        is_offline,
        color,
        color_persisted,
    }
}

/// Resuelve la base efectiva con los dos documentos (global y override del repo).
async fn resolve_base(
    settings: &SettingsStore,
    locations: &WorktreeLocationStore,
    repo: &str,
) -> AppResult<(Option<String>, Option<String>, String)> {
    let global = normalize_base(settings.load().await?.worktrees_base_dir.as_deref());
    let repo_base = locations
        .load()
        .await?
        .override_for(repo)
        .map(str::to_string);
    let effective = effective_base(global.as_deref(), repo_base.as_deref(), repo);
    Ok((global, repo_base, effective))
}

/// `git status` simultáneos como máximo al listar worktrees.
const STATUS_CONCURRENCY: usize = 8;

/// F-16.1: worktrees del repositorio con el indicador de cambios sin commit.
/// F-16.6: incluye el color estable; si falta, lo resuelve sin persistir (CQRS).
pub struct WorktreesQueryHandler {
    worktrees: Arc<dyn WorktreeReader>,
    tree: Arc<dyn WorkingTreeReader>,
    colors: Arc<WorktreeColorStore>,
}

impl WorktreesQueryHandler {
    pub fn new(
        worktrees: Arc<dyn WorktreeReader>,
        tree: Arc<dyn WorkingTreeReader>,
        colors: Arc<WorktreeColorStore>,
    ) -> Self {
        Self {
            worktrees,
            tree,
            colors,
        }
    }

    /// Cambios sin commit y si la carpeta está desconectada.
    async fn dirty_state(&self, path: &str) -> (DirtyState, bool) {
        let state = |count, unknown| DirtyState { count, unknown };
        // F-16.7: si la carpeta no existe (unidad desmontada) el worktree está desconectado.
        // No se borra y no se consulta su estado: sin carpeta no hay ●.
        if matches!(
            self.worktrees.path_state(path).await,
            Ok(WorktreePathState::Missing)
        ) {
            return (state(0, false), true);
        }
        match self.tree.status(path).await {
            Ok(s) => (state(s.files.len() as u32, false), false),
            // F-16.3/F-16.8: sin estado no se puede afirmar que esté limpio.
            Err(_) => (state(0, true), false),
        }
    }
}

#[async_trait]
impl Handler<VcWorktrees> for WorktreesQueryHandler {
    async fn handle(&self, p: VcWorktrees, _ctx: &Ctx) -> AppResult<Vec<WorktreeDto>> {
        let items = self.worktrees.list(&p.repo).await?;
        let colors = self.colors.load().await?;
        let paths: Vec<String> = items.iter().map(|w| w.path.clone()).collect();
        let resolved = colors.resolve(&paths);
        // Un `git status` por worktree: en paralelo (acotado) y en el orden original.
        let pending: Vec<_> = items
            .iter()
            .zip(resolved)
            .map(|(w, resolved)| async move {
                let (dirty, is_offline) = self.dirty_state(&w.path).await;
                dto(w, dirty, is_offline, resolved.color, resolved.persisted)
            })
            .collect();
        Ok(futures::stream::iter(pending)
            .buffered(STATUS_CONCURRENCY)
            .collect()
            .await)
    }
}

/// F-16.6: persiste el primer color libre para los worktrees que aún no tienen uno.
pub struct EnsureWorktreeColorsHandler {
    worktrees: Arc<dyn WorktreeReader>,
    colors: Arc<WorktreeColorStore>,
}

impl EnsureWorktreeColorsHandler {
    pub fn new(worktrees: Arc<dyn WorktreeReader>, colors: Arc<WorktreeColorStore>) -> Self {
        Self { worktrees, colors }
    }
}

#[async_trait]
impl Handler<EnsureWorktreeColors> for EnsureWorktreeColorsHandler {
    async fn handle(&self, p: EnsureWorktreeColors, _ctx: &Ctx) -> AppResult<()> {
        let items = self.worktrees.list(&p.repo).await?;
        let paths: Vec<String> = items.iter().map(|w| w.path.clone()).collect();
        let paths = paths.clone();
        self.colors
            .update(Box::new(move |colors: &mut WorktreeColors| {
                colors.assign_defaults(&paths);
                Ok(())
            }))
            .await?;
        Ok(())
    }
}

/// F-16.6: cambia el color de un worktree existente (validado en dominio).
pub struct SetWorktreeColorHandler {
    worktrees: Arc<dyn WorktreeReader>,
    colors: Arc<WorktreeColorStore>,
}

impl SetWorktreeColorHandler {
    pub fn new(worktrees: Arc<dyn WorktreeReader>, colors: Arc<WorktreeColorStore>) -> Self {
        Self { worktrees, colors }
    }
}

#[async_trait]
impl Handler<SetWorktreeColor> for SetWorktreeColorHandler {
    async fn handle(&self, p: SetWorktreeColor, _ctx: &Ctx) -> AppResult<()> {
        let path = validate_worktree_path(&p.path)?.to_string();
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        set.require(&path)?;
        let path = path.clone();
        let color = i64::from(p.color);
        self.colors
            .update(Box::new(move |colors: &mut WorktreeColors| {
                colors.set(&path, color);
                Ok(())
            }))
            .await?;
        Ok(())
    }
}

/// F-16.7: base efectiva del repositorio (global, override o padre).
pub struct WorktreeLocationQueryHandler {
    settings: Arc<SettingsStore>,
    locations: Arc<WorktreeLocationStore>,
}

impl WorktreeLocationQueryHandler {
    pub fn new(settings: Arc<SettingsStore>, locations: Arc<WorktreeLocationStore>) -> Self {
        Self {
            settings,
            locations,
        }
    }
}

#[async_trait]
impl Handler<VcWorktreeLocation> for WorktreeLocationQueryHandler {
    async fn handle(&self, p: VcWorktreeLocation, _ctx: &Ctx) -> AppResult<WorktreeLocationDto> {
        let (global_base, repo_base, effective_base) =
            resolve_base(&*self.settings, &*self.locations, &p.repo).await?;
        Ok(WorktreeLocationDto {
            global_base,
            repo_base,
            effective_base,
        })
    }
}

/// F-16.7: guarda o elimina el override de carpeta base de un repositorio.
pub struct SetWorktreeRepoBaseHandler {
    locations: Arc<WorktreeLocationStore>,
}

impl SetWorktreeRepoBaseHandler {
    pub fn new(locations: Arc<WorktreeLocationStore>) -> Self {
        Self { locations }
    }
}

#[async_trait]
impl Handler<SetWorktreeRepoBase> for SetWorktreeRepoBaseHandler {
    async fn handle(&self, p: SetWorktreeRepoBase, _ctx: &Ctx) -> AppResult<()> {
        let repo = p.repo.trim();
        if repo.is_empty() {
            return fail(
                "worktree.invalid-repo",
                "No se pudo identificar el repositorio del worktree",
            );
        }
        let base = validate_base_dir(p.base_dir.as_deref())?;
        self.locations
            .modify(|locations| {
                match base {
                    Some(base) => locations.set(repo, &base),
                    None => locations.clear(repo),
                };
                Ok(())
            })
            .await
    }
}

/// F-16.2: carpeta sugerida para una rama, sobre la base efectiva (F-16.7).
pub struct SuggestedPathQueryHandler {
    settings: Arc<SettingsStore>,
    locations: Arc<WorktreeLocationStore>,
}

impl SuggestedPathQueryHandler {
    pub fn new(settings: Arc<SettingsStore>, locations: Arc<WorktreeLocationStore>) -> Self {
        Self {
            settings,
            locations,
        }
    }
}

#[async_trait]
impl Handler<VcWorktreeSuggestedPath> for SuggestedPathQueryHandler {
    async fn handle(&self, p: VcWorktreeSuggestedPath, _ctx: &Ctx) -> AppResult<String> {
        let base = match normalize_base(p.base.as_deref()) {
            Some(base) => base,
            None => {
                resolve_base(&*self.settings, &*self.locations, &p.repo)
                    .await?
                    .2
            }
        };
        Ok(suggest_path_with_base(&base, &p.repo, &p.branch))
    }
}

fn validate_branch_input(p: &VcValidateWorktreeCreate) -> AppResult<String> {
    let branch = BranchName::new(&p.branch)?.value().to_string();
    if p.create_branch {
        let from = p.from.as_deref().unwrap_or_default().trim();
        if from.is_empty() {
            return fail(
                "worktree.invalid-from",
                "Indica desde qué rama crear la nueva",
            );
        }
        BranchName::new(from)?;
    }
    Ok(branch)
}

/// F-16.5: validación en vivo de rama y carpeta destino.
pub struct ValidateWorktreeCreateHandler {
    worktrees: Arc<dyn WorktreeReader>,
    settings: Arc<SettingsStore>,
    locations: Arc<WorktreeLocationStore>,
}

impl ValidateWorktreeCreateHandler {
    pub fn new(
        worktrees: Arc<dyn WorktreeReader>,
        settings: Arc<SettingsStore>,
        locations: Arc<WorktreeLocationStore>,
    ) -> Self {
        Self {
            worktrees,
            settings,
            locations,
        }
    }
}

#[async_trait]
impl Handler<VcValidateWorktreeCreate> for ValidateWorktreeCreateHandler {
    async fn handle(
        &self,
        p: VcValidateWorktreeCreate,
        _ctx: &Ctx,
    ) -> AppResult<WorktreeCreateValidationDto> {
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        let base = match normalize_base(p.base.as_deref()) {
            Some(base) => base,
            None => {
                resolve_base(&*self.settings, &*self.locations, &p.repo)
                    .await?
                    .2
            }
        };
        let suggested_path = suggest_path_with_base(&base, &p.repo, &p.branch);

        let (branch_valid, branch_error, branch_in_use_path) = match validate_branch_input(&p) {
            Err(e) => (false, Some(e.message), None),
            Ok(branch) => match set.ensure_branch_free(&branch) {
                Ok(()) => (true, None, None),
                Err(e) => (
                    false,
                    Some(e.message),
                    set.find_branch(&branch).map(|w| w.path.clone()),
                ),
            },
        };

        let (path_valid, path_error) = match validate_worktree_path(&p.path) {
            Err(e) => (false, Some(e.message)),
            Ok(path) => match self.worktrees.path_state(path).await {
                Err(e) => (false, Some(e.message)),
                Ok(state) => match ensure_destination(state, path) {
                    Ok(()) => (true, None),
                    Err(e) => (false, Some(e.message)),
                },
            },
        };

        Ok(WorktreeCreateValidationDto {
            valid: branch_valid && path_valid,
            branch_valid,
            branch_error,
            path_valid,
            path_error,
            branch_in_use_path,
            suggested_path,
        })
    }
}

/// F-16.2: crea el worktree (rama existente o nueva desde otra).
pub struct CreateWorktreeHandler {
    worktrees: Arc<dyn WorktreeReader>,
    writer: Arc<dyn WorktreeWriter>,
}

impl CreateWorktreeHandler {
    pub fn new<T: WorktreeReader + WorktreeWriter + 'static>(worktrees: Arc<T>) -> Self {
        let reader: Arc<dyn WorktreeReader> = worktrees.clone();
        let writer: Arc<dyn WorktreeWriter> = worktrees;
        Self {
            worktrees: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<CreateWorktree> for CreateWorktreeHandler {
    async fn handle(&self, p: CreateWorktree, _ctx: &Ctx) -> AppResult<()> {
        let branch = BranchName::new(&p.branch)?.value().to_string();
        let from = if p.create_branch {
            let raw = p.from.as_deref().unwrap_or_default().trim();
            if raw.is_empty() {
                return fail(
                    "worktree.invalid-from",
                    "Indica desde qué rama crear la nueva",
                );
            }
            Some(BranchName::new(raw)?.value().to_string())
        } else {
            None
        };
        let path = validate_worktree_path(&p.path)?.to_string();

        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        set.ensure_branch_free(&branch)?;
        let state = self.worktrees.path_state(&path).await?;
        ensure_destination(state, &path)?;

        let reference = from.as_deref().unwrap_or(&branch);
        self.writer
            .add(
                &p.repo,
                &path,
                reference,
                p.create_branch.then_some(branch.as_str()),
            )
            .await
    }
}

/// F-16.3: cambios que se perderían y si la rama se puede borrar con seguridad.
pub struct WorktreeDeletePreviewHandler {
    worktrees: Arc<dyn WorktreeReader>,
    tree: Arc<dyn WorkingTreeReader>,
}

impl WorktreeDeletePreviewHandler {
    pub fn new(worktrees: Arc<dyn WorktreeReader>, tree: Arc<dyn WorkingTreeReader>) -> Self {
        Self { worktrees, tree }
    }
}

#[async_trait]
impl Handler<VcWorktreeDeletePreview> for WorktreeDeletePreviewHandler {
    async fn handle(
        &self,
        p: VcWorktreeDeletePreview,
        _ctx: &Ctx,
    ) -> AppResult<WorktreeDeletePreviewDto> {
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        let target = set.ensure_removable(&p.path)?.clone();
        // F-16.3: si el estado no se puede leer, el borrado exigirá forzar; se avisa en el wizard.
        let (dirty_files, status_unknown): (Vec<FileChangeDto>, bool) =
            match self.tree.status(&target.path).await {
                Ok(s) => (s.files, false),
                Err(_) => (Vec::new(), true),
            };
        let branch_merged = match target.branch.as_deref() {
            Some(branch) => self.worktrees.is_branch_merged(&p.repo, branch).await?,
            None => false,
        };
        Ok(WorktreeDeletePreviewDto {
            path: target.path,
            branch: target.branch,
            dirty_files,
            status_unknown,
            branch_merged,
            is_locked: target.is_locked,
        })
    }
}

/// F-16.3: elimina un worktree; solo borra su rama si está mergeada.
pub struct RemoveWorktreeHandler {
    worktrees: Arc<dyn WorktreeReader>,
    writer: Arc<dyn WorktreeWriter>,
    tree: Arc<dyn WorkingTreeReader>,
    branches: Arc<dyn BranchWriter>,
}

impl RemoveWorktreeHandler {
    pub fn new<T: WorktreeReader + WorktreeWriter + 'static>(
        worktrees: Arc<T>,
        tree: Arc<dyn WorkingTreeReader>,
        branches: Arc<dyn BranchWriter>,
    ) -> Self {
        let reader: Arc<dyn WorktreeReader> = worktrees.clone();
        let writer: Arc<dyn WorktreeWriter> = worktrees;
        Self {
            worktrees: reader,
            writer,
            tree,
            branches,
        }
    }
}

#[async_trait]
impl Handler<RemoveWorktree> for RemoveWorktreeHandler {
    async fn handle(&self, p: RemoveWorktree, ctx: &Ctx) -> AppResult<()> {
        use arka_contract::remove_worktree_phase as phase;
        ctx.emit(phase::CHECK);
        let path = validate_worktree_path(&p.path)?.to_string();
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        let target = set.ensure_removable(&path)?.clone();
        ctx.emit(phase::STATUS);
        ensure_safe_to_remove(&*self.worktrees, &*self.tree, &target, p.force).await?;

        let branch = target.branch.clone();
        if p.delete_branch && branch.is_some() {
            ctx.emit(phase::MERGED);
        }
        if p.delete_branch
            && let Some(branch) = branch.as_deref()
            && !self.worktrees.is_branch_merged(&p.repo, branch).await?
        {
            return fail(
                "worktree.branch-not-merged",
                "La rama no está mergeada; no se puede borrar con seguridad.",
            );
        }

        ctx.emit(phase::REMOVE);
        self.writer.remove(&p.repo, &path, p.force).await?;
        if p.delete_branch
            && let Some(branch) = branch
        {
            ctx.emit(phase::BRANCH);
            self.branches.delete(&p.repo, &branch, false).await?;
        }
        Ok(())
    }
}

/// F-16.3/F-16.8: reglas comunes para eliminar un worktree con seguridad. Falla si está
/// bloqueado, si su carpeta no está disponible o, sin `force`, si tiene cambios sin commit o no
/// se puede leer su estado (nunca se da por limpio un worktree que no se ha podido comprobar).
async fn ensure_safe_to_remove(
    worktrees: &dyn WorktreeReader,
    tree: &dyn WorkingTreeReader,
    target: &Worktree,
    force: bool,
) -> AppResult<()> {
    let path = target.path.as_str();
    if target.is_locked {
        return fail(
            "worktree.locked",
            "El worktree está bloqueado. Desbloquéalo antes de eliminarlo.",
        );
    }
    if matches!(
        worktrees.path_state(path).await,
        Ok(WorktreePathState::Missing)
    ) {
        return fail(
            "worktree.offline",
            format!(
                "La carpeta {path} no está disponible (¿unidad desconectada?). No se puede eliminar el worktree mientras tanto; reconecta la unidad o usa «Limpiar huérfanos»."
            ),
        );
    }
    if force {
        return Ok(());
    }
    let dirty = match tree.status(path).await {
        Ok(status) => status.files.len(),
        Err(e) => {
            return fail(
                "worktree.status-unknown",
                format!(
                    "No se pudo comprobar si el worktree tiene cambios sin commit ({}). Marca forzar para eliminarlo igualmente.",
                    e.message
                ),
            );
        }
    };
    if dirty > 0 {
        return fail(
            "worktree.dirty",
            format!("Este worktree tiene {dirty} cambios sin commit. Marca forzar para perderlos."),
        );
    }
    Ok(())
}

/// Compara rutas ignorando separadores finales (`/repo` y `/repo/` son la misma carpeta).
fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches(['/', '\\']) == b.trim_end_matches(['/', '\\'])
}

/// F-16.8: elimina en una sola acción los worktrees secundarios confirmados (panel Salud).
/// Es «best effort»: solo toca las rutas de `paths` que siguen existiendo, omite las que no se
/// pueden borrar con seguridad y sigue con el resto; si alguna se omite o falla, termina con un
/// error que las enumera. Nunca toca ramas, el principal ni el worktree desde el que se invoca.
pub struct RemoveAllWorktreesHandler {
    worktrees: Arc<dyn WorktreeReader>,
    writer: Arc<dyn WorktreeWriter>,
    tree: Arc<dyn WorkingTreeReader>,
}

impl RemoveAllWorktreesHandler {
    pub fn new<T: WorktreeReader + WorktreeWriter + 'static>(
        worktrees: Arc<T>,
        tree: Arc<dyn WorkingTreeReader>,
    ) -> Self {
        let reader: Arc<dyn WorktreeReader> = worktrees.clone();
        let writer: Arc<dyn WorktreeWriter> = worktrees;
        Self {
            worktrees: reader,
            writer,
            tree,
        }
    }

    /// El worktree confirmado que se puede borrar, o el motivo por el que se omite.
    async fn removable(
        &self,
        set: &WorktreeSet,
        repo: &str,
        raw: &str,
        force: bool,
    ) -> AppResult<Worktree> {
        let path = validate_worktree_path(raw)?;
        if same_path(path, repo) {
            return fail("worktree.in-use", "es el worktree desde el que se invoca");
        }
        let target = set
            .items()
            .iter()
            .find(|w| same_path(&w.path, path))
            .ok_or_else(|| DomainError::new("worktree.not-found", "ya no existe"))?;
        let target = set.ensure_removable(&target.path)?.clone();
        ensure_safe_to_remove(&*self.worktrees, &*self.tree, &target, force).await?;
        Ok(target)
    }
}

#[async_trait]
impl Handler<RemoveAllWorktrees> for RemoveAllWorktreesHandler {
    async fn handle(&self, p: RemoveAllWorktrees, ctx: &Ctx) -> AppResult<()> {
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        let mut removed = 0usize;
        let mut skipped: Vec<String> = Vec::new();
        for raw in &p.paths {
            let target = match self.removable(&set, &p.repo, raw, p.force).await {
                Ok(target) => target,
                Err(e) => {
                    ctx.emit(format!("Omitido {raw} ({})", e.message));
                    skipped.push(format!("{raw} ({})", e.message));
                    continue;
                }
            };
            ctx.emit(format!("Eliminando {}…", target.path));
            match self.writer.remove(&p.repo, &target.path, p.force).await {
                Ok(()) => removed += 1,
                Err(e) => {
                    ctx.emit(format!("Error en {}: {}", target.path, e.message));
                    skipped.push(format!("{} ({})", target.path, e.message));
                }
            }
        }
        if skipped.is_empty() {
            return Ok(());
        }
        fail(
            "worktree.some-skipped",
            format!(
                "Se eliminaron {removed} worktrees; no se pudieron eliminar {}: {}",
                skipped.len(),
                skipped.join(", ")
            ),
        )
    }
}

/// F-16.4: bloquear un worktree con un motivo opcional.
pub struct LockWorktreeHandler {
    worktrees: Arc<dyn WorktreeReader>,
    writer: Arc<dyn WorktreeWriter>,
}

impl LockWorktreeHandler {
    pub fn new<T: WorktreeReader + WorktreeWriter + 'static>(worktrees: Arc<T>) -> Self {
        let reader: Arc<dyn WorktreeReader> = worktrees.clone();
        let writer: Arc<dyn WorktreeWriter> = worktrees;
        Self {
            worktrees: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<LockWorktree> for LockWorktreeHandler {
    async fn handle(&self, p: LockWorktree, _ctx: &Ctx) -> AppResult<()> {
        let path = validate_worktree_path(&p.path)?.to_string();
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        set.require(&path)?;
        let reason = p.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
        self.writer.lock(&p.repo, &path, reason).await
    }
}

/// F-16.4: desbloquear un worktree.
pub struct UnlockWorktreeHandler {
    worktrees: Arc<dyn WorktreeReader>,
    writer: Arc<dyn WorktreeWriter>,
}

impl UnlockWorktreeHandler {
    pub fn new<T: WorktreeReader + WorktreeWriter + 'static>(worktrees: Arc<T>) -> Self {
        let reader: Arc<dyn WorktreeReader> = worktrees.clone();
        let writer: Arc<dyn WorktreeWriter> = worktrees;
        Self {
            worktrees: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<UnlockWorktree> for UnlockWorktreeHandler {
    async fn handle(&self, p: UnlockWorktree, _ctx: &Ctx) -> AppResult<()> {
        let path = validate_worktree_path(&p.path)?.to_string();
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        set.require(&path)?;
        self.writer.unlock(&p.repo, &path).await
    }
}

/// F-16.4: qué eliminaría `git worktree prune`.
pub struct WorktreePrunePreviewHandler {
    worktrees: Arc<dyn WorktreeReader>,
}

impl WorktreePrunePreviewHandler {
    pub fn new(worktrees: Arc<dyn WorktreeReader>) -> Self {
        Self { worktrees }
    }
}

#[async_trait]
impl Handler<VcWorktreePrunePreview> for WorktreePrunePreviewHandler {
    async fn handle(
        &self,
        p: VcWorktreePrunePreview,
        _ctx: &Ctx,
    ) -> AppResult<Vec<PrunableWorktreeDto>> {
        let set = WorktreeSet::new(self.worktrees.list(&p.repo).await?);
        Ok(set
            .prunable()
            .into_iter()
            .map(|w| PrunableWorktreeDto {
                path: w.path.clone(),
                reason: w.prunable_reason.clone(),
            })
            .collect())
    }
}

/// F-16.4: `git worktree prune`.
pub struct PruneWorktreesHandler {
    worktrees: Arc<dyn WorktreeWriter>,
}

impl PruneWorktreesHandler {
    pub fn new(worktrees: Arc<dyn WorktreeWriter>) -> Self {
        Self { worktrees }
    }
}

#[async_trait]
impl Handler<PruneWorktrees> for PruneWorktreesHandler {
    async fn handle(&self, p: PruneWorktrees, _ctx: &Ctx) -> AppResult<()> {
        self.worktrees.prune(&p.repo).await
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::*;
    use std::sync::Arc;

    use futures::executor::block_on;

    use super::*;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::shared::{DocumentStore, InMemoryDocumentStore};
    use crate::version_control::application::fakes::{
        FakeBranches, FakeWorkingTree, FakeWorktrees,
    };
    use crate::version_control::domain::{Worktree, WorktreeColors, WorktreePathState};

    fn colors_store() -> Arc<InMemoryDocumentStore<WorktreeColors>> {
        Arc::new(InMemoryDocumentStore::new(WorktreeColors::default()))
    }

    fn settings_store() -> Arc<InMemoryDocumentStore<AppSettingsDto>> {
        Arc::new(InMemoryDocumentStore::new(AppSettingsDto::default()))
    }

    fn locations_store() -> Arc<InMemoryDocumentStore<WorktreeLocations>> {
        Arc::new(InMemoryDocumentStore::new(WorktreeLocations::default()))
    }

    fn validate_handler(worktrees: Arc<FakeWorktrees>) -> ValidateWorktreeCreateHandler {
        ValidateWorktreeCreateHandler::new(worktrees, settings_store(), locations_store())
    }

    fn suggested_handler() -> SuggestedPathQueryHandler {
        SuggestedPathQueryHandler::new(settings_store(), locations_store())
    }

    fn wt(path: &str, branch: Option<&str>, is_main: bool) -> Worktree {
        Worktree {
            path: path.into(),
            head: "abc1234".into(),
            branch: branch.map(str::to_string),
            is_main,
            is_locked: false,
            lock_reason: None,
            is_prunable: false,
            prunable_reason: None,
            is_detached: branch.is_none(),
        }
    }

    fn base_set() -> Vec<Worktree> {
        vec![
            wt("/repo", Some("main"), true),
            wt("/repo-wt", Some("feature/x"), false),
        ]
    }

    fn validate(
        branch: &str,
        from: Option<&str>,
        path: &str,
        create_branch: bool,
    ) -> VcValidateWorktreeCreate {
        VcValidateWorktreeCreate {
            repo: "/repo".into(),
            branch: branch.into(),
            from: from.map(str::to_string),
            path: path.into(),
            create_branch,
            base: None,
        }
    }

    fn file(path: &str) -> FileChangeDto {
        FileChangeDto {
            path: path.into(),
            original_path: None,
            index: FileState::Unmodified,
            worktree: FileState::Modified,
        }
    }

    // ── F-16.1 ──

    #[test]
    fn f_16_1_lista_worktrees_con_rama_principal_y_cambios() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file("a"), file("b")];
        let list = run(
            &WorktreesQueryHandler::new(ws, tree, colors_store()),
            VcWorktrees {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].is_main);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[1].path, "/repo-wt");
        assert_eq!(list[1].dirty_count, 2);
        assert!(!list[1].is_detached);
        assert_eq!((list[0].color, list[0].color_persisted), (0, false));
        assert_eq!((list[1].color, list[1].color_persisted), (1, false));
        assert!(list.iter().all(|w| !w.is_offline));
    }

    #[test]
    fn f_16_1_si_no_se_puede_leer_el_estado_lo_marca_como_desconocido() {
        struct FailingTree;
        #[async_trait]
        impl WorkingTreeReader for FailingTree {
            async fn status(&self, _repo: &str) -> AppResult<super::super::ports::RepoStatus> {
                fail("git.not-a-repository", "no existe")
            }
            async fn diff(&self, _: &str, _: &str, _: bool) -> AppResult<String> {
                Ok(String::new())
            }
            async fn staged_diff(&self, _: &str) -> AppResult<String> {
                Ok(String::new())
            }
            async fn unstaged_diff(&self, _: &str) -> AppResult<String> {
                Ok(String::new())
            }
        }
        let list = run(
            &WorktreesQueryHandler::new(
                Arc::new(FakeWorktrees::new(vec![wt("/missing", Some("x"), false)])),
                Arc::new(FailingTree),
                colors_store(),
            ),
            VcWorktrees {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert_eq!(list[0].dirty_count, 0);
        assert!(list[0].status_unknown);
        assert!(!list[0].is_offline);
    }

    #[test]
    fn f_16_1_los_estados_se_consultan_en_paralelo_y_en_orden() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        #[derive(Default)]
        struct SlowTree {
            running: AtomicUsize,
            peak: AtomicUsize,
        }
        #[async_trait]
        impl WorkingTreeReader for SlowTree {
            async fn status(&self, repo: &str) -> AppResult<super::super::ports::RepoStatus> {
                let running = self.running.fetch_add(1, Ordering::SeqCst) + 1;
                self.peak.fetch_max(running, Ordering::SeqCst);
                // Cede el turno una vez, como haría un proceso de git.
                let mut yielded = false;
                futures::future::poll_fn(|cx| {
                    if yielded {
                        return std::task::Poll::Ready(());
                    }
                    yielded = true;
                    cx.waker().wake_by_ref();
                    std::task::Poll::Pending
                })
                .await;
                self.running.fetch_sub(1, Ordering::SeqCst);
                Ok(super::super::ports::RepoStatus {
                    files: vec![file("a"); repo.len() - "/w".len()],
                    ..Default::default()
                })
            }
            async fn diff(&self, _: &str, _: &str, _: bool) -> AppResult<String> {
                Ok(String::new())
            }
            async fn staged_diff(&self, _: &str) -> AppResult<String> {
                Ok(String::new())
            }
            async fn unstaged_diff(&self, _: &str) -> AppResult<String> {
                Ok(String::new())
            }
        }
        let items: Vec<_> = (0..20)
            .map(|n| wt(&format!("/w{}", "x".repeat(n)), None, false))
            .collect();
        let tree = Arc::new(SlowTree::default());
        let list = run(
            &WorktreesQueryHandler::new(
                Arc::new(FakeWorktrees::new(items)),
                tree.clone(),
                colors_store(),
            ),
            VcWorktrees { repo: "/w".into() },
        )
        .unwrap();
        let counts: Vec<u32> = list.iter().map(|w| w.dirty_count).collect();
        assert_eq!(counts, (0..20).collect::<Vec<u32>>());
        let peak = tree.peak.load(Ordering::SeqCst);
        assert!((2..=8).contains(&peak), "{peak}");
    }

    #[test]
    fn f_16_1_un_worktree_desconectado_no_tiene_estado_desconocido() {
        let list = run(
            &WorktreesQueryHandler::new(
                Arc::new(FakeWorktrees {
                    offline_paths: vec!["/repo-wt".into()],
                    ..FakeWorktrees::new(base_set())
                }),
                Arc::new(FakeWorkingTree::new()),
                colors_store(),
            ),
            VcWorktrees {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert!(list.iter().all(|w| !w.status_unknown));
    }

    // ── F-16.6 Color estable por worktree ──

    #[test]
    fn f_16_6_la_query_resuelve_colores_sin_mutar_el_almacen() {
        let colors = colors_store();
        let list = run(
            &WorktreesQueryHandler::new(
                Arc::new(FakeWorktrees::new(base_set())),
                Arc::new(FakeWorkingTree::new()),
                colors.clone(),
            ),
            VcWorktrees {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert_eq!(list.iter().map(|w| w.color).collect::<Vec<_>>(), [0, 1]);
        assert!(list.iter().all(|w| !w.color_persisted));
        assert_eq!(
            block_on(colors.load()).unwrap().color_of("/repo"),
            None,
            "la query no guarda"
        );
    }

    #[test]
    fn f_16_6_el_command_persiste_los_defaults_y_es_idempotente() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let colors = colors_store();
        let handler = EnsureWorktreeColorsHandler::new(ws.clone(), colors.clone());
        run(
            &handler,
            EnsureWorktreeColors {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        let saved = block_on(colors.load()).unwrap();
        assert_eq!(saved.color_of("/repo"), Some(0));
        assert_eq!(saved.color_of("/repo-wt"), Some(1));
        // Segunda vez: no vuelve a guardar ni cambia los colores.
        run(
            &handler,
            EnsureWorktreeColors {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert_eq!(block_on(colors.load()).unwrap(), saved);
        let list = run(
            &WorktreesQueryHandler::new(ws, Arc::new(FakeWorkingTree::new()), colors),
            VcWorktrees {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert!(list.iter().all(|w| w.color_persisted));
        assert_eq!(list.iter().map(|w| w.color).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn f_16_6_el_color_editado_se_guarda_por_ruta_y_normaliza() {
        let colors = colors_store();
        let handler =
            SetWorktreeColorHandler::new(Arc::new(FakeWorktrees::new(base_set())), colors.clone());
        run(
            &handler,
            SetWorktreeColor {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                color: 9,
            },
        )
        .unwrap();
        assert_eq!(
            block_on(colors.load()).unwrap().color_of("/repo-wt"),
            Some(1)
        );
        run(
            &handler,
            SetWorktreeColor {
                repo: "/repo".into(),
                path: " /repo ".into(),
                color: 5,
            },
        )
        .unwrap();
        let saved = block_on(colors.load()).unwrap();
        assert_eq!(saved.color_of("/repo"), Some(5));
        assert_eq!(saved.color_of("/repo-wt"), Some(1));
    }

    #[test]
    fn f_16_6_no_asigna_color_a_una_ruta_que_no_es_worktree() {
        let colors = colors_store();
        let handler =
            SetWorktreeColorHandler::new(Arc::new(FakeWorktrees::new(base_set())), colors.clone());
        let e = run(
            &handler,
            SetWorktreeColor {
                repo: "/repo".into(),
                path: "/no-existe".into(),
                color: 3,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "worktree.not-found");
        assert_eq!(
            block_on(colors.load()).unwrap().color_of("/no-existe"),
            None
        );
        assert_eq!(
            run(
                &handler,
                SetWorktreeColor {
                    repo: "/repo".into(),
                    path: " ".into(),
                    color: 3,
                },
            )
            .unwrap_err()
            .code,
            "worktree.invalid-path"
        );
    }

    // ── F-16.2 y F-16.5 ──

    #[test]
    fn f_16_5_rama_ya_extraida_devuelve_la_ruta_para_ir_a_ella() {
        let v = run(
            &validate_handler(Arc::new(FakeWorktrees::new(base_set()))),
            validate("feature/x", None, "/tmp/nuevo", false),
        )
        .unwrap();
        assert!(!v.valid && !v.branch_valid);
        assert_eq!(v.branch_in_use_path.as_deref(), Some("/repo-wt"));
        assert!(
            v.branch_error
                .unwrap()
                .contains("Esta rama ya está abierta en /repo-wt")
        );
        assert!(v.path_valid, "la carpeta no existe: es válida");
    }

    #[test]
    fn f_16_5_carpeta_ocupada_y_sugerencia_de_ruta() {
        let ws = Arc::new(FakeWorktrees {
            path_state: WorktreePathState::Occupied,
            ..FakeWorktrees::new(base_set())
        });
        let v = run(
            &validate_handler(ws),
            validate(
                "feature/nueva",
                Some("main"),
                "/repo.worktrees/feature-nueva",
                true,
            ),
        )
        .unwrap();
        assert!(v.branch_valid);
        assert!(!v.path_valid);
        assert_eq!(
            v.suggested_path,
            std::path::Path::new("/")
                .join("repo.worktrees")
                .join("feature-nueva")
                .to_string_lossy(),
            "la ruta sugerida no depende de la carpeta escrita"
        );
        assert!(v.path_error.unwrap().contains("no está vacía"));
    }

    #[test]
    fn f_16_2_crea_rama_nueva_desde_la_indicada() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        run(
            &CreateWorktreeHandler::new(ws.clone()),
            CreateWorktree {
                repo: "/repo".into(),
                branch: " feature/nueva ".into(),
                from: Some("main".into()),
                path: " /repo.worktrees/feature-nueva ".into(),
                create_branch: true,
            },
        )
        .unwrap();
        assert_eq!(
            ws.calls(),
            ["add:/repo.worktrees/feature-nueva:main:feature/nueva"]
        );
    }

    #[test]
    fn f_16_2_crea_worktree_de_una_rama_existente() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        run(
            &CreateWorktreeHandler::new(ws.clone()),
            CreateWorktree {
                repo: "/repo".into(),
                branch: "otros".into(),
                from: None,
                path: "/repo.worktrees/otros".into(),
                create_branch: false,
            },
        )
        .unwrap();
        assert_eq!(ws.calls(), ["add:/repo.worktrees/otros:otros:"]);
    }

    #[test]
    fn f_16_5_no_crea_si_la_rama_esta_en_uso_o_la_carpeta_ocupada() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let h = CreateWorktreeHandler::new(ws.clone());
        let in_use = CreateWorktree {
            repo: "/repo".into(),
            branch: "feature/x".into(),
            from: None,
            path: "/tmp/x".into(),
            create_branch: false,
        };
        assert_eq!(run(&h, in_use).unwrap_err().code, "worktree.branch-in-use");
        let occupied = Arc::new(FakeWorktrees {
            path_state: WorktreePathState::Occupied,
            ..FakeWorktrees::new(base_set())
        });
        let msg = CreateWorktree {
            repo: "/repo".into(),
            branch: "otros".into(),
            from: None,
            path: "/tmp/x".into(),
            create_branch: false,
        };
        assert_eq!(
            run(&CreateWorktreeHandler::new(occupied.clone()), msg)
                .unwrap_err()
                .code,
            "worktree.path-occupied"
        );
        assert!(ws.calls().is_empty());
        assert!(occupied.calls().is_empty());
    }

    #[test]
    fn f_16_5_valida_nombre_de_rama_y_origen() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let h = validate_handler(ws.clone());
        let bad = run(&h, validate("mal nombre", Some("main"), "/tmp/x", true)).unwrap();
        assert!(!bad.branch_valid && !bad.valid);
        let no_from = run(&h, validate("feature/nueva", None, "/tmp/x", true)).unwrap();
        assert!(!no_from.branch_valid);
        assert!(no_from.branch_error.unwrap().contains("desde qué rama"));
    }

    #[test]
    fn f_16_2_sugiere_carpeta() {
        assert_eq!(
            run(
                &suggested_handler(),
                VcWorktreeSuggestedPath {
                    repo: "/home/ana/app".into(),
                    branch: "feature/login".into(),
                    base: None,
                }
            )
            .unwrap(),
            std::path::Path::new("/home/ana")
                .join("app.worktrees")
                .join("feature-login")
                .to_string_lossy()
        );
    }

    // ── F-16.7 Ubicación en otro disco ──

    #[test]
    fn f_16_7_un_worktree_sin_carpeta_aparece_offline_y_sin_contador() {
        let ws = Arc::new(FakeWorktrees {
            offline_paths: vec!["/repo-wt".into()],
            ..FakeWorktrees::new(base_set())
        });
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file("a")];
        let list = run(
            &WorktreesQueryHandler::new(ws, tree, colors_store()),
            VcWorktrees {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert!(!list[0].is_offline);
        assert!(list[1].is_offline);
        assert_eq!(list[1].dirty_count, 0);
    }

    #[test]
    fn f_16_7_no_elimina_un_worktree_offline_y_remite_a_limpiar() {
        let ws = Arc::new(FakeWorktrees {
            offline_paths: vec!["/repo-wt".into()],
            ..FakeWorktrees::new(base_set())
        });
        let e = run(
            &RemoveWorktreeHandler::new(
                ws.clone(),
                Arc::new(FakeWorkingTree::new()),
                Arc::new(FakeBranches::default()),
            ),
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                force: true,
                delete_branch: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "worktree.offline");
        assert!(e.message.contains("Limpiar huérfanos"), "{}", e.message);
        assert!(ws.calls().is_empty());
    }

    #[test]
    fn f_16_7_la_base_efectiva_prioriza_el_override_del_repositorio() {
        let settings = settings_store();
        block_on(settings.save(&AppSettingsDto {
            worktrees_base_dir: Some("/Volumes/Grande".into()),
            ..Default::default()
        }))
        .unwrap();
        let locations = locations_store();
        run(
            &SetWorktreeRepoBaseHandler::new(locations.clone()),
            SetWorktreeRepoBase {
                repo: "/home/ana/app".into(),
                base_dir: Some(" /Volumes/Rapido ".into()),
            },
        )
        .unwrap();

        let location = run(
            &WorktreeLocationQueryHandler::new(settings.clone(), locations.clone()),
            VcWorktreeLocation {
                repo: "/home/ana/app".into(),
            },
        )
        .unwrap();
        assert_eq!(location.global_base.as_deref(), Some("/Volumes/Grande"));
        assert_eq!(location.repo_base.as_deref(), Some("/Volumes/Rapido"));
        assert_eq!(location.effective_base, "/Volumes/Rapido");

        let path = run(
            &SuggestedPathQueryHandler::new(settings, locations),
            VcWorktreeSuggestedPath {
                repo: "/home/ana/app".into(),
                branch: "feature/login".into(),
                base: None,
            },
        )
        .unwrap();
        assert_eq!(
            path,
            std::path::Path::new("/Volumes/Rapido")
                .join("app.worktrees")
                .join("feature-login")
                .to_string_lossy()
        );
    }

    #[test]
    fn f_16_7_el_override_por_repo_se_guarda_y_se_quita() {
        let locations = locations_store();
        let handler = SetWorktreeRepoBaseHandler::new(locations.clone());
        run(
            &handler,
            SetWorktreeRepoBase {
                repo: " /repo ".into(),
                base_dir: Some("/Volumes/X".into()),
            },
        )
        .unwrap();
        assert_eq!(
            block_on(locations.load()).unwrap().override_for("/repo"),
            Some("/Volumes/X")
        );
        run(
            &handler,
            SetWorktreeRepoBase {
                repo: "/repo".into(),
                base_dir: None,
            },
        )
        .unwrap();
        assert_eq!(
            block_on(locations.load()).unwrap().override_for("/repo"),
            None
        );
        assert_eq!(
            run(
                &handler,
                SetWorktreeRepoBase {
                    repo: " ".into(),
                    base_dir: Some("/Volumes/X".into()),
                },
            )
            .unwrap_err()
            .code,
            "worktree.invalid-repo"
        );
    }

    #[test]
    fn f_16_7_la_validacion_sugiere_sobre_la_base_configurada_o_la_elegida() {
        let settings = settings_store();
        block_on(settings.save(&AppSettingsDto {
            worktrees_base_dir: Some("/Volumes/Grande".into()),
            ..Default::default()
        }))
        .unwrap();
        let handler = ValidateWorktreeCreateHandler::new(
            Arc::new(FakeWorktrees::new(base_set())),
            settings,
            locations_store(),
        );
        let v = run(
            &handler,
            validate("feature/nueva", Some("main"), "/tmp/nuevo", true),
        )
        .unwrap();
        assert_eq!(
            v.suggested_path,
            std::path::Path::new("/Volumes/Grande")
                .join("repo.worktrees")
                .join("feature-nueva")
                .to_string_lossy()
        );

        let mut explicit = validate("feature/nueva", Some("main"), "/tmp/nuevo", true);
        explicit.base = Some("/Volumes/Elegida".into());
        let v = run(&handler, explicit).unwrap();
        assert_eq!(
            v.suggested_path,
            std::path::Path::new("/Volumes/Elegida")
                .join("repo.worktrees")
                .join("feature-nueva")
                .to_string_lossy(),
            "la base elegida en el wizard manda sobre la configurada"
        );
    }

    // ── F-16.3 ──

    #[test]
    fn f_16_3_previsualiza_cambios_y_rama_mergeada() {
        let ws = Arc::new(FakeWorktrees {
            merged_branches: vec!["feature/x".into()],
            ..FakeWorktrees::new(base_set())
        });
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file("a")];
        let p = run(
            &WorktreeDeletePreviewHandler::new(ws, tree),
            VcWorktreeDeletePreview {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
            },
        )
        .unwrap();
        assert_eq!(p.branch.as_deref(), Some("feature/x"));
        assert_eq!(p.dirty_files.len(), 1);
        assert!(p.branch_merged && !p.is_locked);
        assert!(!p.status_unknown);
    }

    #[test]
    fn f_16_3_el_preview_avisa_si_no_se_puede_leer_el_estado() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let tree = Arc::new(FakeWorkingTree::new());
        tree.status_failures.lock().unwrap().push("/repo-wt".into());
        let p = run(
            &WorktreeDeletePreviewHandler::new(ws, tree),
            VcWorktreeDeletePreview {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
            },
        )
        .unwrap();
        assert!(p.status_unknown);
        assert!(p.dirty_files.is_empty());
    }

    #[test]
    fn f_16_3_no_elimina_sin_forzar_si_hay_cambios() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file("a")];
        let e = run(
            &RemoveWorktreeHandler::new(ws, tree, Arc::new(FakeBranches::default())),
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                force: false,
                delete_branch: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "worktree.dirty");
    }

    #[test]
    fn f_16_3_fuerza_el_borrado_y_borra_la_rama_solo_si_esta_mergeada() {
        let ws = Arc::new(FakeWorktrees {
            merged_branches: vec!["feature/x".into()],
            ..FakeWorktrees::new(base_set())
        });
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file("a")];
        let branches = Arc::new(FakeBranches::default());
        run(
            &RemoveWorktreeHandler::new(ws.clone(), tree, branches.clone()),
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                force: true,
                delete_branch: true,
            },
        )
        .unwrap();
        assert_eq!(ws.calls(), ["remove:/repo-wt:true"]);
        assert_eq!(branches.calls(), ["delete:feature/x:false"]);
    }

    // ── F-16.8 ──

    fn remove_all_of(repo: &str, paths: &[&str], force: bool) -> RemoveAllWorktrees {
        RemoveAllWorktrees {
            repo: repo.into(),
            paths: paths.iter().map(|p| p.to_string()).collect(),
            force,
        }
    }

    fn all_set() -> Vec<Worktree> {
        let mut locked = wt("/repo-locked", Some("feature/l"), false);
        locked.is_locked = true;
        vec![
            wt("/repo", Some("main"), true),
            wt("/repo-a", Some("feature/a"), false),
            locked,
            wt("/repo-off", Some("feature/off"), false),
            wt("/repo-b", None, false),
        ]
    }

    #[test]
    fn f_16_8_borra_todos_los_secundarios_menos_el_principal() {
        let ws = Arc::new(FakeWorktrees::new(vec![
            wt("/repo", Some("main"), true),
            wt("/repo-a", Some("feature/a"), false),
            wt("/repo-b", None, false),
        ]));
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &RemoveAllWorktreesHandler::new(ws.clone(), Arc::new(FakeWorkingTree::new())),
            remove_all_of("/repo", &["/repo-a", "/repo-b"], false),
            &ctx,
        )
        .unwrap();
        assert_eq!(ws.calls(), ["remove:/repo-a:false", "remove:/repo-b:false"]);
        let log = chunks.lock().unwrap().join("\n");
        assert!(log.contains("/repo-a") && log.contains("/repo-b"), "{log}");
    }

    #[test]
    fn f_16_8_omite_bloqueados_y_desconectados_y_avisa_al_final() {
        let ws = Arc::new(FakeWorktrees {
            offline_paths: vec!["/repo-off".into()],
            ..FakeWorktrees::new(all_set())
        });
        let err = run(
            &RemoveAllWorktreesHandler::new(ws.clone(), Arc::new(FakeWorkingTree::new())),
            remove_all_of(
                "/repo",
                &["/repo-a", "/repo-locked", "/repo-off", "/repo-b"],
                false,
            ),
        )
        .unwrap_err();
        assert_eq!(ws.calls(), ["remove:/repo-a:false", "remove:/repo-b:false"]);
        assert_eq!(err.code, "worktree.some-skipped");
        assert!(err.message.contains("/repo-locked"), "{}", err.message);
        assert!(err.message.contains("/repo-off"), "{}", err.message);
    }

    #[test]
    fn f_16_8_sin_forzar_no_pierde_cambios_sin_commit() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file("a")];
        let err = run(
            &RemoveAllWorktreesHandler::new(ws.clone(), tree),
            remove_all_of("/repo", &["/repo-wt"], false),
        )
        .unwrap_err();
        assert!(ws.calls().is_empty());
        assert_eq!(err.code, "worktree.some-skipped");
        assert!(err.message.contains("/repo-wt"), "{}", err.message);
    }

    #[test]
    fn f_16_8_forzando_borra_tambien_los_que_tienen_cambios() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file("a")];
        run(
            &RemoveAllWorktreesHandler::new(ws.clone(), tree),
            remove_all_of("/repo", &["/repo-wt"], true),
        )
        .unwrap();
        assert_eq!(ws.calls(), ["remove:/repo-wt:true"]);
    }

    #[test]
    fn f_16_8_no_borra_el_worktree_desde_el_que_se_invoca() {
        let ws = Arc::new(FakeWorktrees::new(vec![
            wt("/repo", Some("main"), true),
            wt("/repo-a", Some("feature/a"), false),
            wt("/repo-b", None, false),
        ]));
        let err = run(
            &RemoveAllWorktreesHandler::new(ws.clone(), Arc::new(FakeWorkingTree::new())),
            remove_all_of("/repo-a/", &["/repo-a", "/repo-b"], false),
        )
        .unwrap_err();
        assert_eq!(ws.calls(), ["remove:/repo-b:false"]);
        assert!(err.message.contains("/repo-a"), "{}", err.message);
    }

    #[test]
    fn f_16_8_solo_borra_las_rutas_confirmadas() {
        let ws = Arc::new(FakeWorktrees::new(vec![
            wt("/repo", Some("main"), true),
            wt("/repo-a", Some("feature/a"), false),
            wt("/repo-new", Some("feature/new"), false),
        ]));
        run(
            &RemoveAllWorktreesHandler::new(ws.clone(), Arc::new(FakeWorkingTree::new())),
            remove_all_of("/repo", &["/repo-a"], false),
        )
        .unwrap();
        assert_eq!(ws.calls(), ["remove:/repo-a:false"]);
    }

    #[test]
    fn f_16_8_omite_rutas_que_ya_no_existen_o_no_son_validas() {
        let ws = Arc::new(FakeWorktrees::new(vec![
            wt("/repo", Some("main"), true),
            wt("/repo-a", Some("feature/a"), false),
        ]));
        let err = run(
            &RemoveAllWorktreesHandler::new(ws.clone(), Arc::new(FakeWorkingTree::new())),
            remove_all_of(
                "/repo",
                &["/repo-gone", "--force", "/repo", "/repo-a"],
                true,
            ),
        )
        .unwrap_err();
        assert_eq!(ws.calls(), ["remove:/repo-a:true"]);
        assert_eq!(err.code, "worktree.some-skipped");
        assert!(err.message.contains("/repo-gone"), "{}", err.message);
        assert!(err.message.contains("--force"), "{}", err.message);
    }

    #[test]
    fn f_16_8_si_no_se_puede_leer_el_estado_lo_omite() {
        let ws = Arc::new(FakeWorktrees::new(vec![
            wt("/repo", Some("main"), true),
            wt("/repo-a", Some("feature/a"), false),
            wt("/repo-b", None, false),
        ]));
        let tree = Arc::new(FakeWorkingTree::new());
        tree.status_failures.lock().unwrap().push("/repo-a".into());
        let err = run(
            &RemoveAllWorktreesHandler::new(ws.clone(), tree),
            remove_all_of("/repo", &["/repo-a", "/repo-b"], false),
        )
        .unwrap_err();
        assert_eq!(ws.calls(), ["remove:/repo-b:false"]);
        assert!(err.message.contains("/repo-a"), "{}", err.message);
    }

    #[test]
    fn f_16_8_si_falla_un_borrado_sigue_con_los_demas_y_lo_informa() {
        let ws = Arc::new(FakeWorktrees {
            remove_failures: vec!["/repo-a".into()],
            ..FakeWorktrees::new(vec![
                wt("/repo", Some("main"), true),
                wt("/repo-a", Some("feature/a"), false),
                wt("/repo-b", None, false),
            ])
        });
        let (ctx, chunks) = capturing_ctx();
        let err = run_with(
            &RemoveAllWorktreesHandler::new(ws.clone(), Arc::new(FakeWorkingTree::new())),
            remove_all_of("/repo", &["/repo-a", "/repo-b"], false),
            &ctx,
        )
        .unwrap_err();
        assert_eq!(ws.calls(), ["remove:/repo-a:false", "remove:/repo-b:false"]);
        assert_eq!(err.code, "worktree.some-skipped");
        assert!(err.message.contains("Se eliminaron 1"), "{}", err.message);
        assert!(err.message.contains("/repo-a"), "{}", err.message);
        assert!(!err.message.contains("/repo-b"), "{}", err.message);
        let log = chunks.lock().unwrap().join("\n");
        assert!(log.contains("Error en /repo-a"), "{log}");
    }

    #[test]
    fn f_16_3_no_elimina_si_no_se_puede_leer_el_estado() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let tree = Arc::new(FakeWorkingTree::new());
        tree.status_failures.lock().unwrap().push("/repo-wt".into());
        let err = run(
            &RemoveWorktreeHandler::new(ws.clone(), tree, Arc::new(FakeBranches::default())),
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                force: false,
                delete_branch: false,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "worktree.status-unknown");
        assert!(ws.calls().is_empty());
    }

    #[test]
    fn f_16_8_sin_worktrees_secundarios_no_hace_nada() {
        let ws = Arc::new(FakeWorktrees::new(vec![wt("/repo", Some("main"), true)]));
        run(
            &RemoveAllWorktreesHandler::new(ws.clone(), Arc::new(FakeWorkingTree::new())),
            remove_all_of("/repo", &[], true),
        )
        .unwrap();
        assert!(ws.calls().is_empty());
    }

    #[test]
    fn f_16_3_anuncia_cada_fase_del_borrado_para_que_la_ui_no_parezca_colgada() {
        let ws = Arc::new(FakeWorktrees {
            merged_branches: vec!["feature/x".into()],
            ..FakeWorktrees::new(base_set())
        });
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &RemoveWorktreeHandler::new(
                ws,
                Arc::new(FakeWorkingTree::new()),
                Arc::new(FakeBranches::default()),
            ),
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                force: false,
                delete_branch: true,
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(
            *chunks.lock().unwrap(),
            [
                "phase:check",
                "phase:status",
                "phase:merged",
                "phase:remove",
                "phase:branch",
            ]
        );
    }

    #[test]
    fn f_16_3_no_borra_la_rama_no_mergeada_ni_el_worktree_principal() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        let tree = Arc::new(FakeWorkingTree::new());
        let h = RemoveWorktreeHandler::new(ws.clone(), tree, Arc::new(FakeBranches::default()));
        let e = run(
            &h,
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                force: true,
                delete_branch: true,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "worktree.branch-not-merged");
        let main = run(
            &h,
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo".into(),
                force: false,
                delete_branch: false,
            },
        )
        .unwrap_err();
        assert_eq!(main.code, "worktree.main");
        assert!(ws.calls().is_empty());
    }

    #[test]
    fn f_16_3_un_worktree_bloqueado_se_desbloquea_antes_de_eliminar() {
        let mut locked = wt("/repo-wt", Some("feature/x"), false);
        locked.is_locked = true;
        let ws = Arc::new(FakeWorktrees::new(vec![
            wt("/repo", Some("main"), true),
            locked,
        ]));
        let e = run(
            &RemoveWorktreeHandler::new(
                ws,
                Arc::new(FakeWorkingTree::new()),
                Arc::new(FakeBranches::default()),
            ),
            RemoveWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                force: true,
                delete_branch: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "worktree.locked");
    }

    // ── F-16.4 ──

    #[test]
    fn f_16_4_bloquea_con_motivo_y_desbloquea() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        run(
            &LockWorktreeHandler::new(ws.clone()),
            LockWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                reason: Some("  en pruebas  ".into()),
            },
        )
        .unwrap();
        run(
            &UnlockWorktreeHandler::new(ws.clone()),
            UnlockWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
            },
        )
        .unwrap();
        assert_eq!(ws.calls(), ["lock:/repo-wt:en pruebas", "unlock:/repo-wt"]);
    }

    #[test]
    fn f_16_4_un_motivo_vacio_no_se_pasa_a_git() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        run(
            &LockWorktreeHandler::new(ws.clone()),
            LockWorktree {
                repo: "/repo".into(),
                path: "/repo-wt".into(),
                reason: Some("   ".into()),
            },
        )
        .unwrap();
        assert_eq!(ws.calls(), ["lock:/repo-wt:"]);
    }

    #[test]
    fn f_16_4_la_previsualizacion_de_prune_lista_solo_huerfanos() {
        let mut gone = wt("/repo-viejo", Some("viejo"), false);
        gone.is_prunable = true;
        gone.prunable_reason = Some("gitdir no existe".into());
        let set = vec![wt("/repo", Some("main"), true), gone];
        let list = run(
            &WorktreePrunePreviewHandler::new(Arc::new(FakeWorktrees::new(set))),
            VcWorktreePrunePreview {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, "/repo-viejo");
        assert_eq!(list[0].reason.as_deref(), Some("gitdir no existe"));
    }

    #[test]
    fn f_16_4_prune_delega_en_el_puerto() {
        let ws = Arc::new(FakeWorktrees::new(base_set()));
        run(
            &PruneWorktreesHandler::new(ws.clone()),
            PruneWorktrees {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert_eq!(ws.calls(), ["prune"]);
    }
}
