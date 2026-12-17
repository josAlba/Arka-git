//! Casos de uso de `workspace` (F-01, F-19).

use std::sync::Arc;

use arka_contract::{
    AddWorkspaceRepositories, AssignProjectGroup, CloneRepository, DeleteProjectGroup,
    InitRepository, InspectDto, OpenRepository, PathDto, ProjectAssignmentDto, ProjectGroupDto,
    ProjectGroupsDto, ProjectSnapshotDto, RecentRepositoryDto, RemoveRecent, SaveProjectGroup,
    ScanFolderResultDto, ScanWorkspaceFolder, ToggleFavorite, UrlValidationDto, ValidateCloneUrl,
    WorkspaceGroups, WorkspaceInspect, WorkspaceRecents, WorkspaceSnapshot,
};
use async_trait::async_trait;
use chrono::SecondsFormat;

use super::ports::{
    CloneRequest, GroupIdGenerator, InitRequest, RepositoryFactory, RepositoryInspector,
    RepositoryScanner,
};
use crate::shared::{AppResult, Clock, Ctx, DocumentStore, DocumentStoreExt, Handler, fail};
use crate::version_control::domain::{BranchName, validate_cone_dirs};
use crate::workspace::domain::{
    CloneUrl, ProjectAssignment, ProjectGroup, ProjectGroups, RecentRepositories, RecentRepository,
};

/// Persistencia de la lista de recientes.
pub type RecentsStore = dyn DocumentStore<Vec<RecentRepository>>;

/// Persistencia de grupos y asignaciones (F-19.2).
pub type GroupsStore = dyn DocumentStore<ProjectGroups>;

impl From<RecentRepository> for RecentRepositoryDto {
    fn from(r: RecentRepository) -> Self {
        Self {
            path: r.path,
            name: r.name,
            last_opened_at: r.last_opened_at,
            favorite: r.favorite,
        }
    }
}

impl From<ProjectGroup> for ProjectGroupDto {
    fn from(g: ProjectGroup) -> Self {
        Self {
            id: g.id,
            name: g.name,
        }
    }
}

impl From<ProjectAssignment> for ProjectAssignmentDto {
    fn from(a: ProjectAssignment) -> Self {
        Self {
            path: a.path,
            group_id: a.group_id,
        }
    }
}

impl From<&ProjectGroups> for ProjectGroupsDto {
    fn from(groups: &ProjectGroups) -> Self {
        Self {
            groups: groups.groups().iter().cloned().map(Into::into).collect(),
            assignments: groups
                .assignments()
                .iter()
                .cloned()
                .map(Into::into)
                .collect(),
        }
    }
}

/// Último segmento de una ruta (acepta `/` y `\`).
fn base_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rsplit(['/', '\\']).next() {
        Some(last) if !last.is_empty() => last.to_string(),
        _ => path.to_string(),
    }
}

/// Nombre de carpeta válido en los tres sistemas operativos.
fn is_valid_dir_name(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(|c| {
            matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) <= 0x1f
        })
}

/// F-01.2/F-23.3: nombre de una carpeta nueva, sin rutas ni componentes que escapen del padre.
fn safe_dir_name(name: &str) -> AppResult<&str> {
    let name = name.trim();
    let path = std::path::Path::new(name);
    if !is_valid_dir_name(name)
        || name == "."
        || name == ".."
        || name.starts_with(['/', '\\'])
        || path.is_absolute()
        || path.components().count() != 1
        || path.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::RootDir
            )
        })
    {
        return invalid_dir_name();
    }
    Ok(name)
}

fn invalid_dir_name<T>() -> AppResult<T> {
    fail("workspace.invalid-name", "Nombre de carpeta no válido")
}

/// Registra un repo en recientes (abrir, init y clonar).
async fn remember(
    store: &RecentsStore,
    clock: &dyn Clock,
    path: &str,
) -> AppResult<RecentRepositoryDto> {
    let at = clock.now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let path_key = path.to_string();
    let name = base_name(path);
    let recents = store
        .update(Box::new(move |items: &mut Vec<RecentRepository>| {
            *items = RecentRepositories::from_snapshot(items.clone())
                .touch(&path_key, &name, &at)
                .to_snapshot();
            Ok(())
        }))
        .await?;
    let recents = RecentRepositories::from_snapshot(recents);
    let entry = recents.find(path).cloned().unwrap_or(RecentRepository {
        path: path.to_string(),
        name: base_name(path),
        last_opened_at: clock.now().to_rfc3339_opts(SecondsFormat::Millis, true),
        favorite: false,
    });
    Ok(entry.into())
}

// ─────────────── Queries ───────────────

/// F-01.5: recientes y favoritos.
pub struct RecentsQueryHandler {
    store: Arc<RecentsStore>,
}

impl RecentsQueryHandler {
    pub fn new(store: Arc<RecentsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<WorkspaceRecents> for RecentsQueryHandler {
    async fn handle(
        &self,
        _p: WorkspaceRecents,
        _ctx: &Ctx,
    ) -> AppResult<Vec<RecentRepositoryDto>> {
        let recents = RecentRepositories::from_snapshot(self.store.load().await?);
        Ok(recents.to_snapshot().into_iter().map(Into::into).collect())
    }
}

/// F-19.1: estado resumido para la tarjeta de proyecto.
pub struct SnapshotQueryHandler {
    inspector: Arc<dyn RepositoryInspector>,
}

impl SnapshotQueryHandler {
    pub fn new(inspector: Arc<dyn RepositoryInspector>) -> Self {
        Self { inspector }
    }
}

#[async_trait]
impl Handler<WorkspaceSnapshot> for SnapshotQueryHandler {
    async fn handle(&self, p: WorkspaceSnapshot, _ctx: &Ctx) -> AppResult<ProjectSnapshotDto> {
        self.inspector.snapshot(&p.path).await
    }
}

/// F-01.1: ¿es un repositorio git?
pub struct InspectQueryHandler {
    inspector: Arc<dyn RepositoryInspector>,
}

impl InspectQueryHandler {
    pub fn new(inspector: Arc<dyn RepositoryInspector>) -> Self {
        Self { inspector }
    }
}

#[async_trait]
impl Handler<WorkspaceInspect> for InspectQueryHandler {
    async fn handle(&self, p: WorkspaceInspect, _ctx: &Ctx) -> AppResult<InspectDto> {
        self.inspector.inspect(&p.path).await
    }
}

/// F-01.4: validación inline de la URL del wizard de clonado.
pub struct ValidateCloneUrlHandler;

#[async_trait]
impl Handler<ValidateCloneUrl> for ValidateCloneUrlHandler {
    async fn handle(&self, p: ValidateCloneUrl, _ctx: &Ctx) -> AppResult<UrlValidationDto> {
        Ok(match CloneUrl::new(&p.url) {
            Ok(u) => UrlValidationDto {
                valid: true,
                error: None,
                suggested_name: Some(u.suggested_directory_name()),
            },
            Err(e) => UrlValidationDto {
                valid: false,
                error: Some(e.message),
                suggested_name: None,
            },
        })
    }
}

// ─────────────── Commands ───────────────

/// F-01.1: abrir un repositorio local.
pub struct OpenRepositoryHandler {
    inspector: Arc<dyn RepositoryInspector>,
    store: Arc<RecentsStore>,
    clock: Arc<dyn Clock>,
}

impl OpenRepositoryHandler {
    pub fn new(
        inspector: Arc<dyn RepositoryInspector>,
        store: Arc<RecentsStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            inspector,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<OpenRepository> for OpenRepositoryHandler {
    async fn handle(&self, p: OpenRepository, _ctx: &Ctx) -> AppResult<RecentRepositoryDto> {
        let info = self.inspector.inspect(&p.path).await?;
        match info.root.filter(|r| info.is_repository && !r.is_empty()) {
            Some(root) => remember(self.store.as_ref(), self.clock.as_ref(), &root).await,
            None => fail(
                "workspace.not-a-repository",
                "Esta carpeta no es un repositorio git",
            ),
        }
    }
}

/// F-01.2: inicializar un repositorio nuevo.
pub struct InitRepositoryHandler {
    factory: Arc<dyn RepositoryFactory>,
    store: Arc<RecentsStore>,
    clock: Arc<dyn Clock>,
}

impl InitRepositoryHandler {
    pub fn new(
        factory: Arc<dyn RepositoryFactory>,
        store: Arc<RecentsStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            factory,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<InitRepository> for InitRepositoryHandler {
    async fn handle(&self, p: InitRepository, _ctx: &Ctx) -> AppResult<PathDto> {
        let name = match safe_dir_name(&p.name) {
            Ok(name) => name,
            Err(e) => return Err(e),
        };
        let branch = BranchName::new(&p.initial_branch)?;
        let path = self.factory.join_path(&p.parent_dir, name);
        if self
            .factory
            .path_exists(&self.factory.join_path(&path, ".git"))
            .await
        {
            return fail(
                "workspace.already-repository",
                "Ya existe un repositorio en esa carpeta",
            );
        }
        let req = InitRequest {
            path: path.clone(),
            name: name.to_string(),
            initial_branch: branch.value().to_string(),
            gitignore_template: p.gitignore_template,
            license: p.license,
            with_readme: p.with_readme,
            author_name: p.author_name,
        };
        self.factory.init(req).await?;
        remember(self.store.as_ref(), self.clock.as_ref(), &path).await?;
        Ok(PathDto { path })
    }
}

/// F-01.4: clonar con progreso en streaming y cancelación.
pub struct CloneRepositoryHandler {
    factory: Arc<dyn RepositoryFactory>,
    store: Arc<RecentsStore>,
    clock: Arc<dyn Clock>,
}

impl CloneRepositoryHandler {
    pub fn new(
        factory: Arc<dyn RepositoryFactory>,
        store: Arc<RecentsStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            factory,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<CloneRepository> for CloneRepositoryHandler {
    async fn handle(&self, p: CloneRepository, ctx: &Ctx) -> AppResult<PathDto> {
        let url = CloneUrl::new(&p.url)?;
        let dir = match p.directory_name.trim() {
            "" => url.suggested_directory_name(),
            d => d.to_string(),
        };
        let dir = match safe_dir_name(&dir) {
            Ok(dir) => dir.to_string(),
            Err(e) => return Err(e),
        };
        let branch = match p.branch.as_deref().filter(|b| !b.is_empty()) {
            Some(b) => Some(BranchName::new(b)?.value().to_string()),
            None => None,
        };
        if p.depth == Some(0) {
            return fail(
                "clone.invalid-depth",
                "La profundidad debe ser un entero positivo",
            );
        }
        // F-40.1: carpetas del sparse checkout en cono.
        let sparse = p.sparse.as_deref().map(validate_cone_dirs).transpose()?;
        let path = self.factory.join_path(&p.parent_dir, &dir);
        if self.factory.path_exists(&path).await {
            return fail(
                "clone.destination-exists",
                format!("Ya existe la carpeta {dir}. Elige otro nombre."),
            );
        }
        let req = CloneRequest {
            url: url.value().to_string(),
            path: path.clone(),
            branch,
            depth: p.depth,
            filter: p.filter,
            sparse,
            skip_lfs: p.skip_lfs,
        };
        self.factory.clone_repo(req, ctx).await?;
        remember(self.store.as_ref(), self.clock.as_ref(), &path).await?;
        Ok(PathDto { path })
    }
}

/// F-01.5: marcar o desmarcar favorito.
pub struct ToggleFavoriteHandler {
    store: Arc<RecentsStore>,
}

impl ToggleFavoriteHandler {
    pub fn new(store: Arc<RecentsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ToggleFavorite> for ToggleFavoriteHandler {
    async fn handle(&self, p: ToggleFavorite, _ctx: &Ctx) -> AppResult<()> {
        let path = p.path.clone();
        self.store
            .update(Box::new(move |items: &mut Vec<RecentRepository>| {
                *items = RecentRepositories::from_snapshot(items.clone())
                    .toggle_favorite(&path)
                    .to_snapshot();
                Ok(())
            }))
            .await?;
        Ok(())
    }
}

/// F-01.5: quitar de recientes (no borra nada del disco).
pub struct RemoveRecentHandler {
    store: Arc<RecentsStore>,
}

impl RemoveRecentHandler {
    pub fn new(store: Arc<RecentsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<RemoveRecent> for RemoveRecentHandler {
    async fn handle(&self, p: RemoveRecent, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|doc| {
                *doc = RecentRepositories::from_snapshot(std::mem::take(doc))
                    .remove(&p.path)
                    .to_snapshot();
                Ok(())
            })
            .await
    }
}

// ─────────────── Grupos de proyectos (F-19.2) ───────────────

/// F-19.2: grupos y asignaciones actuales.
pub struct GroupsQueryHandler {
    store: Arc<GroupsStore>,
}

impl GroupsQueryHandler {
    pub fn new(store: Arc<GroupsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<WorkspaceGroups> for GroupsQueryHandler {
    async fn handle(&self, _p: WorkspaceGroups, _ctx: &Ctx) -> AppResult<ProjectGroupsDto> {
        let stored = self.store.load().await?;
        let groups =
            ProjectGroups::from_snapshot(stored.groups().to_vec(), stored.assignments().to_vec());
        Ok((&groups).into())
    }
}

/// F-19.2: crear (sin id) o renombrar (con id) un grupo.
pub struct SaveProjectGroupHandler {
    store: Arc<GroupsStore>,
    ids: Arc<dyn GroupIdGenerator>,
}

impl SaveProjectGroupHandler {
    pub fn new(store: Arc<GroupsStore>, ids: Arc<dyn GroupIdGenerator>) -> Self {
        Self { store, ids }
    }
}

#[async_trait]
impl Handler<SaveProjectGroup> for SaveProjectGroupHandler {
    async fn handle(&self, p: SaveProjectGroup, _ctx: &Ctx) -> AppResult<String> {
        let existing = p.id.as_deref().filter(|id| !id.trim().is_empty());
        let new_id = existing.is_none().then(|| self.ids.next_id());
        let group = self
            .store
            .modify(|stored| {
                let current = ProjectGroups::from_snapshot(
                    stored.groups().to_vec(),
                    stored.assignments().to_vec(),
                );
                let (next, id) = match (existing, new_id) {
                    (Some(id), _) => (current.rename(id, &p.name)?, id.to_string()),
                    (None, id) => {
                        let id = id.unwrap_or_default();
                        (current.add(&id, &p.name)?, id)
                    }
                };
                let group = next.find(&id).cloned().ok_or_else(|| {
                    crate::shared::DomainError::new(
                        "workspace.unknown-group",
                        "Ese grupo ya no existe",
                    )
                })?;
                *stored = next;
                Ok(group)
            })
            .await?;
        Ok(group.id)
    }
}

/// F-19.2: borrar un grupo (los repositorios siguen en recientes).
pub struct DeleteProjectGroupHandler {
    store: Arc<GroupsStore>,
}

impl DeleteProjectGroupHandler {
    pub fn new(store: Arc<GroupsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<DeleteProjectGroup> for DeleteProjectGroupHandler {
    async fn handle(&self, p: DeleteProjectGroup, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|stored| {
                *stored = ProjectGroups::from_snapshot(
                    stored.groups().to_vec(),
                    stored.assignments().to_vec(),
                )
                .delete(&p.id);
                Ok(())
            })
            .await
    }
}

/// F-19.2: mover un repositorio a un grupo o dejarlo sin grupo.
pub struct AssignProjectGroupHandler {
    store: Arc<GroupsStore>,
}

impl AssignProjectGroupHandler {
    pub fn new(store: Arc<GroupsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<AssignProjectGroup> for AssignProjectGroupHandler {
    async fn handle(&self, p: AssignProjectGroup, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|stored| {
                *stored = ProjectGroups::from_snapshot(
                    stored.groups().to_vec(),
                    stored.assignments().to_vec(),
                )
                .assign(&p.path, p.group_id.as_deref())?;
                Ok(())
            })
            .await
    }
}

// ─────────────── Escanear carpeta (F-19.6) ───────────────

/// Profundidad mínima y máxima del wizard «Escanear carpeta».
pub const MIN_SCAN_DEPTH: u8 = 1;
pub const MAX_SCAN_DEPTH: u8 = 6;

/// F-19.6: busca repositorios bajo una carpeta.
pub struct ScanFolderQueryHandler {
    scanner: Arc<dyn RepositoryScanner>,
}

impl ScanFolderQueryHandler {
    pub fn new(scanner: Arc<dyn RepositoryScanner>) -> Self {
        Self { scanner }
    }
}

#[async_trait]
impl Handler<ScanWorkspaceFolder> for ScanFolderQueryHandler {
    async fn handle(&self, p: ScanWorkspaceFolder, _ctx: &Ctx) -> AppResult<ScanFolderResultDto> {
        if p.path.trim().is_empty() {
            return fail("workspace.invalid-path", "Elige una carpeta para escanear");
        }
        if !(MIN_SCAN_DEPTH..=MAX_SCAN_DEPTH).contains(&p.depth) {
            return fail(
                "workspace.invalid-depth",
                format!("La profundidad debe estar entre {MIN_SCAN_DEPTH} y {MAX_SCAN_DEPTH}"),
            );
        }
        self.scanner.scan(p.path.trim(), p.depth).await
    }
}

/// F-19.6: alta masiva de los repositorios seleccionados en el escaneo.
pub struct AddRepositoriesHandler {
    inspector: Arc<dyn RepositoryInspector>,
    store: Arc<RecentsStore>,
    clock: Arc<dyn Clock>,
}

impl AddRepositoriesHandler {
    pub fn new(
        inspector: Arc<dyn RepositoryInspector>,
        store: Arc<RecentsStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            inspector,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<AddWorkspaceRepositories> for AddRepositoriesHandler {
    async fn handle(&self, p: AddWorkspaceRepositories, _ctx: &Ctx) -> AppResult<()> {
        let mut paths = Vec::new();
        for path in p.paths {
            let path = path.trim();
            if !path.is_empty() && !paths.iter().any(|p: &String| p == path) {
                paths.push(path.to_string());
            }
        }
        if paths.is_empty() {
            return fail(
                "workspace.empty-selection",
                "Selecciona al menos un repositorio",
            );
        }
        let at = self
            .clock
            .now()
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        // La inspección (E/S) va fuera del lock; solo la mutación se hace dentro.
        let mut roots = Vec::new();
        for path in paths {
            if let Ok(info) = self.inspector.inspect(&path).await
                && let Some(root) = info.root.filter(|r| info.is_repository && !r.is_empty())
            {
                roots.push(root);
            }
        }
        self.store
            .modify(|doc| {
                let mut recents = RecentRepositories::from_snapshot(std::mem::take(doc));
                for root in &roots {
                    recents = recents.touch(root, &base_name(root), &at);
                }
                *doc = recents.to_snapshot();
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::shared::{DocumentStore, FixedClock, InMemoryDocumentStore};
    use crate::workspace::application::fakes::{
        FakeFactory, FakeInspector, FakeScanner, SeqGroupIds,
    };
    use crate::workspace::domain::{ProjectGroups, RecentRepository};
    use futures::executor::block_on;

    fn clock() -> Arc<FixedClock> {
        Arc::new(FixedClock::at("2026-11-29T10:00:00Z"))
    }

    fn store() -> Arc<InMemoryDocumentStore<Vec<RecentRepository>>> {
        Arc::new(InMemoryDocumentStore::new(vec![]))
    }

    fn init_msg(name: &str, branch: &str) -> InitRepository {
        InitRepository {
            parent_dir: "/p".into(),
            name: name.into(),
            initial_branch: branch.into(),
            gitignore_template: None,
            license: None,
            with_readme: true,
            author_name: None,
        }
    }

    fn clone_msg(url: &str, dir: &str) -> CloneRepository {
        CloneRepository {
            url: url.into(),
            parent_dir: "/p".into(),
            directory_name: dir.into(),
            branch: None,
            depth: None,
            filter: None,
            sparse: None,
            skip_lfs: false,
        }
    }

    #[test]
    fn f_40_1_clonado_parcial_y_sparse_validan_las_carpetas() {
        let f = Arc::new(FakeFactory::default());
        let h = CloneRepositoryHandler::new(f.clone(), store(), clock());
        let url = "https://github.com/a/mono.git";
        let bad = CloneRepository {
            sparse: Some(vec!["apps/*".into()]),
            ..clone_msg(url, "mono")
        };
        assert_eq!(run(&h, bad).unwrap_err().code, "sparse.invalid-path");
        assert!(f.calls().is_empty());
        let good = CloneRepository {
            filter: Some(arka_contract::PartialCloneFilterDto::BlobNone),
            sparse: Some(vec!["libs/".into(), "apps/web".into(), "libs".into()]),
            ..clone_msg(url, "mono")
        };
        run(&h, good).unwrap();
        let req = f.clones.lock().unwrap()[0].clone();
        assert_eq!(
            req.filter,
            Some(arka_contract::PartialCloneFilterDto::BlobNone)
        );
        assert_eq!(
            req.sparse,
            Some(vec!["apps/web".to_string(), "libs".to_string()])
        );
        // Sparse sin carpetas: solo los archivos de la raíz.
        let root_only = CloneRepository {
            sparse: Some(Vec::new()),
            ..clone_msg(url, "mono2")
        };
        run(&h, root_only).unwrap();
        assert_eq!(f.clones.lock().unwrap()[1].sparse, Some(Vec::new()));
    }

    fn snapshot() -> ProjectSnapshotDto {
        ProjectSnapshotDto {
            path: "/a".into(),
            name: "a".into(),
            exists: true,
            branch: Some("main".into()),
            dirty_count: 0,
            ahead: 0,
            behind: 0,
            upstream: None,
            last_commit: None,
            recent_activity: vec![],
        }
    }

    #[test]
    fn f_01_1_abrir_un_repo_lo_anade_a_recientes() {
        let mut inspector = FakeInspector::default();
        inspector.repos.insert("/r/app".into());
        let s = store();
        let out = run(
            &OpenRepositoryHandler::new(Arc::new(inspector), s.clone(), clock()),
            OpenRepository {
                path: "/r/app".into(),
            },
        )
        .unwrap();
        assert_eq!(
            out,
            RecentRepositoryDto {
                path: "/r/app".into(),
                name: "app".into(),
                last_opened_at: "2026-11-29T10:00:00.000Z".into(),
                favorite: false
            }
        );
        assert_eq!(
            run(&RecentsQueryHandler::new(s), WorkspaceRecents)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn f_01_1_abrir_una_carpeta_que_no_es_repo_devuelve_error_con_codigo() {
        let h = OpenRepositoryHandler::new(Arc::new(FakeInspector::default()), store(), clock());
        let e = run(&h, OpenRepository { path: "/x".into() }).unwrap_err();
        assert_eq!(e.code, "workspace.not-a-repository");
        assert_eq!(e.message, "Esta carpeta no es un repositorio git");
    }

    #[test]
    fn f_01_1_el_nombre_sale_del_ultimo_segmento_de_la_raiz() {
        let mut inspector = FakeInspector::default();
        inspector.repos.insert("C:\\repos\\win-app\\".into());
        let h = OpenRepositoryHandler::new(Arc::new(inspector), store(), clock());
        assert_eq!(
            run(
                &h,
                OpenRepository {
                    path: "C:\\repos\\win-app\\".into()
                }
            )
            .unwrap()
            .name,
            "win-app"
        );
    }

    #[test]
    fn f_01_2_init_valida_nombre_y_rama_y_registra_en_recientes() {
        let f = Arc::new(FakeFactory::default());
        let s = store();
        let h = InitRepositoryHandler::new(f.clone(), s.clone(), clock());
        assert_eq!(
            run(&h, init_msg("a/b", "main")).unwrap_err().code,
            "workspace.invalid-name"
        );
        assert_eq!(
            run(&h, init_msg("..", "main")).unwrap_err().code,
            "workspace.invalid-name"
        );
        assert_eq!(
            run(&h, init_msg("app", "mal rama")).unwrap_err().code,
            "branch.invalid-name"
        );
        assert_eq!(
            run(&h, init_msg(" app ", "main")).unwrap(),
            PathDto {
                path: "/p/app".into()
            }
        );
        assert_eq!(f.calls(), ["init:/p/app:main"]);
        let req = f.inits.lock().unwrap()[0].clone();
        assert_eq!((req.name.as_str(), req.with_readme), ("app", true));
        assert_eq!(block_on(s.load()).unwrap()[0].path, "/p/app");
    }

    #[test]
    fn f_01_2_init_repositorio_ya_existente_y_error_de_git() {
        let mut exists = FakeFactory::default();
        exists.existing.insert("/p/x/.git".into());
        let e = run(
            &InitRepositoryHandler::new(Arc::new(exists), store(), clock()),
            init_msg("x", "main"),
        )
        .unwrap_err();
        assert_eq!(e.code, "workspace.already-repository");
        let failing = FakeFactory {
            failure: Some(crate::shared::DomainError::new("git.failed", "x")),
            ..Default::default()
        };
        let s = store();
        let e = run(
            &InitRepositoryHandler::new(Arc::new(failing), s.clone(), clock()),
            init_msg("x", "main"),
        )
        .unwrap_err();
        assert_eq!(e.code, "git.failed");
        assert!(block_on(s.load()).unwrap().is_empty());
    }

    #[test]
    fn f_01_4_clonar_valida_url_evita_sobrescribir_y_emite_progreso() {
        let mut fake = FakeFactory::default();
        fake.existing.insert("/p/taken".into());
        let f = Arc::new(fake);
        let s = store();
        let h = CloneRepositoryHandler::new(f.clone(), s.clone(), clock());
        assert_eq!(
            run(&h, clone_msg("nope", "x")).unwrap_err().code,
            "clone.invalid-url"
        );
        let taken = run(&h, clone_msg("https://github.com/a/taken.git", "taken")).unwrap_err();
        assert_eq!(taken.code, "clone.destination-exists");
        assert_eq!(
            taken.message,
            "Ya existe la carpeta taken. Elige otro nombre."
        );
        let (ctx, chunks) = capturing_ctx();
        let ok = run_with(&h, clone_msg("https://github.com/a/app.git", ""), &ctx).unwrap();
        assert_eq!(ok.path, "/p/app");
        assert_eq!(*chunks.lock().unwrap(), ["Receiving objects: 100%"]);
        assert_eq!(f.calls(), ["clone:https://github.com/a/app.git->/p/app"]);
        assert_eq!(block_on(s.load()).unwrap()[0].path, "/p/app");
    }

    #[test]
    fn f_26_15_clonar_sin_descargar_objetos_lfs() {
        let f = Arc::new(FakeFactory::default());
        let h = CloneRepositoryHandler::new(f.clone(), store(), clock());
        let msg = CloneRepository {
            skip_lfs: true,
            ..clone_msg("https://github.com/a/assets.git", "")
        };
        run(&h, msg).unwrap();
        assert!(f.clones.lock().unwrap()[0].skip_lfs);
    }

    #[test]
    fn f_01_4_clone_rama_profundidad_carpeta_invalidas_y_error_de_git() {
        let f = Arc::new(FakeFactory::default());
        let h = CloneRepositoryHandler::new(f.clone(), store(), clock());
        let url = "https://github.com/a/b.git";
        let bad_branch = CloneRepository {
            branch: Some("mal rama".into()),
            ..clone_msg(url, "b")
        };
        assert_eq!(run(&h, bad_branch).unwrap_err().code, "branch.invalid-name");
        let bad_depth = CloneRepository {
            depth: Some(0),
            ..clone_msg(url, "b")
        };
        assert_eq!(run(&h, bad_depth).unwrap_err().code, "clone.invalid-depth");
        for name in [".", "..", " ../ ", "a/b", "/absolute", "a/../b", r"C:\dir"] {
            assert_eq!(
                run(&h, clone_msg(url, name)).unwrap_err().code,
                "workspace.invalid-name",
                "{name:?}"
            );
        }
        assert!(f.calls().is_empty());
        let good = CloneRepository {
            branch: Some(" dev ".into()),
            depth: Some(1),
            ..clone_msg(url, "b")
        };
        run(&h, good).unwrap();
        let req = f.clones.lock().unwrap()[0].clone();
        assert_eq!((req.branch.as_deref(), req.depth), (Some("dev"), Some(1)));
        assert!(!req.skip_lfs);
        let failing = FakeFactory {
            failure: Some(crate::shared::DomainError::new("git.auth-failed", "x")),
            ..Default::default()
        };
        let e = run(
            &CloneRepositoryHandler::new(Arc::new(failing), store(), clock()),
            clone_msg(url, "b"),
        )
        .unwrap_err();
        assert_eq!(e.code, "git.auth-failed");
    }

    #[test]
    fn f_01_4_valida_urls_para_el_wizard() {
        let ok = run(
            &ValidateCloneUrlHandler,
            ValidateCloneUrl {
                url: "git@github.com:a/b.git".into(),
            },
        )
        .unwrap();
        assert_eq!(
            ok,
            UrlValidationDto {
                valid: true,
                error: None,
                suggested_name: Some("b".into())
            }
        );
        let bad = run(
            &ValidateCloneUrlHandler,
            ValidateCloneUrl { url: "nope".into() },
        )
        .unwrap();
        assert!(!bad.valid && bad.error.is_some() && bad.suggested_name.is_none());
    }

    #[test]
    fn f_19_1_inspect_y_snapshot_delegan() {
        let mut inspector = FakeInspector {
            snapshot: Some(snapshot()),
            ..Default::default()
        };
        inspector.repos.insert("/a".into());
        let i = Arc::new(inspector);
        let inspected = run(
            &InspectQueryHandler::new(i.clone()),
            WorkspaceInspect { path: "/a".into() },
        )
        .unwrap();
        assert_eq!(
            inspected,
            InspectDto {
                is_repository: true,
                root: Some("/a".into())
            }
        );
        assert_eq!(
            run(
                &SnapshotQueryHandler::new(i),
                WorkspaceSnapshot { path: "/a".into() }
            )
            .unwrap(),
            snapshot()
        );
    }

    #[test]
    fn f_01_5_favorito_y_quitar_de_recientes() {
        let s = Arc::new(InMemoryDocumentStore::new(vec![RecentRepository {
            path: "/a".into(),
            name: "a".into(),
            last_opened_at: "2026-01-01".into(),
            favorite: false,
        }]));
        run(
            &ToggleFavoriteHandler::new(s.clone()),
            ToggleFavorite { path: "/a".into() },
        )
        .unwrap();
        assert!(block_on(s.load()).unwrap()[0].favorite);
        assert!(run(&RecentsQueryHandler::new(s.clone()), WorkspaceRecents).unwrap()[0].favorite);
        run(
            &RemoveRecentHandler::new(s.clone()),
            RemoveRecent { path: "/a".into() },
        )
        .unwrap();
        assert!(block_on(s.load()).unwrap().is_empty());
    }

    fn groups_store() -> Arc<InMemoryDocumentStore<ProjectGroups>> {
        Arc::new(InMemoryDocumentStore::new(ProjectGroups::empty()))
    }

    #[test]
    fn f_19_2_crear_renombrar_borrar_y_asignar_grupos() {
        let s = groups_store();
        let save = SaveProjectGroupHandler::new(s.clone(), Arc::new(SeqGroupIds::default()));
        let created = run(
            &save,
            SaveProjectGroup {
                id: None,
                name: " Trabajo ".into(),
            },
        )
        .unwrap();
        assert_eq!(created, "g1");
        let groups = || run(&GroupsQueryHandler::new(s.clone()), WorkspaceGroups).unwrap();
        assert_eq!(
            groups().groups,
            vec![ProjectGroupDto {
                id: "g1".into(),
                name: "Trabajo".into()
            }]
        );
        let renamed = run(
            &save,
            SaveProjectGroup {
                id: Some("g1".into()),
                name: "Cliente X".into(),
            },
        )
        .unwrap();
        assert_eq!(renamed, "g1");
        assert_eq!(groups().groups[0].name, "Cliente X");
        assert_eq!(
            run(
                &save,
                SaveProjectGroup {
                    id: Some("g1".into()),
                    name: "  ".into()
                }
            )
            .unwrap_err()
            .code,
            "workspace.invalid-group"
        );

        run(
            &AssignProjectGroupHandler::new(s.clone()),
            AssignProjectGroup {
                path: "/r/app".into(),
                group_id: Some("g1".into()),
            },
        )
        .unwrap();
        let dto = run(&GroupsQueryHandler::new(s.clone()), WorkspaceGroups).unwrap();
        assert_eq!(dto.assignments.len(), 1);
        assert_eq!(dto.assignments[0].group_id, "g1");

        run(
            &DeleteProjectGroupHandler::new(s.clone()),
            DeleteProjectGroup { id: "g1".into() },
        )
        .unwrap();
        let dto = run(&GroupsQueryHandler::new(s.clone()), WorkspaceGroups).unwrap();
        assert!(dto.groups.is_empty() && dto.assignments.is_empty());
        assert!(block_on(s.load()).unwrap().assignments().is_empty());
    }

    #[test]
    fn f_19_2_asignar_a_un_grupo_inexistente_falla() {
        let e = run(
            &AssignProjectGroupHandler::new(groups_store()),
            AssignProjectGroup {
                path: "/r/app".into(),
                group_id: Some("nope".into()),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "workspace.unknown-group");
    }

    #[test]
    fn f_19_6_escanear_valida_carpeta_y_profundidad_y_delega() {
        let scanner = Arc::new(FakeScanner {
            results: vec!["/repos/a".into(), "/repos/b".into()],
            ..Default::default()
        });
        let h = ScanFolderQueryHandler::new(scanner.clone());
        let ok = run(
            &h,
            ScanWorkspaceFolder {
                path: " /repos ".into(),
                depth: 3,
            },
        )
        .unwrap();
        assert_eq!(ok.repositories.len(), 2);
        assert_eq!(ok.depth, 3);
        assert_eq!(*scanner.calls.lock().unwrap(), [("/repos".to_string(), 3)]);
        assert_eq!(
            run(
                &h,
                ScanWorkspaceFolder {
                    path: "/repos".into(),
                    depth: 0
                }
            )
            .unwrap_err()
            .code,
            "workspace.invalid-depth"
        );
        assert_eq!(
            run(
                &h,
                ScanWorkspaceFolder {
                    path: "  ".into(),
                    depth: 3
                }
            )
            .unwrap_err()
            .code,
            "workspace.invalid-path"
        );
    }

    #[test]
    fn f_19_6_alta_masiva_registra_solo_repositorios_y_sin_duplicados() {
        let mut inspector = FakeInspector::default();
        inspector.repos.insert("/r/a".into());
        inspector.repos.insert("/r/b".into());
        let s = store();
        let h = AddRepositoriesHandler::new(Arc::new(inspector), s.clone(), clock());
        run(
            &h,
            AddWorkspaceRepositories {
                paths: vec![
                    "/r/a".into(),
                    " /r/a ".into(),
                    "/r/b".into(),
                    "/r/no-es-repo".into(),
                ],
            },
        )
        .unwrap();
        let recents = block_on(s.load()).unwrap();
        assert_eq!(recents.len(), 2);
        assert!(recents.iter().any(|r| r.path == "/r/a"));
        assert!(recents.iter().any(|r| r.path == "/r/b"));
        assert_eq!(
            run(&h, AddWorkspaceRepositories { paths: vec![] })
                .unwrap_err()
                .code,
            "workspace.empty-selection"
        );
    }
}
