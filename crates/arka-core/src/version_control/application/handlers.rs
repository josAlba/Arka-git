//! Casos de uso de `version_control` (un handler por mensaje, constitución IV-V).

use crate::shared::{GitRevision, RepoRelativePath};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use arka_contract::{
    AddRemote, ApplyDiffSelection, AuthorDto, BlameDto, BlameGroupDto, BlameLineDto, BranchesDto,
    Checkout, Commit, CommitDetailDto, CreateBranch, CreateTag, DeleteBranch, DeleteTag,
    DiffApplyModeDto, DiffHunkDto, DiffLineDto, DiffLineKindDto, Discard, Fetch, FileDiffDto,
    FileHistoryEntryDto, FileHistoryPageDto, FilterChipDto, ForcePush, ForcePushPreviewDto,
    GraphPageDto, GraphRowDto, HashDto, LostCommitDto, OperationOutcomeDto, OptimizeRepository,
    Pull, Push, PushTags, RemoteDto, RemoteValidationDto, RemoveRemote, RenameRemote, RepoSizeDto,
    SetRemoteUrl, Stage, Stash, StashApply, StashDrop, StashPop, StatusDto, TagInfoDto,
    TagPushResultDto, Unstage, ValidateBranchName, ValidateCommitMessage, ValidateRemote,
    ValidationDto, VcAuthors, VcBlame, VcBranches, VcCommitDetail, VcCommitFileDiff, VcDiff,
    VcFileDiff, VcFileHistory, VcForcePushPreview, VcHistory, VcRemotes, VcRepoSize, VcStashDiff,
    VcStashes, VcStatus, VcTags, WorktreeChipDto,
};
use async_trait::async_trait;

use super::ports::{
    BranchReader, BranchWriter, CommitHistoryReader, FileHistoryReader, ForcePushPreview, LogEntry,
    LostCommit, OperationOutcome, PatchApplication, PatchGateway, RemoteReader, RemoteWriter,
    RepositoryMaintenanceReader, RepositoryMaintenanceWriter, StashReader, StashWriter, TagReader,
    TagWriter, WorkingTreeReader, WorkingTreeWriter, WorktreeReader, progress_of,
};
use super::worktrees::WorktreeColorStore;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::application::history_cache::{HistoryCache, HistorySession};
use crate::version_control::domain::{
    BlameReport, BranchName, CommitHash, CommitMessage, DiffLineKind, FileDiff, FileHistoryEntry,
    GraphCommitInput, GraphLayout, HistoryFilter, HunkSelection, PatchDirection, RemoteName,
    RepositorySize, TagName, WorkingTreeStatus, Worktree, WorktreeColors, build_selection_patch,
    decorate_refs, diff_fingerprint, parse_file_diff,
};
use crate::workspace::domain::CloneUrl;

/// Rangos de `rev-list` que distinguen lo local sin subir de lo remoto sin integrar (F-02.4).
pub const UNPUSHED_RANGE: &str = "@{upstream}..HEAD";
pub const REMOTE_ONLY_RANGE: &str = "HEAD..@{upstream}";

/// Handler que solo delega en un método del puerto (queries de lectura directa).
macro_rules! delegating_query {
    ($(#[$doc:meta])* $name:ident, $port:ident, $field:ident, $msg:ty => $out:ty, |$p:ident, $m:ident| $body:expr) => {
        $(#[$doc])*
        pub struct $name {
            $field: Arc<dyn $port>,
        }

        impl $name {
            pub fn new($field: Arc<dyn $port>) -> Self {
                Self { $field }
            }
        }

        #[async_trait]
        impl Handler<$msg> for $name {
            async fn handle(&self, $m: $msg, _ctx: &Ctx) -> AppResult<$out> {
                let $p = &self.$field;
                $body.await
            }
        }
    };
}

// ─────────────── Queries ───────────────

/// Agrupa los worktrees por el hash de su HEAD para pintar el chip de color (F-16.6).
fn worktree_chips(
    worktrees: &[Worktree],
    colors: &WorktreeColors,
) -> HashMap<String, Vec<WorktreeChipDto>> {
    let paths: Vec<String> = worktrees.iter().map(|w| w.path.clone()).collect();
    let resolved = colors.resolve(&paths);
    let mut chips: HashMap<String, Vec<WorktreeChipDto>> = HashMap::new();
    for (worktree, color) in worktrees.iter().zip(resolved) {
        if worktree.head.is_empty() {
            continue;
        }
        chips
            .entry(worktree.head.clone())
            .or_default()
            .push(WorktreeChipDto {
                path: worktree.path.clone(),
                branch: worktree.branch.clone(),
                is_main: worktree.is_main,
                color: color.color,
            });
    }
    chips
}

/// F-02.1, F-02.2, F-02.4: página del grafo con carriles, chips y marcas local/remoto.
pub struct HistoryQueryHandler {
    history: Arc<dyn CommitHistoryReader>,
    /// F-16.6: worktrees y colores para etiquetar el HEAD de cada uno en el grafo.
    worktrees: Option<Arc<dyn WorktreeReader>>,
    worktree_colors: Option<Arc<WorktreeColorStore>>,
    /// F-02.1: prefijos ya cargados para no recalcular el grafo en cada página.
    cache: Mutex<HistoryCache>,
}

impl HistoryQueryHandler {
    pub fn new(history: Arc<dyn CommitHistoryReader>) -> Self {
        Self {
            history,
            worktrees: None,
            worktree_colors: None,
            cache: Mutex::new(HistoryCache::default()),
        }
    }

    /// Añade los chips de color de los worktrees al grafo (F-16.6).
    pub fn with_worktrees(
        mut self,
        worktrees: Arc<dyn WorktreeReader>,
        colors: Arc<WorktreeColorStore>,
    ) -> Self {
        self.worktrees = Some(worktrees);
        self.worktree_colors = Some(colors);
        self
    }
}

impl HistoryQueryHandler {
    /// F-16.6: chips de color de los worktrees; un fallo no rompe el historial.
    async fn load_worktree_chips(&self, repo: &str) -> HashMap<String, Vec<WorktreeChipDto>> {
        match (&self.worktrees, &self.worktree_colors) {
            (Some(worktrees), Some(colors)) => {
                let list = worktrees.list(repo).await.unwrap_or_default();
                let colors = colors.load().await.unwrap_or_default();
                worktree_chips(&list, &colors)
            }
            _ => HashMap::new(),
        }
    }

    /// F-02.4: nombres de remoto y hashes sin subir / solo remotos.
    ///
    /// Sin remotos no se lanzan los dos `rev-list`: no hay marcas que calcular.
    async fn load_remote_marks(
        &self,
        repo: &str,
    ) -> (Vec<String>, HashSet<String>, HashSet<String>) {
        let remotes = self.history.remote_names(repo).await.unwrap_or_default();
        if remotes.is_empty() {
            return (remotes, HashSet::new(), HashSet::new());
        }
        let (unpushed, remote_only) = futures::join!(
            self.history.rev_list(repo, UNPUSHED_RANGE),
            self.history.rev_list(repo, REMOTE_ONLY_RANGE),
        );
        (
            remotes,
            unpushed.unwrap_or_default().into_iter().collect(),
            remote_only.unwrap_or_default().into_iter().collect(),
        )
    }
}

fn graph_input(entry: &LogEntry) -> GraphCommitInput {
    GraphCommitInput {
        hash: entry.hash.clone(),
        parents: entry.parents.clone(),
    }
}

/// Proyecta el tramo pedido del prefijo cacheado al DTO del grafo.
fn project_page(
    session: &HistorySession,
    skip: u32,
    limit: u32,
    target: u32,
    chips: Vec<FilterChipDto>,
) -> GraphPageDto {
    let start = (skip as usize).min(session.entries.len());
    let end = start
        .saturating_add(limit as usize)
        .min(session.entries.len());
    let rows = session.entries[start..end]
        .iter()
        .zip(&session.layout.rows()[start..end])
        .map(|(e, l)| GraphRowDto {
            hash: e.hash.clone(),
            short_hash: e.hash.chars().take(7).collect(),
            parents: e.parents.clone(),
            summary: e.summary.clone(),
            author_name: e.author_name.clone(),
            author_email: e.author_email.clone(),
            date: e.date.clone(),
            refs: decorate_refs(&e.decoration, &session.remotes),
            lane: l.lane,
            color: l.color,
            edges: l.edges.clone(),
            width: l.width,
            worktrees: session.chips.get(&e.hash).cloned().unwrap_or_default(),
            unpushed: session.unpushed.contains(&e.hash),
            remote_only: session.remote_only.contains(&e.hash),
        })
        .collect();
    GraphPageDto {
        rows,
        has_more: session.has_more(target),
        chips,
    }
}

#[async_trait]
impl Handler<VcHistory> for HistoryQueryHandler {
    async fn handle(&self, p: VcHistory, _ctx: &Ctx) -> AppResult<GraphPageDto> {
        let filter = HistoryFilter::new(&p.filter)?;
        let target = p.skip.saturating_add(p.limit);
        // `skip == 0` es una recarga (filtro, tick, primera carga): se descarta el prefijo
        // cacheado para no mostrar datos obsoletos. Las páginas siguientes lo continúan.
        // #332: cada recarga abre una generación; una página antigua que termine después no
        // repuebla la caché con la sesión obsoleta.
        let (mut session, generation) = {
            // #415: un pánico previo con el lock tomado no debe tumbar el historial para siempre.
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if p.skip == 0 {
                (None, cache.restart(&p.repo, filter.value()))
            } else {
                (
                    cache.take(&p.repo, filter.value()),
                    cache.generation(&p.repo, filter.value()),
                )
            }
        };

        if session.is_none() {
            let wanted = target.saturating_add(1);
            let (log, marks, chips) = futures::join!(
                self.history.log_page(&p.repo, filter.value(), 0, wanted),
                self.load_remote_marks(&p.repo),
                self.load_worktree_chips(&p.repo),
            );
            let log = log?;
            let (remotes, unpushed, remote_only) = marks;
            let mut entries = log;
            let cut = (target as usize).min(entries.len());
            let probe = if entries.len() > cut {
                Some(entries.remove(cut))
            } else {
                None
            };
            let exhausted = probe.is_none();
            let mut layout = GraphLayout::new();
            let inputs: Vec<GraphCommitInput> = entries.iter().map(graph_input).collect();
            layout.extend(inputs.iter());
            session = Some(HistorySession {
                repo: p.repo.clone(),
                filter: filter.to_dto(),
                entries,
                layout,
                probe,
                exhausted,
                remotes,
                unpushed,
                remote_only,
                chips,
                generation,
            });
        } else if let Some(mut s) = session.take() {
            let wanted = target as usize;
            if s.entries.len() < wanted && !s.exhausted {
                // `have` cuenta la sonda ya leída; se pide justo hasta `target + 1` para no
                // volver a parsear el prefijo y no adelantar el layout de la fila extra.
                let have = s.entries.len() + usize::from(s.probe.is_some());
                let need = wanted.saturating_add(1);
                if have < need {
                    let fetched = self
                        .history
                        .log_page(&p.repo, filter.value(), have as u32, (need - have) as u32)
                        .await?;
                    if let Some(probe) = s.probe.take() {
                        s.push_entry(probe);
                    }
                    let mut iter = fetched.into_iter();
                    while s.entries.len() < wanted {
                        let Some(entry) = iter.next() else {
                            s.exhausted = true;
                            break;
                        };
                        s.push_entry(entry);
                    }
                    if !s.exhausted {
                        s.probe = iter.next();
                        s.exhausted = s.probe.is_none();
                    }
                }
            }
            session = Some(s);
        }

        let page = match session.as_ref() {
            Some(s) => project_page(s, p.skip, p.limit, target, filter.chips()),
            None => GraphPageDto {
                rows: Vec::new(),
                has_more: false,
                chips: filter.chips(),
            },
        };
        if let Some(s) = session {
            self.cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .store(s);
        }
        Ok(page)
    }
}

delegating_query!(
    /// F-02.3: detalle de un commit.
    CommitDetailQueryHandler, CommitHistoryReader, history, VcCommitDetail => CommitDetailDto,
    |h, p| h.commit_detail_at(&p.repo, &p.hash, p.parent.as_deref())
);
delegating_query!(
    /// F-02.3: diff de un archivo dentro de un commit.
    CommitFileDiffQueryHandler, CommitHistoryReader, history, VcCommitFileDiff => String,
    |h, p| h.commit_file_diff_at(&p.repo, &p.hash, &p.path, p.parent.as_deref())
);
delegating_query!(
    /// F-02.2: autores para el filtro.
    AuthorsQueryHandler, CommitHistoryReader, history, VcAuthors => Vec<AuthorDto>,
    |h, p| h.authors(&p.repo)
);

/// F-11: máximo de commits que devuelve una página de historial de archivo.
pub const MAX_FILE_HISTORY_LIMIT: u32 = 200;

fn file_history_entry_dto(entry: FileHistoryEntry) -> FileHistoryEntryDto {
    FileHistoryEntryDto {
        short_hash: entry.hash.chars().take(7).collect(),
        hash: entry.hash,
        summary: entry.summary,
        author_name: entry.author_name,
        author_email: entry.author_email,
        date: entry.date,
        status: entry.status,
        path: entry.path,
        previous_path: entry.previous_path,
    }
}

/// F-11: historial de un archivo siguiendo renombrados y con paginación.
pub struct FileHistoryQueryHandler {
    history: Arc<dyn FileHistoryReader>,
}

impl FileHistoryQueryHandler {
    pub fn new(history: Arc<dyn FileHistoryReader>) -> Self {
        Self { history }
    }
}

#[async_trait]
impl Handler<VcFileHistory> for FileHistoryQueryHandler {
    async fn handle(&self, p: VcFileHistory, _ctx: &Ctx) -> AppResult<FileHistoryPageDto> {
        safe_diff_path(&p.path)?;
        let limit = p.limit.clamp(1, MAX_FILE_HISTORY_LIMIT);
        let wanted = p.skip.saturating_add(limit).saturating_add(1);
        let entries = self.history.file_history(&p.repo, &p.path, wanted).await?;
        let start = (p.skip as usize).min(entries.len());
        let take = (limit as usize).min(entries.len() - start);
        let has_more = entries.len() > start + take;
        let rows = entries
            .into_iter()
            .skip(start)
            .take(take)
            .map(file_history_entry_dto)
            .collect();
        Ok(FileHistoryPageDto { rows, has_more })
    }
}

fn blame_dto(path: &str, report: BlameReport) -> BlameDto {
    BlameDto {
        path: path.to_string(),
        binary: report.binary,
        total_lines: report.total_lines,
        groups: report
            .groups
            .into_iter()
            .map(|group| BlameGroupDto {
                short_hash: group.commit.hash.chars().take(7).collect(),
                hash: group.commit.hash,
                author_name: group.commit.author_name,
                author_email: group.commit.author_email,
                date: group.commit.date,
                summary: group.commit.summary,
                uncommitted: group.commit.uncommitted,
                lines: group
                    .lines
                    .into_iter()
                    .map(|line| BlameLineDto {
                        line_no: line.line_no,
                        text: line.text,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// F-11: blame agrupado por commit consecutivo.
pub struct BlameQueryHandler {
    history: Arc<dyn FileHistoryReader>,
}

impl BlameQueryHandler {
    pub fn new(history: Arc<dyn FileHistoryReader>) -> Self {
        Self { history }
    }
}

#[async_trait]
impl Handler<VcBlame> for BlameQueryHandler {
    async fn handle(&self, p: VcBlame, _ctx: &Ctx) -> AppResult<BlameDto> {
        safe_diff_path(&p.path)?;
        let report = self.history.blame(&p.repo, &p.path).await?;
        Ok(blame_dto(&p.path, report))
    }
}
delegating_query!(
    /// F-04.1: diff de un archivo del árbol de trabajo.
    DiffQueryHandler, WorkingTreeReader, wt, VcDiff => String,
    |w, p| w.diff(&p.repo, &p.path, p.staged)
);
/// Proyecta el diff de dominio al DTO que consume la UI, con numeración y huella.
fn file_diff_dto(path: &str, raw: &str, diff: &FileDiff) -> FileDiffDto {
    let mut added = 0u32;
    let mut removed = 0u32;
    let hunks = diff
        .hunks
        .iter()
        .enumerate()
        .map(|(hunk_index, hunk)| {
            let mut old_no = hunk.old_start;
            let mut new_no = hunk.new_start;
            let lines = hunk
                .lines
                .iter()
                .enumerate()
                .map(|(index, line)| {
                    let (kind, line_old, line_new) = match line.kind {
                        DiffLineKind::Context => {
                            let nos = (Some(old_no), Some(new_no));
                            old_no += 1;
                            new_no += 1;
                            (DiffLineKindDto::Context, nos.0, nos.1)
                        }
                        DiffLineKind::Add => {
                            let no = new_no;
                            new_no += 1;
                            added += 1;
                            (DiffLineKindDto::Add, None, Some(no))
                        }
                        DiffLineKind::Remove => {
                            let no = old_no;
                            old_no += 1;
                            removed += 1;
                            (DiffLineKindDto::Remove, Some(no), None)
                        }
                    };
                    DiffLineDto {
                        index: index as u32,
                        kind,
                        text: line.text.clone(),
                        old_no: line_old,
                        new_no: line_new,
                        no_newline: line.no_newline,
                    }
                })
                .collect();
            DiffHunkDto {
                index: hunk_index as u32,
                old_start: hunk.old_start,
                old_count: hunk.old_count,
                new_start: hunk.new_start,
                new_count: hunk.new_count,
                section: hunk.section.clone(),
                lines,
            }
        })
        .collect();
    FileDiffDto {
        path: path.to_string(),
        fingerprint: diff_fingerprint(raw),
        binary: diff.binary,
        added,
        removed,
        hunks,
    }
}

/// F-04.2: diff estructurado de un archivo con hunks y líneas numeradas.
pub struct FileDiffQueryHandler {
    wt: Arc<dyn WorkingTreeReader>,
}

impl FileDiffQueryHandler {
    pub fn new(wt: Arc<dyn WorkingTreeReader>) -> Self {
        Self { wt }
    }
}

#[async_trait]
impl Handler<VcFileDiff> for FileDiffQueryHandler {
    async fn handle(&self, p: VcFileDiff, _ctx: &Ctx) -> AppResult<FileDiffDto> {
        safe_diff_path(&p.path)?;
        let raw = self.wt.diff(&p.repo, &p.path, p.staged).await?;
        let diff = parse_file_diff(&raw);
        Ok(file_diff_dto(&p.path, &raw, &diff))
    }
}

delegating_query!(
    /// F-05: ramas, tags y remotos.
    BranchesQueryHandler, BranchReader, branches, VcBranches => BranchesDto,
    |b, p| b.list(&p.repo)
);

/// F-04.1: estado del árbol de trabajo separado en staged / unstaged / conflictos.
pub struct StatusQueryHandler {
    wt: Arc<dyn WorkingTreeReader>,
}

impl StatusQueryHandler {
    pub fn new(wt: Arc<dyn WorkingTreeReader>) -> Self {
        Self { wt }
    }
}

#[async_trait]
impl Handler<VcStatus> for StatusQueryHandler {
    async fn handle(&self, p: VcStatus, _ctx: &Ctx) -> AppResult<StatusDto> {
        let s = self.wt.status(&p.repo).await?;
        let status = WorkingTreeStatus::new(s.files);
        Ok(StatusDto {
            detached: s.branch.is_none(),
            branch: s.branch,
            head: s.head,
            upstream: s.upstream,
            ahead: s.ahead,
            behind: s.behind,
            staged: status.staged(),
            unstaged: status.unstaged(),
            conflicted: status.conflicted(),
            operation: s.operation,
            can_commit: status.can_commit(false),
            submodules: s.submodules,
        })
    }
}

/// F-17.1: proyección del VO al DTO que consume la UI.
pub(crate) fn repo_size_dto(size: &RepositorySize, baseline_bytes: Option<u64>) -> RepoSizeDto {
    let savings = baseline_bytes.map(|before| size.savings_from(before));
    RepoSizeDto {
        loose_objects: size.loose_objects,
        packed_objects: size.in_pack,
        packs: size.packs,
        loose_size_bytes: size.loose_size_kib.saturating_mul(1024),
        pack_size_bytes: size.pack_size_kib.saturating_mul(1024),
        prune_packable: size.prune_packable,
        garbage_objects: size.garbage,
        garbage_size_bytes: size.garbage_size_kib.saturating_mul(1024),
        total_bytes: size.total_bytes(),
        saved_bytes: savings.map(|s| s.bytes),
        saved_percent: savings.map(|s| s.percent),
    }
}

/// F-17.1: tamaño actual del repositorio (y ahorro si se compara con un total anterior).
pub struct RepoSizeQueryHandler {
    maintenance: Arc<dyn RepositoryMaintenanceReader>,
}

impl RepoSizeQueryHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceReader>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<VcRepoSize> for RepoSizeQueryHandler {
    async fn handle(&self, p: VcRepoSize, _ctx: &Ctx) -> AppResult<RepoSizeDto> {
        let size = self.maintenance.size(&p.repo).await?;
        Ok(repo_size_dto(&size, p.baseline_bytes))
    }
}

fn validation<T>(r: AppResult<T>, warnings: impl FnOnce(&T) -> Vec<String>) -> ValidationDto {
    match r {
        Ok(v) => ValidationDto {
            valid: true,
            error: None,
            warnings: warnings(&v),
        },
        Err(e) => ValidationDto {
            valid: false,
            error: Some(e.message),
            warnings: vec![],
        },
    }
}

/// F-05: validación inline del nombre de rama.
pub struct ValidateBranchNameHandler;

#[async_trait]
impl Handler<ValidateBranchName> for ValidateBranchNameHandler {
    async fn handle(&self, p: ValidateBranchName, _ctx: &Ctx) -> AppResult<ValidationDto> {
        Ok(validation(BranchName::new(&p.name), |_| vec![]))
    }
}

/// F-04.4: validación inline del mensaje de commit (con avisos).
pub struct ValidateCommitMessageHandler;

#[async_trait]
impl Handler<ValidateCommitMessage> for ValidateCommitMessageHandler {
    async fn handle(&self, p: ValidateCommitMessage, _ctx: &Ctx) -> AppResult<ValidationDto> {
        let r = CommitMessage::new(&p.summary, &p.body);
        Ok(validation(r, |m| {
            m.warnings()
                .into_iter()
                .map(|w| w.as_str().to_string())
                .collect()
        }))
    }
}

// ─────────────── Commands ───────────────

fn require_paths(paths: &[String]) -> AppResult<()> {
    if paths.is_empty() {
        fail("vc.no-paths", "No hay archivos seleccionados")
    } else {
        Ok(())
    }
}

/// Handler de staging parametrizado por la operación del puerto (F-04.2, F-04.3).
macro_rules! paths_command {
    ($(#[$doc:meta])* $name:ident, $msg:ty, $method:ident) => {
        $(#[$doc])*
        pub struct $name {
            wt: Arc<dyn WorkingTreeWriter>,
        }

        impl $name {
            pub fn new(wt: Arc<dyn WorkingTreeWriter>) -> Self {
                Self { wt }
            }
        }

        #[async_trait]
        impl Handler<$msg> for $name {
            async fn handle(&self, p: $msg, _ctx: &Ctx) -> AppResult<()> {
                require_paths(&p.paths)?;
                self.wt.$method(&p.repo, &p.paths).await
            }
        }
    };
}

paths_command!(
    /// F-04.2: añadir a staged.
    StageHandler,
    Stage,
    stage
);
paths_command!(
    /// F-04.2: sacar de staged.
    UnstageHandler,
    Unstage,
    unstage
);
paths_command!(
    /// F-04.3: descartar cambios (la UI confirma antes con previsualización).
    DiscardHandler,
    Discard,
    discard
);

/// La ruta debe ser relativa, no vacía y no escapar del repositorio.
pub(crate) fn safe_diff_path(path: &str) -> AppResult<()> {
    RepoRelativePath::parse(
        path,
        "vc.path-outside-repo",
        format!("Ruta no válida: {path}"),
    )
    .map(|_| ())
}

/// F-04.2/F-04.3: aplica solo los hunks/líneas marcados; el backend recalcula el diff actual.
pub struct ApplyDiffSelectionHandler {
    wt: Arc<dyn WorkingTreeReader>,
    patches: Arc<dyn PatchGateway>,
}

impl ApplyDiffSelectionHandler {
    pub fn new(wt: Arc<dyn WorkingTreeReader>, patches: Arc<dyn PatchGateway>) -> Self {
        Self { wt, patches }
    }
}

#[async_trait]
impl Handler<ApplyDiffSelection> for ApplyDiffSelectionHandler {
    async fn handle(&self, p: ApplyDiffSelection, _ctx: &Ctx) -> AppResult<()> {
        safe_diff_path(&p.path)?;
        let (staged, direction, application) = match p.mode {
            DiffApplyModeDto::Stage => (false, PatchDirection::Forward, PatchApplication::Stage),
            DiffApplyModeDto::Unstage => (true, PatchDirection::Reverse, PatchApplication::Unstage),
            DiffApplyModeDto::Discard => {
                (false, PatchDirection::Reverse, PatchApplication::Discard)
            }
        };
        // Nunca se acepta un patch de la UI: se relee el diff y se comprueba que no ha cambiado.
        let raw = self.wt.diff(&p.repo, &p.path, staged).await?;
        if diff_fingerprint(&raw) != p.fingerprint {
            return fail(
                "vc.diff-changed",
                "El archivo ha cambiado desde que se cargó el diff. Recarga los cambios y vuelve a seleccionar.",
            );
        }
        let diff = parse_file_diff(&raw);
        let selection: Vec<HunkSelection> = p
            .hunks
            .iter()
            .map(|h| HunkSelection {
                hunk: h.hunk as usize,
                lines: h.lines.iter().map(|l| *l as usize).collect(),
            })
            .collect();
        let patch = build_selection_patch(&diff, &selection, direction)?;
        self.patches.apply(&p.repo, &patch, application).await
    }
}

/// F-04.4, F-04.5: crear commit validando mensaje, staged y conflictos.
pub struct CommitHandler {
    wt: Arc<dyn WorkingTreeReader>,
    writer: Arc<dyn WorkingTreeWriter>,
}

impl CommitHandler {
    pub fn new<T: WorkingTreeReader + WorkingTreeWriter + 'static>(wt: Arc<T>) -> Self {
        let reader: Arc<dyn WorkingTreeReader> = wt.clone();
        let writer: Arc<dyn WorkingTreeWriter> = wt;
        Self { wt: reader, writer }
    }
}

#[async_trait]
impl Handler<Commit> for CommitHandler {
    async fn handle(&self, p: Commit, _ctx: &Ctx) -> AppResult<HashDto> {
        let message = CommitMessage::new(&p.summary, &p.body)?;
        let status = WorkingTreeStatus::new(self.wt.status(&p.repo).await?.files);
        if status.has_conflicts() {
            return fail(
                "commit.conflicts",
                "Resuelve los conflictos antes de hacer commit",
            );
        }
        if !status.can_commit(p.amend) {
            return fail(
                "commit.nothing-staged",
                "No hay cambios en staged para hacer commit",
            );
        }
        self.writer
            .commit(&p.repo, &message.to_string(), p.amend, p.no_verify)
            .await
    }
}

/// F-05: cambiar de rama o commit.
pub struct CheckoutHandler {
    branches: Arc<dyn BranchWriter>,
}

impl CheckoutHandler {
    pub fn new(branches: Arc<dyn BranchWriter>) -> Self {
        Self { branches }
    }
}

#[async_trait]
impl Handler<Checkout> for CheckoutHandler {
    async fn handle(&self, p: Checkout, _ctx: &Ctx) -> AppResult<()> {
        let reference = GitRevision::parse(&p.reference, "vc.invalid-ref", "Referencia no válida")?;
        self.branches.checkout(&p.repo, reference.value()).await
    }
}

/// F-05: crear rama desde un punto de partida.
pub struct CreateBranchHandler {
    branches: Arc<dyn BranchWriter>,
}

impl CreateBranchHandler {
    pub fn new(branches: Arc<dyn BranchWriter>) -> Self {
        Self { branches }
    }
}

#[async_trait]
impl Handler<CreateBranch> for CreateBranchHandler {
    async fn handle(&self, p: CreateBranch, _ctx: &Ctx) -> AppResult<()> {
        let name = BranchName::new(&p.name)?;
        let from = GitRevision::parse(&p.from, "vc.invalid-ref", "Punto de partida no válido")?;
        self.branches
            .create(&p.repo, name.value(), from.value(), p.checkout)
            .await
    }
}

/// F-05: borrar rama (nunca la actual).
pub struct DeleteBranchHandler {
    branches: Arc<dyn BranchReader>,
    writer: Arc<dyn BranchWriter>,
}

impl DeleteBranchHandler {
    pub fn new<T: BranchReader + BranchWriter + 'static>(branches: Arc<T>) -> Self {
        let reader: Arc<dyn BranchReader> = branches.clone();
        let writer: Arc<dyn BranchWriter> = branches;
        Self {
            branches: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<DeleteBranch> for DeleteBranchHandler {
    async fn handle(&self, p: DeleteBranch, _ctx: &Ctx) -> AppResult<()> {
        let name = BranchName::new(&p.name)?;
        if let Ok(list) = self.branches.list(&p.repo).await
            && list
                .local
                .iter()
                .any(|b| b.short_name == p.name && b.is_current)
        {
            return fail(
                "branch.delete-current",
                "No puedes borrar la rama en la que estás. Cambia a otra primero.",
            );
        }
        self.writer.delete(&p.repo, name.value(), p.force).await
    }
}

/// F-08: fetch con progreso en streaming.
pub struct FetchHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl FetchHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<Fetch> for FetchHandler {
    async fn handle(&self, p: Fetch, ctx: &Ctx) -> AppResult<()> {
        self.remotes
            .fetch(&p.repo, p.unattended, progress_of(ctx))
            .await
    }
}

/// F-08: pull (merge o rebase) con progreso en streaming.
pub struct PullHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl PullHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<Pull> for PullHandler {
    async fn handle(&self, p: Pull, ctx: &Ctx) -> AppResult<()> {
        self.remotes
            .pull(&p.repo, p.rebase, p.ff_only, progress_of(ctx))
            .await
    }
}

/// F-06: guarda los cambios en el stash.
pub struct StashHandler {
    tree: Arc<dyn WorkingTreeReader>,
    writer: Arc<dyn WorkingTreeWriter>,
}

impl StashHandler {
    pub fn new<T: WorkingTreeReader + WorkingTreeWriter + 'static>(tree: Arc<T>) -> Self {
        let reader: Arc<dyn WorkingTreeReader> = tree.clone();
        let writer: Arc<dyn WorkingTreeWriter> = tree;
        Self {
            tree: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<Stash> for StashHandler {
    async fn handle(&self, p: Stash, _ctx: &Ctx) -> AppResult<()> {
        // #92: `git stash push` en un árbol limpio no crea nada y aun así devuelve 0.
        // Se comprueba antes para no presentar un éxito falso.
        let status = WorkingTreeStatus::new(self.tree.status(&p.repo).await?.files);
        if !status.has_stashable_changes(p.include_untracked) {
            return fail(
                "git.nothing-to-stash",
                "No hay cambios que guardar en el stash. Modifica archivos con seguimiento o activa «Incluir archivos sin seguimiento».",
            );
        }
        self.writer
            .stash(&p.repo, p.message.as_deref(), p.include_untracked)
            .await
    }
}

fn outcome(dto: OperationOutcome) -> OperationOutcomeDto {
    OperationOutcomeDto {
        operation: dto.operation,
        in_progress: dto.in_progress,
        conflicted_files: dto.conflicted_files,
        message: dto.message,
        branch_results: Vec::new(),
    }
}

/// F-09: lista la pila de stashes.
pub struct StashesQueryHandler {
    stashes: Arc<dyn StashReader>,
}

impl StashesQueryHandler {
    pub fn new(stashes: Arc<dyn StashReader>) -> Self {
        Self { stashes }
    }
}

#[async_trait]
impl Handler<VcStashes> for StashesQueryHandler {
    async fn handle(&self, p: VcStashes, _ctx: &Ctx) -> AppResult<Vec<arka_contract::StashDto>> {
        Ok(self
            .stashes
            .list(&p.repo)
            .await?
            .into_iter()
            .map(|s| arka_contract::StashDto {
                index: s.index,
                commit: s.commit,
                message: s.message,
                branch: s.branch,
                date: s.date,
                base: s.base,
            })
            .collect())
    }
}

/// F-09: diff de un stash concreto.
pub struct StashDiffQueryHandler {
    stashes: Arc<dyn StashReader>,
}

impl StashDiffQueryHandler {
    pub fn new(stashes: Arc<dyn StashReader>) -> Self {
        Self { stashes }
    }
}

#[async_trait]
impl Handler<VcStashDiff> for StashDiffQueryHandler {
    async fn handle(&self, p: VcStashDiff, _ctx: &Ctx) -> AppResult<String> {
        self.stashes.diff(&p.repo, p.index).await
    }
}

/// F-09: `apply`/`pop`/`drop` solo si el stash indicado existe (código estable, #92).
async fn require_stash(
    stashes: &Arc<dyn StashReader>,
    repo: &str,
    index: u32,
    action: &str,
) -> AppResult<()> {
    let list = stashes.list(repo).await?;
    if list.iter().any(|s| s.index == index) {
        return Ok(());
    }
    if list.is_empty() {
        return fail("stash.none", format!("No hay stashes que {action}"));
    }
    fail(
        "stash.not-found",
        format!("No existe stash@{{{index}}}. Elige uno de los stashes de la lista."),
    )
}

/// F-09: aplica un stash sin borrarlo.
pub struct StashApplyHandler {
    stashes: Arc<dyn StashReader>,
    writer: Arc<dyn StashWriter>,
}

impl StashApplyHandler {
    pub fn new<T: StashReader + StashWriter + 'static>(stashes: Arc<T>) -> Self {
        let reader: Arc<dyn StashReader> = stashes.clone();
        let writer: Arc<dyn StashWriter> = stashes;
        Self {
            stashes: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<StashApply> for StashApplyHandler {
    async fn handle(&self, p: StashApply, _ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        require_stash(&self.stashes, &p.repo, p.index, "aplicar").await?;
        Ok(outcome(self.writer.apply(&p.repo, p.index).await?))
    }
}

/// F-09: recupera (y elimina) un stash; por defecto, el último.
pub struct StashPopHandler {
    stashes: Arc<dyn StashReader>,
    writer: Arc<dyn StashWriter>,
}

impl StashPopHandler {
    pub fn new<T: StashReader + StashWriter + 'static>(stashes: Arc<T>) -> Self {
        let reader: Arc<dyn StashReader> = stashes.clone();
        let writer: Arc<dyn StashWriter> = stashes;
        Self {
            stashes: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<StashPop> for StashPopHandler {
    async fn handle(&self, p: StashPop, _ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let index = p.index.unwrap_or(0);
        require_stash(&self.stashes, &p.repo, index, "recuperar").await?;
        Ok(outcome(self.writer.pop(&p.repo, index).await?))
    }
}

/// F-09: borra un stash sin aplicarlo.
pub struct StashDropHandler {
    stashes: Arc<dyn StashReader>,
    writer: Arc<dyn StashWriter>,
}

impl StashDropHandler {
    pub fn new<T: StashReader + StashWriter + 'static>(stashes: Arc<T>) -> Self {
        let reader: Arc<dyn StashReader> = stashes.clone();
        let writer: Arc<dyn StashWriter> = stashes;
        Self {
            stashes: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<StashDrop> for StashDropHandler {
    async fn handle(&self, p: StashDrop, _ctx: &Ctx) -> AppResult<()> {
        require_stash(&self.stashes, &p.repo, p.index, "borrar").await?;
        self.writer.discard(&p.repo, p.index).await
    }
}

/// F-10: lista los tags locales con su estado de publicación.
pub struct TagsQueryHandler {
    tags: Arc<dyn TagReader>,
}

impl TagsQueryHandler {
    pub fn new(tags: Arc<dyn TagReader>) -> Self {
        Self { tags }
    }
}

#[async_trait]
impl Handler<VcTags> for TagsQueryHandler {
    async fn handle(&self, p: VcTags, _ctx: &Ctx) -> AppResult<Vec<TagInfoDto>> {
        Ok(self
            .tags
            .list(&p.repo)
            .await?
            .into_iter()
            .map(|t| TagInfoDto {
                name: t.name,
                head: t.head,
                annotated: t.annotated,
                date: t.date,
                message: t.message,
                published: t.published,
            })
            .collect())
    }
}

pub struct PublishedTagsQueryHandler(pub Arc<dyn TagReader>);

#[async_trait]
impl Handler<arka_contract::VcPublishedTags> for PublishedTagsQueryHandler {
    async fn handle(
        &self,
        p: arka_contract::VcPublishedTags,
        _ctx: &Ctx,
    ) -> AppResult<Vec<String>> {
        self.0.published_names(&p.repo).await
    }
}

/// F-10: crea un tag ligero o anotado.
pub struct CreateTagHandler {
    tags: Arc<dyn TagWriter>,
}

impl CreateTagHandler {
    pub fn new(tags: Arc<dyn TagWriter>) -> Self {
        Self { tags }
    }
}

#[async_trait]
impl Handler<CreateTag> for CreateTagHandler {
    async fn handle(&self, p: CreateTag, _ctx: &Ctx) -> AppResult<()> {
        let name = TagName::new(&p.name)?;
        let target = GitRevision::parse(&p.target, "vc.invalid-ref", "Punto de partida no válido")?;
        let message = p.message.as_deref().filter(|m| !m.trim().is_empty());
        self.tags
            .create(&p.repo, name.value(), target.value(), message)
            .await
    }
}

/// F-10: borra un tag local y, opcionalmente, su referencia remota.
pub struct DeleteTagHandler {
    tags: Arc<dyn TagWriter>,
}

impl DeleteTagHandler {
    pub fn new(tags: Arc<dyn TagWriter>) -> Self {
        Self { tags }
    }
}

#[async_trait]
impl Handler<DeleteTag> for DeleteTagHandler {
    async fn handle(&self, p: DeleteTag, _ctx: &Ctx) -> AppResult<()> {
        let name = TagName::new(&p.name)?;
        self.tags.delete(&p.repo, name.value(), p.remote).await
    }
}

/// F-10: publica uno o todos los tags con progreso y resultado por tag.
pub struct PushTagsHandler {
    tags: Arc<dyn TagReader>,
    writer: Arc<dyn TagWriter>,
}

impl PushTagsHandler {
    pub fn new<T: TagReader + TagWriter + 'static>(tags: Arc<T>) -> Self {
        let reader: Arc<dyn TagReader> = tags.clone();
        let writer: Arc<dyn TagWriter> = tags;
        Self {
            tags: reader,
            writer,
        }
    }
}

#[async_trait]
impl Handler<PushTags> for PushTagsHandler {
    async fn handle(&self, p: PushTags, ctx: &Ctx) -> AppResult<Vec<TagPushResultDto>> {
        let names = if p.names.is_empty() {
            self.tags
                .list(&p.repo)
                .await?
                .into_iter()
                .map(|t| t.name)
                .collect::<Vec<_>>()
        } else {
            p.names
                .iter()
                .map(|n| TagName::new(n).map(|t| t.value().to_string()))
                .collect::<AppResult<Vec<_>>>()?
        };
        if names.is_empty() {
            return fail("tag.none", "No hay tags que publicar");
        }
        Ok(self
            .writer
            .push(&p.repo, &names, progress_of(ctx))
            .await?
            .into_iter()
            .map(|r| TagPushResultDto {
                name: r.name,
                ok: r.ok,
                message: r.message,
            })
            .collect())
    }
}

/// F-17.1: optimiza el almacén de objetos (`git gc --prune=now`) con progreso en streaming.
pub struct OptimizeRepositoryHandler {
    maintenance: Arc<dyn RepositoryMaintenanceWriter>,
}

impl OptimizeRepositoryHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceWriter>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<OptimizeRepository> for OptimizeRepositoryHandler {
    async fn handle(&self, p: OptimizeRepository, ctx: &Ctx) -> AppResult<()> {
        let command = if p.aggressive {
            "git gc --prune=now --aggressive"
        } else {
            "git gc --prune=now"
        };
        ctx.emit(format!("Empaquetando objetos con {command}…"));
        self.maintenance
            .optimize(
                &p.repo,
                p.aggressive,
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await
    }
}

/// F-08: push con progreso en streaming.
pub struct PushHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl PushHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<Push> for PushHandler {
    async fn handle(&self, p: Push, ctx: &Ctx) -> AppResult<()> {
        self.remotes
            .push(&p.repo, p.set_upstream, progress_of(ctx))
            .await
    }
}

/// F-08: lista de remotos configurados.
pub struct RemotesQueryHandler {
    remotes: Arc<dyn RemoteReader>,
}

impl RemotesQueryHandler {
    pub fn new(remotes: Arc<dyn RemoteReader>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<VcRemotes> for RemotesQueryHandler {
    async fn handle(&self, p: VcRemotes, _ctx: &Ctx) -> AppResult<Vec<RemoteDto>> {
        self.remotes.list(&p.repo).await
    }
}

fn validate_remote_name(raw: &str) -> AppResult<RemoteName> {
    RemoteName::new(raw)
}

fn validate_remote_url(raw: &str) -> AppResult<()> {
    CloneUrl::new(raw)
        .map(drop)
        .map_err(|e| crate::shared::DomainError::new("remote.invalid-url", e.message))
}

fn optional_push_url(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|u| !u.is_empty())
}

/// F-08: validación en vivo del nombre y la URL de un remoto.
pub struct ValidateRemoteHandler;

#[async_trait]
impl Handler<ValidateRemote> for ValidateRemoteHandler {
    async fn handle(&self, p: ValidateRemote, _ctx: &Ctx) -> AppResult<RemoteValidationDto> {
        let name_error = RemoteName::new(&p.name).err().map(|e| e.message);
        let url_error = CloneUrl::new(&p.url).err().map(|e| e.message);
        Ok(RemoteValidationDto {
            valid: name_error.is_none() && url_error.is_none(),
            name_error,
            url_error,
        })
    }
}

/// F-08: añadir un remoto con URL de push opcional.
pub struct AddRemoteHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl AddRemoteHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<AddRemote> for AddRemoteHandler {
    async fn handle(&self, p: AddRemote, _ctx: &Ctx) -> AppResult<()> {
        let name = validate_remote_name(&p.name)?;
        validate_remote_url(&p.url)?;
        let push = optional_push_url(p.push_url.as_deref());
        if let Some(url) = push {
            validate_remote_url(url)?;
        }
        self.remotes
            .add(&p.repo, name.value(), p.url.trim(), push)
            .await
    }
}

/// F-08: renombrar un remoto (git actualiza las ramas de seguimiento).
pub struct RenameRemoteHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl RenameRemoteHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<RenameRemote> for RenameRemoteHandler {
    async fn handle(&self, p: RenameRemote, _ctx: &Ctx) -> AppResult<()> {
        let from = validate_remote_name(&p.from)?;
        let to = validate_remote_name(&p.to)?;
        self.remotes.rename(&p.repo, from.value(), to.value()).await
    }
}

/// F-08: cambiar la URL de fetch y, opcionalmente, la de push.
pub struct SetRemoteUrlHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl SetRemoteUrlHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<SetRemoteUrl> for SetRemoteUrlHandler {
    async fn handle(&self, p: SetRemoteUrl, _ctx: &Ctx) -> AppResult<()> {
        let name = validate_remote_name(&p.name)?;
        validate_remote_url(&p.fetch_url)?;
        let push = optional_push_url(p.push_url.as_deref());
        if let Some(url) = push {
            validate_remote_url(url)?;
        }
        self.remotes
            .set_url(&p.repo, name.value(), p.fetch_url.trim(), push)
            .await
    }
}

/// F-08: borrar un remoto (no borra commits del servidor).
pub struct RemoveRemoteHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl RemoveRemoteHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<RemoveRemote> for RemoveRemoteHandler {
    async fn handle(&self, p: RemoveRemote, _ctx: &Ctx) -> AppResult<()> {
        let name = validate_remote_name(&p.name)?;
        self.remotes.remove(&p.repo, name.value()).await
    }
}

fn lost_commit(c: LostCommit) -> LostCommitDto {
    LostCommitDto {
        hash: c.hash,
        short_hash: c.short_hash,
        summary: c.summary,
        author_name: c.author_name,
        date: c.date,
    }
}

fn force_push_preview_dto(p: ForcePushPreview) -> ForcePushPreviewDto {
    ForcePushPreviewDto {
        remote: p.remote,
        branch: p.branch,
        remote_ref: p.remote_ref,
        local_hash: p.local_hash,
        remote_hash: p.remote_hash,
        fast_forward: p.fast_forward,
        lost_commits: p.lost_commits.into_iter().map(lost_commit).collect(),
    }
}

/// F-08: previsualiza el force push comparando local con la rama remota real.
pub struct ForcePushPreviewHandler {
    remotes: Arc<dyn RemoteReader>,
}

impl ForcePushPreviewHandler {
    pub fn new(remotes: Arc<dyn RemoteReader>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<VcForcePushPreview> for ForcePushPreviewHandler {
    async fn handle(&self, p: VcForcePushPreview, _ctx: &Ctx) -> AppResult<ForcePushPreviewDto> {
        if let Some(remote) = p.remote.as_deref() {
            validate_remote_name(remote)?;
        }
        if let Some(branch) = p.branch.as_deref() {
            BranchName::new(branch)?;
        }
        self.remotes
            .force_push_preview(&p.repo, p.remote.as_deref(), p.branch.as_deref())
            .await
            .map(force_push_preview_dto)
    }
}

/// F-08: force push exclusivamente con `--force-with-lease`.
pub struct ForcePushHandler {
    remotes: Arc<dyn RemoteWriter>,
}

impl ForcePushHandler {
    pub fn new(remotes: Arc<dyn RemoteWriter>) -> Self {
        Self { remotes }
    }
}

#[async_trait]
impl Handler<ForcePush> for ForcePushHandler {
    async fn handle(&self, p: ForcePush, ctx: &Ctx) -> AppResult<()> {
        let remote = validate_remote_name(&p.remote)?;
        let branch = BranchName::new(&p.branch)?;
        let expected = p
            .expected_remote
            .as_deref()
            .map(CommitHash::new)
            .transpose()?;
        self.remotes
            .force_push(
                &p.repo,
                remote.value(),
                branch.value(),
                expected.as_ref().map(CommitHash::value),
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use arka_contract::*;

    use futures::executor::block_on;

    use super::*;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::shared::{Ctx, DocumentStore, DomainError, InMemoryDocumentStore};
    use crate::version_control::application::fakes::*;
    use crate::version_control::application::ports::IntegrationReader;
    use crate::version_control::application::ports::{LogEntry, RepoStatus};
    use crate::version_control::domain::{
        GraphRowLayout, StashEntry, TagEntry, Worktree, WorktreeColors, layout_graph,
    };

    fn entry(hash: &str, parents: &[&str], decoration: &str) -> LogEntry {
        LogEntry {
            hash: hash.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author_name: "Ana".into(),
            author_email: "ana@x.com".into(),
            date: "2026-11-01T10:00:00Z".into(),
            decoration: decoration.into(),
            summary: format!("msg {hash}"),
        }
    }

    fn file(path: &str, index: FileState, worktree: FileState) -> FileChangeDto {
        FileChangeDto {
            path: path.into(),
            original_path: None,
            index,
            worktree,
        }
    }

    fn history(h: FakeHistory) -> HistoryQueryHandler {
        HistoryQueryHandler::new(Arc::new(h))
    }

    fn wt(path: &str, head: &str, branch: &str, is_main: bool) -> Worktree {
        Worktree {
            path: path.into(),
            head: head.into(),
            branch: Some(branch.into()),
            is_main,
            is_locked: false,
            lock_reason: None,
            is_prunable: false,
            prunable_reason: None,
            is_detached: false,
        }
    }

    fn vc_history(filter: HistoryFilterDto, skip: u32, limit: u32) -> VcHistory {
        VcHistory {
            repo: "/r".into(),
            filter,
            skip,
            limit,
        }
    }

    fn commit(summary: &str, body: &str, amend: bool) -> Commit {
        Commit {
            repo: "/r".into(),
            summary: summary.into(),
            body: body.into(),
            amend,
            no_verify: false,
        }
    }

    fn paths(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // ── F-02 Historial ──

    #[test]
    fn f_02_devuelve_filas_con_carriles_chips_y_has_more() {
        let mut h = FakeHistory::new();
        h.entries = vec![
            entry("c3", &["c2"], "HEAD -> main, origin/main"),
            entry("c2", &["c1"], ""),
            entry("c1", &[], ""),
        ];
        let filter = HistoryFilterDto {
            author: Some("ana".into()),
            ..Default::default()
        };
        let page = run(&history(h), vc_history(filter, 0, 2)).unwrap();
        assert_eq!(
            page.rows
                .iter()
                .map(|r| r.hash.as_str())
                .collect::<Vec<_>>(),
            ["c3", "c2"]
        );
        assert!(page.has_more);
        assert_eq!(
            page.chips,
            vec![FilterChipDto {
                key: FilterKey::Author,
                label: "Autor: ana".into()
            }]
        );
        assert_eq!(
            page.rows[0].refs,
            vec![RefLabelDto {
                name: "main".into(),
                kind: RefKind::Local,
                location: Some(RefLocation::Both),
                is_current: true
            }]
        );
        assert_eq!(page.rows[0].short_hash, "c3");
        assert_eq!(
            page.rows[0].edges,
            vec![GraphEdgeDto {
                from: 0,
                to: 0,
                kind: EdgeKind::Straight
            }]
        );
    }

    #[test]
    fn f_16_6_el_head_de_cada_worktree_lleva_su_chip_de_color() {
        let mut h = FakeHistory::new();
        h.entries = vec![
            entry("c3", &["c2"], "HEAD -> main"),
            entry("c2", &["c1"], "HEAD -> feature/x"),
            entry("c1", &[], ""),
        ];
        let worktrees = Arc::new(FakeWorktrees::new(vec![
            wt("/repo", "c3", "main", true),
            wt("/repo-wt", "c2", "feature/x", false),
        ]));
        let colors = Arc::new(InMemoryDocumentStore::new(WorktreeColors::default()));
        let page = run(
            &history(h).with_worktrees(worktrees, colors.clone()),
            vc_history(HistoryFilterDto::default(), 0, 50),
        )
        .unwrap();
        let main = &page.rows[0].worktrees;
        assert_eq!(main.len(), 1);
        assert_eq!(main[0].color, 0);
        assert!(main[0].is_main);
        assert_eq!(main[0].branch.as_deref(), Some("main"));
        let feature = &page.rows[1].worktrees;
        assert_eq!(feature.len(), 1);
        assert_eq!(feature[0].color, 1);
        assert!(!feature[0].is_main);
        assert!(page.rows[2].worktrees.is_empty());
        // La query solo resuelve: no persiste los defaults.
        assert_eq!(block_on(colors.load()).unwrap(), WorktreeColors::default());
    }

    #[test]
    fn f_16_6_sin_worktrees_el_grafo_sigue_funcionando() {
        let mut h = FakeHistory::new();
        h.entries = vec![entry("c1", &[], "")];
        let page = run(&history(h), vc_history(HistoryFilterDto::default(), 0, 50)).unwrap();
        assert!(page.rows[0].worktrees.is_empty());
    }

    #[test]
    fn f_02_2_pasa_al_puerto_el_filtro_normalizado_y_pide_uno_mas() {
        let h = Arc::new(FakeHistory::new());
        let filter = HistoryFilterDto {
            author: Some("  ana ".into()),
            text: Some(" ".into()),
            ..Default::default()
        };
        run(
            &HistoryQueryHandler::new(h.clone()),
            vc_history(filter, 10, 5),
        )
        .unwrap();
        let seen = h.last_filter.lock().unwrap().clone().unwrap();
        assert_eq!(
            seen,
            HistoryFilterDto {
                author: Some("ana".into()),
                ..Default::default()
            }
        );
        assert_eq!(*h.last_limit.lock().unwrap(), Some(16));
    }

    #[test]
    fn f_02_4_marca_commits_sin_subir_y_solo_remotos() {
        let mut h = FakeHistory::new();
        h.entries = vec![
            entry("r1", &["c2"], "origin/main"),
            entry("l1", &["c2"], "HEAD -> main"),
            entry("c2", &[], ""),
        ];
        h.ranges
            .insert("@{upstream}..HEAD".into(), vec!["l1".into()]);
        h.ranges
            .insert("HEAD..@{upstream}".into(), vec!["r1".into()]);
        let page = run(&history(h), vc_history(HistoryFilterDto::default(), 0, 50)).unwrap();
        let by = |hash: &str| page.rows.iter().find(|r| r.hash == hash).unwrap().clone();
        assert!(by("l1").unpushed && !by("l1").remote_only);
        assert!(by("r1").remote_only && !by("r1").unpushed);
        assert!(!by("c2").unpushed && !by("c2").remote_only);
        assert!(!page.has_more);
    }

    #[test]
    fn f_02_2_propaga_errores_de_validacion_del_filtro() {
        let filter = HistoryFilterDto {
            since: Some("2026-02-02".into()),
            until: Some("2026-01-01".into()),
            ..Default::default()
        };
        let e = run(&history(FakeHistory::new()), vc_history(filter, 0, 10)).unwrap_err();
        assert_eq!(e.code, "filter.invalid-range");
    }

    #[test]
    fn f_02_1_paginacion_devuelve_la_pagina_pedida_con_has_more() {
        let mut h = FakeHistory::new();
        h.entries = (0..5)
            .map(|i| {
                let parent = format!("c{}", i + 1);
                let parents: Vec<&str> = if i < 4 { vec![parent.as_str()] } else { vec![] };
                entry(&format!("c{i}"), &parents, "")
            })
            .collect();
        let page = run(&history(h), vc_history(HistoryFilterDto::default(), 2, 2)).unwrap();
        assert_eq!(
            page.rows
                .iter()
                .map(|r| r.hash.as_str())
                .collect::<Vec<_>>(),
            ["c2", "c3"]
        );
        assert!(page.has_more);
    }

    #[test]
    fn f_02_1_saltar_mas_alla_del_final_devuelve_pagina_vacia() {
        let mut h = FakeHistory::new();
        h.entries = vec![entry("a", &[], "")];
        let page = run(&history(h), vc_history(HistoryFilterDto::default(), 5, 5)).unwrap();
        assert!(page.rows.is_empty() && !page.has_more);
    }

    fn linear_entries(n: usize) -> Vec<LogEntry> {
        (0..n)
            .map(|i| {
                let parents = if i + 1 < n {
                    vec![format!("c{}", i + 1)]
                } else {
                    vec![]
                };
                LogEntry {
                    hash: format!("c{i}"),
                    parents,
                    author_name: "Ana".into(),
                    author_email: "ana@x.com".into(),
                    date: "2026-11-01T10:00:00Z".into(),
                    decoration: String::new(),
                    summary: format!("commit {i}"),
                }
            })
            .collect()
    }

    fn input(e: &LogEntry) -> GraphCommitInput {
        GraphCommitInput {
            hash: e.hash.clone(),
            parents: e.parents.clone(),
        }
    }

    fn lanes_of(rows: &[GraphRowDto]) -> Vec<(u32, u32, Vec<GraphEdgeDto>, u32)> {
        rows.iter()
            .map(|r| (r.lane, r.color, r.edges.clone(), r.width))
            .collect()
    }

    #[test]
    fn f_02_1_la_segunda_pagina_solo_pide_el_tramo_nuevo_y_respeta_el_layout() {
        let h = Arc::new(FakeHistory {
            entries: linear_entries(1_000),
            ..FakeHistory::new()
        });
        let handler = HistoryQueryHandler::new(h.clone());
        let first = run(&handler, vc_history(HistoryFilterDto::default(), 0, 100)).unwrap();
        assert_eq!(first.rows.len(), 100);
        assert!(first.has_more);
        assert_eq!(*h.log_calls.lock().unwrap(), [(0, 101)]);

        let second = run(&handler, vc_history(HistoryFilterDto::default(), 100, 100)).unwrap();
        assert_eq!(
            *h.log_calls.lock().unwrap(),
            [(0, 101), (101, 100)],
            "la segunda página no debe releer el prefijo"
        );
        let all: Vec<GraphCommitInput> = h.entries.iter().map(input).collect();
        let full = layout_graph(&all);
        assert_eq!(
            lanes_of(&second.rows),
            lanes_of(&layout_rows(&full, 100, 200))
        );
        assert_eq!(
            second
                .rows
                .iter()
                .map(|r| r.hash.as_str())
                .collect::<Vec<_>>(),
            (100..200).map(|i| format!("c{i}")).collect::<Vec<_>>()
        );
        assert!(second.has_more);
    }

    fn layout_rows(rows: &[GraphRowLayout], from: usize, to: usize) -> Vec<GraphRowDto> {
        rows[from..to]
            .iter()
            .map(|l| GraphRowDto {
                hash: l.hash.clone(),
                short_hash: l.hash.clone(),
                parents: vec![],
                summary: String::new(),
                author_name: String::new(),
                author_email: String::new(),
                date: String::new(),
                refs: vec![],
                lane: l.lane,
                color: l.color,
                edges: l.edges.clone(),
                width: l.width,
                worktrees: vec![],
                unpushed: false,
                remote_only: false,
            })
            .collect()
    }

    #[test]
    fn f_02_1_una_pagina_ya_cargada_sale_de_la_cache_sin_git() {
        let h = Arc::new(FakeHistory {
            entries: linear_entries(1_000),
            ..FakeHistory::new()
        });
        let handler = HistoryQueryHandler::new(h.clone());
        for skip in [0, 100] {
            run(&handler, vc_history(HistoryFilterDto::default(), skip, 100)).unwrap();
        }
        let calls = h.log_calls.lock().unwrap().clone();
        let page = run(&handler, vc_history(HistoryFilterDto::default(), 50, 50)).unwrap();
        assert_eq!(h.log_calls.lock().unwrap().clone(), calls);
        assert_eq!(page.rows[0].hash, "c50");
        assert_eq!(page.rows.len(), 50);
    }

    /// #415 (auditoría, hallazgo 10): la caché del historial tolera un mutex envenenado.
    #[test]
    fn audit_415_el_historial_sobrevive_a_una_cache_envenenada() {
        let h = Arc::new(FakeHistory {
            entries: linear_entries(200),
            ..FakeHistory::new()
        });
        let handler = Arc::new(HistoryQueryHandler::new(h.clone()));
        let poisoner = handler.clone();
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.cache.lock().unwrap();
            panic!("pánico con la caché tomada");
        })
        .join();
        assert!(handler.cache.is_poisoned());
        let page = run(
            handler.as_ref(),
            vc_history(HistoryFilterDto::default(), 0, 50),
        )
        .unwrap();
        assert_eq!(page.rows.len(), 50);
        let page = run(
            handler.as_ref(),
            vc_history(HistoryFilterDto::default(), 50, 50),
        )
        .unwrap();
        assert_eq!(page.rows[0].hash, "c50");
    }

    #[test]
    fn f_02_1_un_salto_continua_desde_lo_ya_cargado() {
        let h = Arc::new(FakeHistory {
            entries: linear_entries(2_000),
            ..FakeHistory::new()
        });
        let handler = HistoryQueryHandler::new(h.clone());
        run(&handler, vc_history(HistoryFilterDto::default(), 0, 100)).unwrap();
        let page = run(&handler, vc_history(HistoryFilterDto::default(), 500, 100)).unwrap();
        assert_eq!(
            *h.log_calls.lock().unwrap(),
            [(0, 101), (101, 500)],
            "se rellena el hueco desde el final de la cache"
        );
        let all: Vec<GraphCommitInput> = h.entries.iter().map(input).collect();
        let full = layout_graph(&all);
        assert_eq!(
            lanes_of(&page.rows),
            lanes_of(&layout_rows(&full, 500, 600))
        );
        assert_eq!(page.rows[0].hash, "c500");
    }

    #[test]
    fn f_02_1_la_cache_es_por_filtro_y_no_se_mezcla() {
        let h = Arc::new(FakeHistory {
            entries: linear_entries(1_000),
            ..FakeHistory::new()
        });
        let handler = HistoryQueryHandler::new(h.clone());
        let ana = HistoryFilterDto {
            author: Some("ana".into()),
            ..Default::default()
        };
        let texto = HistoryFilterDto {
            text: Some("fix".into()),
            ..Default::default()
        };
        run(&handler, vc_history(ana.clone(), 0, 100)).unwrap();
        run(&handler, vc_history(texto.clone(), 0, 100)).unwrap();
        let before = h.log_calls.lock().unwrap().clone();
        run(&handler, vc_history(ana, 100, 100)).unwrap();
        let after = h.log_calls.lock().unwrap().clone();
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(after.last(), Some(&(101, 100)));
    }

    #[test]
    fn f_02_4_sin_remotos_no_ejecuta_rev_list() {
        let h = Arc::new(FakeHistory {
            entries: linear_entries(20),
            remotes: vec![],
            ..FakeHistory::new()
        });
        let page = run(
            &HistoryQueryHandler::new(h.clone()),
            vc_history(HistoryFilterDto::default(), 0, 10),
        )
        .unwrap();
        assert!(h.range_calls.lock().unwrap().is_empty());
        assert!(page.rows.iter().all(|r| !r.unpushed && !r.remote_only));
    }

    #[test]
    fn f_02_4_las_marcas_remotas_se_reutilizan_entre_paginas() {
        let mut h = FakeHistory {
            entries: linear_entries(50),
            ..FakeHistory::new()
        };
        h.ranges.insert(UNPUSHED_RANGE.into(), vec!["c0".into()]);
        h.ranges
            .insert(REMOTE_ONLY_RANGE.into(), vec!["c49".into()]);
        let h = Arc::new(h);
        let handler = HistoryQueryHandler::new(h.clone());
        run(&handler, vc_history(HistoryFilterDto::default(), 0, 10)).unwrap();
        assert_eq!(h.range_calls.lock().unwrap().len(), 2);
        let next = run(&handler, vc_history(HistoryFilterDto::default(), 10, 10)).unwrap();
        assert_eq!(
            h.range_calls.lock().unwrap().len(),
            2,
            "las marcas no dependen de la página"
        );
        assert!(next.rows.iter().all(|r| !r.unpushed && !r.remote_only));
    }

    #[test]
    fn f_02_1_la_fila_extra_de_has_more_no_adelanta_el_layout() {
        let h = FakeHistory {
            entries: vec![
                entry("x", &["a"], ""),
                entry("y", &["a"], ""),
                entry("a", &[], ""),
            ],
            remotes: vec![],
            ..FakeHistory::new()
        };
        let handler = HistoryQueryHandler::new(Arc::new(h));
        let first = run(&handler, vc_history(HistoryFilterDto::default(), 0, 2)).unwrap();
        assert_eq!(first.rows.len(), 2);
        assert!(first.has_more);
        // La entrada `a` solo es la sonda de `has_more`: no debe cambiar las aristas de `y`
        // (el handler anterior calculaba el layout solo del prefijo pedido). Desde #374, `y`
        // se une al carril de `x` en su propia fila porque los dos esperan a `a`: ese fork
        // sale de la página pedida, no de la sonda.
        assert_eq!(
            first.rows[1].edges,
            [
                GraphEdgeDto {
                    from: 0,
                    to: 0,
                    kind: EdgeKind::Straight
                },
                GraphEdgeDto {
                    from: 1,
                    to: 0,
                    kind: EdgeKind::Fork
                }
            ]
        );
        let alone = crate::version_control::domain::graph_layout::layout_graph(&[
            crate::version_control::domain::graph_layout::GraphCommitInput {
                hash: "x".into(),
                parents: vec!["a".into()],
            },
            crate::version_control::domain::graph_layout::GraphCommitInput {
                hash: "y".into(),
                parents: vec!["a".into()],
            },
        ]);
        assert_eq!(first.rows[1].edges, alone[1].edges);
        let last = run(&handler, vc_history(HistoryFilterDto::default(), 2, 2)).unwrap();
        assert_eq!(last.rows.len(), 1);
        assert_eq!(last.rows[0].hash, "a");
        assert!(!last.has_more);
    }

    #[test]
    fn f_02_1_50k_commits_se_paginan_con_una_lectura_por_pagina() {
        const N: usize = 50_000;
        const PAGE: u32 = 400;
        let h = Arc::new(FakeHistory {
            entries: linear_entries(N),
            ..FakeHistory::new()
        });
        let handler = HistoryQueryHandler::new(h.clone());
        let mut rows = 0;
        for skip in (0..N as u32).step_by(PAGE as usize) {
            let page = run(
                &handler,
                vc_history(HistoryFilterDto::default(), skip, PAGE),
            )
            .unwrap();
            rows += page.rows.len();
        }
        assert_eq!(rows, N);
        let calls = h.log_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), N.div_ceil(PAGE as usize));
        assert_eq!(calls[0], (0, PAGE + 1));
        for (i, (skip, limit)) in calls.iter().enumerate().skip(1) {
            // La fila extra de `has_more` ya está cacheada: solo se pide una página más.
            assert_eq!(*skip, i as u32 * PAGE + 1);
            assert_eq!(*limit, PAGE, "cada página pide solo su tramo");
        }
    }

    #[test]
    fn f_02_propaga_errores_del_log() {
        let mut h = FakeHistory::new();
        h.log_error = Some(DomainError::new("git.failed", "boom"));
        assert_eq!(
            run(&history(h), vc_history(HistoryFilterDto::default(), 0, 2))
                .unwrap_err()
                .code,
            "git.failed"
        );
    }

    #[test]
    fn f_02_3_queries_delegan_en_sus_puertos() {
        let h = Arc::new(FakeHistory::new());
        let detail = run(
            &CommitDetailQueryHandler::new(h.clone()),
            VcCommitDetail {
                repo: "/r".into(),
                hash: "abc".into(),
                parent: None,
            },
        );
        assert!(detail.is_err());
        let diff = VcCommitFileDiff {
            repo: "/r".into(),
            hash: "abc".into(),
            path: "a".into(),
            parent: None,
        };
        assert_eq!(
            run(&CommitFileDiffQueryHandler::new(h.clone()), diff),
            Ok(String::new())
        );
        assert_eq!(
            run(
                &AuthorsQueryHandler::new(h),
                VcAuthors { repo: "/r".into() }
            ),
            Ok(vec![])
        );
        let wt = Arc::new(FakeWorkingTree::new());
        assert_eq!(
            run(
                &DiffQueryHandler::new(wt),
                VcDiff {
                    repo: "/r".into(),
                    path: "a".into(),
                    staged: true
                }
            ),
            Ok(String::new())
        );
        let b = Arc::new(FakeBranches::default());
        assert_eq!(
            run(
                &BranchesQueryHandler::new(b),
                VcBranches { repo: "/r".into() }
            ),
            Ok(BranchesDto::default())
        );
    }

    // ── F-11 Historial de archivo y blame ──

    fn file_entry(hash: &str, status: &str) -> FileHistoryEntry {
        FileHistoryEntry {
            hash: hash.into(),
            author_name: "Ana".into(),
            author_email: "ana@x.com".into(),
            date: "2026-12-01T10:00:00Z".into(),
            summary: format!("msg {hash}"),
            status: status.into(),
            path: format!("{hash}.txt"),
            previous_path: None,
        }
    }

    #[test]
    fn f_11_pagina_el_historial_y_pide_una_entrada_de_mas() {
        let fake = Arc::new(FakeFileHistory {
            entries: (0..5).map(|i| file_entry(&format!("c{i}"), "M")).collect(),
            ..Default::default()
        });
        let page = run(
            &FileHistoryQueryHandler::new(fake.clone()),
            VcFileHistory {
                repo: "/r".into(),
                path: "dir/a b.txt".into(),
                skip: 1,
                limit: 2,
            },
        )
        .unwrap();
        assert_eq!(
            page.rows
                .iter()
                .map(|r| r.hash.as_str())
                .collect::<Vec<_>>(),
            ["c1", "c2"]
        );
        assert!(page.has_more);
        assert_eq!(page.rows[0].short_hash, "c1");
        assert_eq!(page.rows[0].path, "c1.txt");
        assert_eq!(fake.calls(), ["history:dir/a b.txt:4"]);
    }

    /// Auditoría #414: la ruta se valida con `RepoRelativePath` igual en todos los SO.
    #[test]
    fn audit_6_las_rutas_de_diff_usan_las_reglas_comunes() {
        for bad in [
            "a\\..\\..\\b",
            "C:\\x",
            "\\\\srv\\x",
            "a\0b",
            "-p",
            "/etc/x",
            "a\nb",
        ] {
            assert_eq!(
                safe_diff_path(bad).unwrap_err().code,
                "vc.path-outside-repo",
                "{bad:?}"
            );
        }
        assert!(safe_diff_path("dir/a b.txt").is_ok());
    }

    #[test]
    fn f_11_historial_valida_la_ruta_y_limita_la_pagina() {
        let fake = Arc::new(FakeFileHistory {
            entries: vec![file_entry("c1", "M")],
            ..Default::default()
        });
        let e = run(
            &FileHistoryQueryHandler::new(fake.clone()),
            VcFileHistory {
                repo: "/r".into(),
                path: "../fuera".into(),
                skip: 0,
                limit: 10,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "vc.path-outside-repo");
        let page = run(
            &FileHistoryQueryHandler::new(fake.clone()),
            VcFileHistory {
                repo: "/r".into(),
                path: "a.txt".into(),
                skip: 0,
                limit: 0,
            },
        )
        .unwrap();
        assert_eq!(page.rows.len(), 1);
        assert_eq!(fake.calls(), ["history:a.txt:2"]);
    }

    #[test]
    fn f_11_blame_proyecta_grupos_y_lineas() {
        let fake = Arc::new(FakeFileHistory {
            report: BlameReport {
                binary: false,
                total_lines: 2,
                groups: vec![crate::version_control::domain::BlameGroup {
                    commit: crate::version_control::domain::BlameCommit {
                        hash: "abcdef1234567890".into(),
                        author_name: "Ana".into(),
                        author_email: "ana@x.com".into(),
                        date: "2026-12-01T10:00:00Z".into(),
                        summary: "feat: hola".into(),
                        uncommitted: false,
                    },
                    lines: vec![
                        crate::version_control::domain::BlameLine {
                            line_no: 1,
                            text: "uno".into(),
                        },
                        crate::version_control::domain::BlameLine {
                            line_no: 2,
                            text: "dos".into(),
                        },
                    ],
                }],
            },
            ..Default::default()
        });
        let dto = run(
            &BlameQueryHandler::new(fake.clone()),
            VcBlame {
                repo: "/r".into(),
                path: "a b.txt".into(),
            },
        )
        .unwrap();
        assert_eq!(dto.path, "a b.txt");
        assert!(!dto.binary);
        assert_eq!(dto.total_lines, 2);
        assert_eq!(dto.groups.len(), 1);
        assert_eq!(dto.groups[0].short_hash, "abcdef1");
        assert_eq!(dto.groups[0].lines[1].line_no, 2);
        assert_eq!(dto.groups[0].lines[1].text, "dos");
        assert_eq!(fake.calls(), ["blame:a b.txt"]);
    }

    #[test]
    fn f_11_blame_binario_y_errores_del_puerto() {
        let fake = Arc::new(FakeFileHistory {
            report: BlameReport {
                binary: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let dto = run(
            &BlameQueryHandler::new(fake.clone()),
            VcBlame {
                repo: "/r".into(),
                path: "b.bin".into(),
            },
        )
        .unwrap();
        assert!(dto.binary);
        assert!(dto.groups.is_empty());

        let failing = Arc::new(FakeFileHistory {
            error: Some(DomainError::new("blame.untracked", "sin seguimiento")),
            ..Default::default()
        });
        assert_eq!(
            run(
                &BlameQueryHandler::new(failing),
                VcBlame {
                    repo: "/r".into(),
                    path: "nuevo.txt".into(),
                }
            )
            .unwrap_err()
            .code,
            "blame.untracked"
        );
    }

    // ── F-04 Commit y staging ──

    #[test]
    fn f_04_4_commit_valido_compone_el_mensaje() {
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files =
            vec![file("a", FileState::Modified, FileState::Unmodified)];
        let out = run(
            &CommitHandler::new(wt.clone()),
            commit("feat: x", "detalle", false),
        )
        .unwrap();
        assert_eq!(out.hash, "f".repeat(40));
        assert_eq!(
            *wt.commits.lock().unwrap(),
            vec![("feat: x\n\ndetalle".to_string(), false)]
        );
    }

    #[test]
    fn i362_saltar_hooks_llega_al_puerto() {
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files =
            vec![file("a", FileState::Modified, FileState::Unmodified)];
        let mut msg = commit("feat: x", "", false);
        msg.no_verify = true;
        run(&CommitHandler::new(wt.clone()), msg).unwrap();
        assert!(
            wt.calls
                .lock()
                .unwrap()
                .contains(&"commit-no-verify:".to_string())
        );
        run(
            &CommitHandler::new(wt.clone()),
            commit("feat: y", "", false),
        )
        .unwrap();
        let skips = wt
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.starts_with("commit-no-verify"))
            .count();
        assert_eq!(skips, 1, "sin la casilla no se salta ningún hook");
    }

    #[test]
    fn f_04_5_no_permite_commit_sin_staged() {
        let e = run(
            &CommitHandler::new(Arc::new(FakeWorkingTree::new())),
            commit("x", "", false),
        )
        .unwrap_err();
        assert_eq!(e.code, "commit.nothing-staged");
        assert_eq!(e.message, "No hay cambios en staged para hacer commit");
    }

    #[test]
    fn f_04_5_no_permite_resumen_vacio() {
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files =
            vec![file("a", FileState::Modified, FileState::Unmodified)];
        assert_eq!(
            run(&CommitHandler::new(wt), commit(" ", "", false))
                .unwrap_err()
                .code,
            "commit.empty-summary"
        );
    }

    #[test]
    fn f_04_5_amend_permitido_sin_staged_y_bloqueado_con_conflictos() {
        let wt = Arc::new(FakeWorkingTree::new());
        let h = CommitHandler::new(wt.clone());
        assert!(run(&h, commit("x", "", true)).is_ok());
        wt.current.lock().unwrap().files =
            vec![file("c", FileState::Conflicted, FileState::Conflicted)];
        assert_eq!(
            run(&h, commit("x", "", false)).unwrap_err().code,
            "commit.conflicts"
        );
    }

    #[test]
    fn f_04_2_stage_rechaza_listas_vacias_y_pasa_rutas_raras_al_adaptador() {
        let wt = Arc::new(FakeWorkingTree::new());
        let h = StageHandler::new(wt.clone());
        let e = run(
            &h,
            Stage {
                repo: "/r".into(),
                paths: vec![],
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "vc.no-paths");
        // Las rutas van tras "--" en el adaptador.
        assert!(
            run(
                &h,
                Stage {
                    repo: "/r".into(),
                    paths: paths(&["-rf"])
                }
            )
            .is_ok()
        );
        assert_eq!(wt.calls(), ["stage:-rf"]);
    }

    #[test]
    fn f_04_2_f_04_3_unstage_y_discard() {
        let wt = Arc::new(FakeWorkingTree::new());
        run(
            &UnstageHandler::new(wt.clone()),
            Unstage {
                repo: "/r".into(),
                paths: paths(&["a"]),
            },
        )
        .unwrap();
        run(
            &DiscardHandler::new(wt.clone()),
            Discard {
                repo: "/r".into(),
                paths: paths(&["b"]),
            },
        )
        .unwrap();
        assert_eq!(wt.calls(), ["unstage:a", "discard:b"]);
        assert_eq!(
            run(
                &UnstageHandler::new(wt.clone()),
                Unstage {
                    repo: "/r".into(),
                    paths: vec![]
                }
            )
            .unwrap_err()
            .code,
            "vc.no-paths"
        );
        assert_eq!(
            run(
                &DiscardHandler::new(wt),
                Discard {
                    repo: "/r".into(),
                    paths: vec![]
                }
            )
            .unwrap_err()
            .code,
            "vc.no-paths"
        );
    }

    const DIFF: &str = "diff --git a/f b/f\nindex 1111111..2222222 100644\n--- a/f\n+++ b/f\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";

    fn diff_worktree() -> Arc<FakeWorkingTree> {
        let wt = Arc::new(FakeWorkingTree::new());
        wt.diffs
            .lock()
            .unwrap()
            .insert(("f".into(), false), DIFF.into());
        wt.diffs
            .lock()
            .unwrap()
            .insert(("f".into(), true), DIFF.into());
        wt
    }

    #[test]
    fn f_04_2_query_de_diff_estructurado_numera_lineas_y_calcula_huella() {
        let dto = run(
            &FileDiffQueryHandler::new(diff_worktree()),
            VcFileDiff {
                repo: "/r".into(),
                path: "f".into(),
                staged: false,
            },
        )
        .unwrap();
        assert_eq!(dto.fingerprint, diff_fingerprint(DIFF));
        assert_eq!((dto.added, dto.removed), (1, 1));
        let h = &dto.hunks[0];
        assert_eq!((h.old_start, h.new_start), (1, 1));
        assert_eq!(h.lines[1].old_no, Some(2));
        assert_eq!(h.lines[2].new_no, Some(2));
        assert_eq!(h.lines[2].kind, DiffLineKindDto::Add);
    }

    #[test]
    fn f_04_2_stage_por_linea_recalcula_el_diff_y_aplica_el_patch() {
        let patches = Arc::new(FakePatch::default());
        let h = ApplyDiffSelectionHandler::new(diff_worktree(), patches.clone());
        run(
            &h,
            ApplyDiffSelection {
                repo: "/r".into(),
                path: "f".into(),
                fingerprint: diff_fingerprint(DIFF),
                mode: DiffApplyModeDto::Stage,
                hunks: vec![HunkSelectionDto {
                    hunk: 0,
                    lines: vec![2],
                }],
            },
        )
        .unwrap();
        let calls = patches.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, PatchApplication::Stage);
        assert!(calls[0].2.contains(" b\n+B\n c"), "{}", calls[0].2);
        assert!(!calls[0].2.contains("-b"), "{}", calls[0].2);
    }

    #[test]
    fn f_04_2_unstage_usa_el_diff_staged_y_revierte_solo_lo_marcado() {
        let patches = Arc::new(FakePatch::default());
        let h = ApplyDiffSelectionHandler::new(diff_worktree(), patches.clone());
        run(
            &h,
            ApplyDiffSelection {
                repo: "/r".into(),
                path: "f".into(),
                fingerprint: diff_fingerprint(DIFF),
                mode: DiffApplyModeDto::Unstage,
                hunks: vec![HunkSelectionDto {
                    hunk: 0,
                    lines: vec![1],
                }],
            },
        )
        .unwrap();
        let calls = patches.calls();
        assert_eq!(calls[0].1, PatchApplication::Unstage);
        assert!(calls[0].2.contains("+b"), "{}", calls[0].2);
        assert!(calls[0].2.contains("--- b/f\n+++ a/f"), "{}", calls[0].2);
    }

    #[test]
    fn f_04_3_discard_por_linea_no_toca_el_indice() {
        let patches = Arc::new(FakePatch::default());
        let h = ApplyDiffSelectionHandler::new(diff_worktree(), patches.clone());
        run(
            &h,
            ApplyDiffSelection {
                repo: "/r".into(),
                path: "f".into(),
                fingerprint: diff_fingerprint(DIFF),
                mode: DiffApplyModeDto::Discard,
                hunks: vec![HunkSelectionDto {
                    hunk: 0,
                    lines: vec![2],
                }],
            },
        )
        .unwrap();
        let calls = patches.calls();
        assert_eq!(calls[0].1, PatchApplication::Discard);
        assert!(calls[0].2.contains("-B"), "{}", calls[0].2);
    }

    #[test]
    fn f_04_2_rechaza_selecciones_obsoletas_o_peligrosas() {
        let patches = Arc::new(FakePatch::default());
        let h = ApplyDiffSelectionHandler::new(diff_worktree(), patches.clone());
        let stale = ApplyDiffSelection {
            repo: "/r".into(),
            path: "f".into(),
            fingerprint: "0000000000000000".into(),
            mode: DiffApplyModeDto::Stage,
            hunks: vec![HunkSelectionDto {
                hunk: 0,
                lines: vec![2],
            }],
        };
        assert_eq!(run(&h, stale).unwrap_err().code, "vc.diff-changed");
        let outside = ApplyDiffSelection {
            repo: "/r".into(),
            path: "../fuera".into(),
            fingerprint: diff_fingerprint(DIFF),
            mode: DiffApplyModeDto::Stage,
            hunks: vec![HunkSelectionDto {
                hunk: 0,
                lines: vec![2],
            }],
        };
        assert_eq!(run(&h, outside).unwrap_err().code, "vc.path-outside-repo");
        let empty = ApplyDiffSelection {
            repo: "/r".into(),
            path: "f".into(),
            fingerprint: diff_fingerprint(DIFF),
            mode: DiffApplyModeDto::Stage,
            hunks: vec![],
        };
        assert_eq!(run(&h, empty).unwrap_err().code, "vc.no-selection");
        assert!(patches.calls().is_empty());
    }

    #[test]
    fn f_04_1_status_expone_can_commit_y_separa_listas() {
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files =
            vec![file("a", FileState::Modified, FileState::Modified)];
        let s = run(&StatusQueryHandler::new(wt), VcStatus { repo: "/r".into() }).unwrap();
        assert_eq!(
            (s.staged.len(), s.unstaged.len(), s.conflicted.len()),
            (1, 1, 0)
        );
        assert!(s.can_commit);
        assert!(!s.detached);
        assert_eq!(s.branch.as_deref(), Some("main"));
    }

    #[test]
    fn f_04_1_status_sin_rama_esta_desacoplado() {
        let wt = Arc::new(FakeWorkingTree::new());
        *wt.current.lock().unwrap() = RepoStatus {
            operation: Some(RepoOperation::Rebase),
            ..Default::default()
        };
        let s = run(&StatusQueryHandler::new(wt), VcStatus { repo: "/r".into() }).unwrap();
        assert!(s.detached && !s.can_commit);
        assert_eq!(s.operation, Some(RepoOperation::Rebase));
    }

    #[test]
    fn f_04_4_valida_mensajes_de_commit_con_avisos() {
        let v = run(
            &ValidateCommitMessageHandler,
            ValidateCommitMessage {
                summary: "x".repeat(80),
                body: String::new(),
            },
        )
        .unwrap();
        assert_eq!(
            v,
            ValidationDto {
                valid: true,
                error: None,
                warnings: vec!["summary-too-long".into()]
            }
        );
        let bad = run(
            &ValidateCommitMessageHandler,
            ValidateCommitMessage {
                summary: " ".into(),
                body: String::new(),
            },
        )
        .unwrap();
        assert_eq!(
            bad,
            ValidationDto {
                valid: false,
                error: Some("Escribe un resumen para el commit".into()),
                warnings: vec![]
            }
        );
    }

    // ── F-05 Ramas ──

    #[test]
    fn f_05_crea_rama_con_nombre_valido() {
        let b = Arc::new(FakeBranches::default());
        let msg = CreateBranch {
            repo: "/r".into(),
            name: "feature/x".into(),
            from: "main".into(),
            checkout: true,
        };
        assert!(run(&CreateBranchHandler::new(b.clone()), msg).is_ok());
        assert_eq!(b.calls(), ["create:feature/x:main:true"]);
    }

    #[test]
    fn f_05_rechaza_nombre_o_origen_invalido_sin_llamar_a_git() {
        let b = Arc::new(FakeBranches::default());
        let h = CreateBranchHandler::new(b.clone());
        let bad_name = CreateBranch {
            repo: "/r".into(),
            name: "mal nombre".into(),
            from: "main".into(),
            checkout: false,
        };
        assert_eq!(run(&h, bad_name).unwrap_err().code, "branch.invalid-name");
        let bad_from = CreateBranch {
            repo: "/r".into(),
            name: "ok".into(),
            from: "--force".into(),
            checkout: false,
        };
        assert_eq!(run(&h, bad_from).unwrap_err().code, "vc.invalid-ref");
        assert!(b.calls().is_empty());
    }

    #[test]
    fn f_05_no_permite_borrar_la_rama_actual() {
        let mut fake = FakeBranches::default();
        fake.data.local = vec![BranchDto {
            name: "refs/heads/main".into(),
            short_name: "main".into(),
            kind: BranchKind::Local,
            remote: None,
            head: "a".into(),
            is_current: true,
            upstream: None,
            ahead: 0,
            behind: 0,
            counterpart: false,
        }];
        let b = Arc::new(fake);
        let h = DeleteBranchHandler::new(b.clone());
        let e = run(
            &h,
            DeleteBranch {
                repo: "/r".into(),
                name: "main".into(),
                force: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "branch.delete-current");
        assert!(
            run(
                &h,
                DeleteBranch {
                    repo: "/r".into(),
                    name: "dev".into(),
                    force: true
                }
            )
            .is_ok()
        );
        assert_eq!(b.calls(), ["delete:dev:true"]);
        assert!(
            run(
                &h,
                DeleteBranch {
                    repo: "/r".into(),
                    name: "a..b".into(),
                    force: false
                }
            )
            .is_err()
        );
    }

    #[test]
    fn f_05_valida_nombres_para_la_ui() {
        let ok = run(
            &ValidateBranchNameHandler,
            ValidateBranchName {
                name: "ok/name".into(),
            },
        )
        .unwrap();
        assert_eq!(
            ok,
            ValidationDto {
                valid: true,
                error: None,
                warnings: vec![]
            }
        );
        let bad = run(
            &ValidateBranchNameHandler,
            ValidateBranchName {
                name: "a..b".into(),
            },
        )
        .unwrap();
        assert!(!bad.valid && bad.error.is_some());
    }

    #[test]
    fn f_05_checkout_rechaza_refs_vacias_o_que_parecen_opciones() {
        let b = Arc::new(FakeBranches::default());
        let h = CheckoutHandler::new(b.clone());
        let co = |r: &str| Checkout {
            repo: "/r".into(),
            reference: r.into(),
        };
        for option in ["--force", " -f", "\t--force", "\n--hard"] {
            assert_eq!(run(&h, co(option)).unwrap_err().code, "vc.invalid-ref");
            let branch = CreateBranch {
                repo: "/r".into(),
                name: "ok".into(),
                from: option.into(),
                checkout: false,
            };
            assert_eq!(
                run(&CreateBranchHandler::new(b.clone()), branch)
                    .unwrap_err()
                    .code,
                "vc.invalid-ref"
            );
            let tag = CreateTag {
                repo: "/r".into(),
                name: "v1".into(),
                target: option.into(),
                message: None,
            };
            assert_eq!(
                run(&CreateTagHandler::new(Arc::new(FakeTags::default())), tag)
                    .unwrap_err()
                    .code,
                "vc.invalid-ref"
            );
        }
        assert!(run(&h, co(" ")).is_err());
        assert!(run(&h, co(" main ")).is_ok());
        assert_eq!(b.calls(), ["checkout:main"]);
    }

    // ── F-08 Remotos ──

    #[test]
    fn f_08_push_pull_fetch_delegan_en_el_puerto_con_progreso() {
        let r = Arc::new(FakeRemotes::default());
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &FetchHandler::new(r.clone()),
            Fetch {
                repo: "/r".into(),
                unattended: false,
            },
            &ctx,
        )
        .unwrap();
        run_with(
            &PullHandler::new(r.clone()),
            Pull {
                repo: "/r".into(),
                rebase: true,
                ff_only: false,
            },
            &ctx,
        )
        .unwrap();
        run_with(
            &PushHandler::new(r.clone()),
            Push {
                repo: "/r".into(),
                set_upstream: true,
            },
            &Ctx::default(),
        )
        .unwrap();
        assert_eq!(
            *r.calls.lock().unwrap(),
            ["fetch", "pull:true:false", "push:true"]
        );
        assert_eq!(
            *chunks.lock().unwrap(),
            ["progreso fetch", "progreso pull:true:false"]
        );
    }

    #[test]
    fn f_08_1_el_fetch_automatico_llega_al_puerto_como_desatendido() {
        let r = Arc::new(FakeRemotes::default());
        run_with(
            &FetchHandler::new(r.clone()),
            Fetch {
                repo: "/r".into(),
                unattended: true,
            },
            &Ctx::default(),
        )
        .unwrap();
        assert_eq!(r.calls(), ["fetch:unattended"]);
    }

    #[test]
    fn f_08_lista_y_valida_remotos() {
        let r = Arc::new(FakeRemotes::default());
        *r.list.lock().unwrap() = vec![RemoteDto {
            name: "origin".into(),
            fetch_url: "https://x/a.git".into(),
            push_url: "git@x:a.git".into(),
        }];
        let list = run(
            &RemotesQueryHandler::new(r.clone()),
            VcRemotes { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(list[0].name, "origin");
        assert_eq!(list[0].fetch_url, "https://x/a.git");
        assert_eq!(list[0].push_url, "git@x:a.git");

        let ok = run(
            &ValidateRemoteHandler,
            ValidateRemote {
                name: "upstream".into(),
                url: "git@github.com:a/b.git".into(),
            },
        )
        .unwrap();
        assert!(ok.valid);
        let bad = run(
            &ValidateRemoteHandler,
            ValidateRemote {
                name: "a b".into(),
                url: "nope".into(),
            },
        )
        .unwrap();
        assert!(!bad.valid);
        assert!(bad.name_error.is_some());
        assert!(bad.url_error.is_some());
        assert_eq!(r.calls(), ["list"]);
    }

    #[test]
    fn f_08_gestion_de_remotos_delega_y_valida_antes_de_git() {
        let r = Arc::new(FakeRemotes::default());
        run(
            &AddRemoteHandler::new(r.clone()),
            AddRemote {
                repo: "/r".into(),
                name: "upstream".into(),
                url: "git@github.com:a/b.git".into(),
                push_url: None,
            },
        )
        .unwrap();
        run(
            &RenameRemoteHandler::new(r.clone()),
            RenameRemote {
                repo: "/r".into(),
                from: "upstream".into(),
                to: "origin".into(),
            },
        )
        .unwrap();
        run(
            &SetRemoteUrlHandler::new(r.clone()),
            SetRemoteUrl {
                repo: "/r".into(),
                name: "origin".into(),
                fetch_url: "https://x/a.git".into(),
                push_url: Some("git@x:a.git".into()),
            },
        )
        .unwrap();
        run(
            &RemoveRemoteHandler::new(r.clone()),
            RemoveRemote {
                repo: "/r".into(),
                name: "origin".into(),
            },
        )
        .unwrap();
        assert_eq!(
            r.calls(),
            [
                "add:upstream:git@github.com:a/b.git:",
                "rename:upstream:origin",
                "setUrl:origin:https://x/a.git:git@x:a.git",
                "remove:origin",
            ]
        );

        let bad = run(
            &AddRemoteHandler::new(r.clone()),
            AddRemote {
                repo: "/r".into(),
                name: "-upstream".into(),
                url: "https://x/a.git".into(),
                push_url: None,
            },
        )
        .unwrap_err();
        assert_eq!(bad.code, "remote.invalid-name");
        let bad = run(
            &SetRemoteUrlHandler::new(r.clone()),
            SetRemoteUrl {
                repo: "/r".into(),
                name: "origin".into(),
                fetch_url: "esto no es una url".into(),
                push_url: None,
            },
        )
        .unwrap_err();
        assert_eq!(bad.code, "remote.invalid-url");
        assert_eq!(r.calls().len(), 4, "las entradas inválidas no llegan a git");
    }

    #[test]
    fn f_08_force_push_previsualiza_y_delega_solo_con_lease() {
        let r = Arc::new(FakeRemotes::default());
        *r.preview.lock().unwrap() = ForcePushPreview {
            remote: "origin".into(),
            branch: "main".into(),
            remote_ref: "refs/heads/main".into(),
            local_hash: "a".repeat(40),
            remote_hash: Some("b".repeat(40)),
            fast_forward: false,
            lost_commits: vec![LostCommit {
                hash: "b".repeat(40),
                short_hash: "bbbbbbb".into(),
                summary: "feat: del remoto".into(),
                author_name: "Ana".into(),
                date: "2026-11-01T10:00:00Z".into(),
            }],
        };
        let preview = run(
            &ForcePushPreviewHandler::new(r.clone()),
            VcForcePushPreview {
                repo: "/r".into(),
                remote: Some("origin".into()),
                branch: None,
            },
        )
        .unwrap();
        assert_eq!(preview.remote, "origin");
        assert!(!preview.fast_forward);
        assert_eq!(preview.lost_commits[0].summary, "feat: del remoto");

        let (ctx, chunks) = capturing_ctx();
        run_with(
            &ForcePushHandler::new(r.clone()),
            ForcePush {
                repo: "/r".into(),
                remote: "origin".into(),
                branch: "main".into(),
                expected_remote: Some("b".repeat(40)),
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(
            r.calls(),
            vec![
                "preview:origin:".to_string(),
                format!("forcePush:origin:main:{}", "b".repeat(40)),
            ]
        );
        assert_eq!(
            *chunks.lock().unwrap(),
            [format!("progreso forcePush:origin:main:{}", "b".repeat(40))]
        );

        let bad = run(
            &ForcePushHandler::new(r.clone()),
            ForcePush {
                repo: "/r".into(),
                remote: "origin".into(),
                branch: "main".into(),
                expected_remote: Some("--force".into()),
            },
        )
        .unwrap_err();
        assert_eq!(bad.code, "commit.invalid-hash");
    }

    // ── F-17.1 Optimizar repositorio ──

    #[test]
    fn f_17_1_size_proyecta_el_dto_y_calcula_el_ahorro() {
        let fake = Arc::new(FakeMaintenance {
            size: RepositorySize {
                loose_objects: 2,
                loose_size_kib: 2,
                in_pack: 10,
                packs: 1,
                pack_size_kib: 100,
                prune_packable: 1,
                garbage: 3,
                garbage_size_kib: 4,
            },
            ..Default::default()
        });
        let dto = run(
            &RepoSizeQueryHandler::new(fake.clone()),
            VcRepoSize {
                repo: "/r".into(),
                baseline_bytes: Some(200 * 1024),
            },
        )
        .unwrap();
        assert_eq!(dto.loose_objects, 2);
        assert_eq!(dto.packed_objects, 10);
        assert_eq!(dto.packs, 1);
        assert_eq!(dto.loose_size_bytes, 2 * 1024);
        assert_eq!(dto.pack_size_bytes, 100 * 1024);
        assert_eq!(dto.total_bytes, 102 * 1024);
        assert_eq!(dto.garbage_objects, 3);
        assert_eq!(dto.garbage_size_bytes, 4 * 1024);
        assert_eq!(dto.saved_bytes, Some(98 * 1024));
        assert_eq!(dto.saved_percent, Some(49));

        let sin_base = run(
            &RepoSizeQueryHandler::new(fake),
            VcRepoSize {
                repo: "/r".into(),
                baseline_bytes: None,
            },
        )
        .unwrap();
        assert_eq!((sin_base.saved_bytes, sin_base.saved_percent), (None, None));
    }

    #[test]
    fn f_17_1_optimize_delega_agresivo_progreso_y_cancelacion() {
        let fake = Arc::new(FakeMaintenance::default());
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &OptimizeRepositoryHandler::new(fake.clone()),
            OptimizeRepository {
                repo: "/r".into(),
                aggressive: true,
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(fake.calls(), ["optimize:/r:true"]);
        assert_eq!(*fake.cancelled.lock().unwrap(), Some(true));
        let chunks = chunks.lock().unwrap();
        assert!(
            chunks
                .iter()
                .any(|l| l.contains("git gc --prune=now --aggressive"))
        );
        assert!(chunks.iter().any(|l| l == "progreso optimize:true"));
    }

    #[test]
    fn f_17_1_optimize_propaga_el_error_del_puerto() {
        let fake = Arc::new(FakeMaintenance {
            error: Some(DomainError::new("git.failed", "boom")),
            ..Default::default()
        });
        let e = run(
            &OptimizeRepositoryHandler::new(fake),
            OptimizeRepository {
                repo: "/r".into(),
                aggressive: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "git.failed");
    }

    #[test]
    fn f_06_stash_y_stash_pop_delegan_en_el_puerto() {
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files =
            vec![file("a.txt", FileState::Unmodified, FileState::Modified)];
        run(
            &StashHandler::new(tree.clone()),
            Stash {
                repo: "/r".into(),
                message: Some("wip".into()),
                include_untracked: true,
            },
        )
        .unwrap();
        assert_eq!(tree.calls(), ["stash:wip:true"]);

        let stashes = Arc::new(FakeStashes::default());
        stashes.entries.lock().unwrap().push(StashEntry {
            index: 0,
            commit: "abc".into(),
            message: "wip".into(),
            branch: Some("main".into()),
            date: "2026-12-01T10:00:00+01:00".into(),
            base: None,
        });
        run(
            &StashPopHandler::new(stashes.clone()),
            StashPop {
                repo: "/r".into(),
                index: None,
            },
        )
        .unwrap();
        assert_eq!(stashes.calls(), ["list", "pop:0"]);
    }

    #[test]
    fn f_06_stash_en_arbol_limpio_no_delega_ni_presenta_exito() {
        let tree = Arc::new(FakeWorkingTree::new());
        let e = run(
            &StashHandler::new(tree.clone()),
            Stash {
                repo: "/r".into(),
                message: None,
                include_untracked: true,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "git.nothing-to-stash");
        assert!(tree.calls().is_empty(), "{:?}", tree.calls());
    }

    #[test]
    fn f_06_solo_untracked_cuenta_con_include_untracked() {
        let tree = Arc::new(FakeWorkingTree::new());
        tree.current.lock().unwrap().files = vec![file(
            "nuevo.txt",
            FileState::Untracked,
            FileState::Untracked,
        )];
        let e = run(
            &StashHandler::new(tree.clone()),
            Stash {
                repo: "/r".into(),
                message: None,
                include_untracked: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "git.nothing-to-stash");
        assert!(tree.calls().is_empty(), "{:?}", tree.calls());

        run(
            &StashHandler::new(tree.clone()),
            Stash {
                repo: "/r".into(),
                message: None,
                include_untracked: true,
            },
        )
        .unwrap();
        assert_eq!(tree.calls(), ["stash::true"]);
    }

    // ── F-09 Stash ──

    #[test]
    fn f_09_lista_stashes_con_indice_mensaje_rama_y_fecha() {
        let fake = Arc::new(FakeStashes::default());
        fake.entries.lock().unwrap().push(StashEntry {
            index: 2,
            commit: "abc".into(),
            message: "wip".into(),
            branch: Some("main".into()),
            date: "2026-12-01T10:00:00+01:00".into(),
            base: Some("base1".into()),
        });
        let out = run(
            &StashesQueryHandler::new(fake),
            VcStashes { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].index, 2);
        assert_eq!(out[0].message, "wip");
        assert_eq!(out[0].branch.as_deref(), Some("main"));
        assert_eq!(
            out[0].base.as_deref(),
            Some("base1"),
            "#364: base para el grafo"
        );
    }

    #[test]
    fn f_09_diff_aplica_pop_y_drop_delegan_en_el_puerto() {
        let fake = Arc::new(FakeStashes {
            diff: "diff --git a/x b/x".into(),
            ..Default::default()
        });
        for index in [1, 2, 3] {
            fake.entries.lock().unwrap().push(StashEntry {
                index,
                commit: format!("c{index}"),
                message: format!("wip {index}"),
                branch: Some("main".into()),
                date: "2026-12-01T10:00:00+01:00".into(),
                base: None,
            });
        }
        assert_eq!(
            run(
                &StashDiffQueryHandler::new(fake.clone()),
                VcStashDiff {
                    repo: "/r".into(),
                    index: 1
                }
            )
            .unwrap(),
            "diff --git a/x b/x"
        );
        run(
            &StashApplyHandler::new(fake.clone()),
            StashApply {
                repo: "/r".into(),
                index: 1,
            },
        )
        .unwrap();
        run(
            &StashPopHandler::new(fake.clone()),
            StashPop {
                repo: "/r".into(),
                index: Some(3),
            },
        )
        .unwrap();
        run(
            &StashDropHandler::new(fake.clone()),
            StashDrop {
                repo: "/r".into(),
                index: 2,
            },
        )
        .unwrap();
        assert_eq!(
            fake.calls(),
            [
                "diff:1", "list", "apply:1", "list", "pop:3", "list", "drop:2"
            ]
        );
    }

    #[test]
    fn f_09_operar_sin_stashes_devuelve_un_error_claro() {
        let fake = Arc::new(FakeStashes::default());
        let apply = run(
            &StashApplyHandler::new(fake.clone()),
            StashApply {
                repo: "/r".into(),
                index: 0,
            },
        )
        .unwrap_err();
        assert_eq!(apply.code, "stash.none");
        let pop = run(
            &StashPopHandler::new(fake.clone()),
            StashPop {
                repo: "/r".into(),
                index: None,
            },
        )
        .unwrap_err();
        assert_eq!(pop.code, "stash.none");
        let drop = run(
            &StashDropHandler::new(fake.clone()),
            StashDrop {
                repo: "/r".into(),
                index: 0,
            },
        )
        .unwrap_err();
        assert_eq!(drop.code, "stash.none");
        assert_eq!(fake.calls(), ["list", "list", "list"]);
    }

    #[test]
    fn f_09_indice_de_stash_inexistente_devuelve_un_error_claro() {
        let fake = Arc::new(FakeStashes::default());
        fake.entries.lock().unwrap().push(StashEntry {
            index: 0,
            commit: "abc".into(),
            message: "wip".into(),
            branch: Some("main".into()),
            date: "2026-12-01T10:00:00+01:00".into(),
            base: None,
        });
        let e = run(
            &StashDropHandler::new(fake.clone()),
            StashDrop {
                repo: "/r".into(),
                index: 2,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "stash.not-found");
        assert_eq!(fake.calls(), ["list"]);
    }

    #[test]
    fn f_09_aplicar_con_conflictos_devuelve_los_archivos() {
        let fake = Arc::new(FakeStashes {
            conflicted: Mutex::new(vec!["a.txt".into()]),
            ..Default::default()
        });
        fake.entries.lock().unwrap().push(StashEntry {
            index: 0,
            commit: "abc".into(),
            message: "wip".into(),
            branch: Some("main".into()),
            date: "2026-12-01T10:00:00+01:00".into(),
            base: None,
        });
        let out = run(
            &StashApplyHandler::new(fake),
            StashApply {
                repo: "/r".into(),
                index: 0,
            },
        )
        .unwrap();
        assert!(out.in_progress);
        assert_eq!(out.conflicted_files, ["a.txt"]);
    }

    // ── F-10 Tags ──

    fn tag(name: &str, annotated: bool, published: bool) -> TagEntry {
        TagEntry {
            name: name.into(),
            head: "abc123".into(),
            annotated,
            date: "2026-12-01T10:00:00+01:00".into(),
            message: annotated.then(|| "nota".into()),
            published,
        }
    }

    #[test]
    fn f_10_lista_tags_ligeros_y_anotados() {
        let fake = Arc::new(FakeTags::default());
        fake.entries
            .lock()
            .unwrap()
            .extend([tag("v1", false, true), tag("v2", true, false)]);
        let out = run(&TagsQueryHandler::new(fake), VcTags { repo: "/r".into() }).unwrap();
        assert_eq!(out.len(), 2);
        assert!(!out[0].annotated && out[0].published);
        assert!(out[1].annotated && out[1].message.is_some());
    }

    #[test]
    fn f_10_crea_tag_ligero_y_anotado() {
        let fake = Arc::new(FakeTags::default());
        for (message, expected) in [
            (None, "create:v1.0:HEAD:"),
            (Some("nota".to_string()), "create:v2.0:main:nota"),
        ] {
            run(
                &CreateTagHandler::new(fake.clone()),
                CreateTag {
                    repo: "/r".into(),
                    name: expected.split(':').nth(1).unwrap().into(),
                    target: expected.split(':').nth(2).unwrap().into(),
                    message,
                },
            )
            .unwrap();
        }
        assert_eq!(fake.calls(), ["create:v1.0:HEAD:", "create:v2.0:main:nota"]);
    }

    #[test]
    fn f_10_rechaza_nombres_invalidos_y_no_llama_al_puerto() {
        let fake = Arc::new(FakeTags::default());
        let e = run(
            &CreateTagHandler::new(fake.clone()),
            CreateTag {
                repo: "/r".into(),
                name: "-v1".into(),
                target: "HEAD".into(),
                message: None,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "tag.invalid-name");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn f_10_borra_local_y_remoto() {
        let fake = Arc::new(FakeTags::default());
        run(
            &DeleteTagHandler::new(fake.clone()),
            DeleteTag {
                repo: "/r".into(),
                name: "v1".into(),
                remote: false,
            },
        )
        .unwrap();
        run(
            &DeleteTagHandler::new(fake.clone()),
            DeleteTag {
                repo: "/r".into(),
                name: "v1".into(),
                remote: true,
            },
        )
        .unwrap();
        assert_eq!(fake.calls(), ["delete:v1:false", "delete:v1:true"]);
    }

    #[test]
    fn f_10_push_de_todos_lista_primero_y_push_de_uno_directo() {
        let fake = Arc::new(FakeTags::default());
        fake.entries.lock().unwrap().push(tag("v1", false, false));
        fake.push_results.lock().unwrap().push(
            crate::version_control::application::ports::TagPushResult {
                name: "v1".into(),
                ok: true,
                message: None,
            },
        );
        let all = run(
            &PushTagsHandler::new(fake.clone()),
            PushTags {
                repo: "/r".into(),
                names: vec![],
            },
        )
        .unwrap();
        assert_eq!(all[0].name, "v1");
        let one = run(
            &PushTagsHandler::new(fake.clone()),
            PushTags {
                repo: "/r".into(),
                names: vec!["v1".into()],
            },
        )
        .unwrap();
        assert!(one[0].ok);
        assert_eq!(fake.calls(), ["list", "push:v1", "push:v1"]);
    }

    #[test]
    fn f_10_push_sin_tags_es_un_error_claro() {
        let fake = Arc::new(FakeTags::default());
        let e = run(
            &PushTagsHandler::new(fake),
            PushTags {
                repo: "/r".into(),
                names: vec![],
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "tag.none");
    }

    // ── S5 (#417) puertos ISP: las queries aceptan solo el Reader ──

    struct OnlyWorkingTreeReader;
    #[async_trait]
    impl WorkingTreeReader for OnlyWorkingTreeReader {
        async fn status(&self, _: &str) -> AppResult<RepoStatus> {
            Ok(RepoStatus::default())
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

    struct OnlyBranchReader;
    #[async_trait]
    impl BranchReader for OnlyBranchReader {
        async fn list(&self, _: &str) -> AppResult<BranchesDto> {
            Ok(BranchesDto::default())
        }
    }

    struct OnlyStashReader;
    #[async_trait]
    impl StashReader for OnlyStashReader {
        async fn list(&self, _: &str) -> AppResult<Vec<StashEntry>> {
            Ok(Vec::new())
        }
        async fn diff(&self, _: &str, _: u32) -> AppResult<String> {
            Ok(String::new())
        }
    }

    struct OnlyTagReader;
    #[async_trait]
    impl TagReader for OnlyTagReader {
        async fn list(&self, _: &str) -> AppResult<Vec<TagEntry>> {
            Ok(Vec::new())
        }
        async fn published_names(&self, _: &str) -> AppResult<Vec<String>> {
            Ok(Vec::new())
        }
    }

    struct OnlyWorktreeReader;
    #[async_trait]
    impl WorktreeReader for OnlyWorktreeReader {
        async fn list(&self, _: &str) -> AppResult<Vec<Worktree>> {
            Ok(Vec::new())
        }
        async fn path_state(
            &self,
            _: &str,
        ) -> AppResult<crate::version_control::domain::WorktreePathState> {
            Ok(crate::version_control::domain::WorktreePathState::Missing)
        }
        async fn merged_branches(&self, _: &str) -> AppResult<Vec<String>> {
            Ok(Vec::new())
        }
    }

    struct OnlyRemoteReader;
    #[async_trait]
    impl RemoteReader for OnlyRemoteReader {
        async fn list(&self, _: &str) -> AppResult<Vec<RemoteDto>> {
            Ok(Vec::new())
        }
        async fn force_push_preview(
            &self,
            _: &str,
            _: Option<&str>,
            _: Option<&str>,
        ) -> AppResult<ForcePushPreview> {
            Ok(ForcePushPreview::default())
        }
    }

    struct OnlyIntegrationReader;
    #[async_trait]
    impl IntegrationReader for OnlyIntegrationReader {
        async fn merge_preview(
            &self,
            _: &str,
            _: &str,
            _: &str,
        ) -> AppResult<crate::version_control::application::ports::MergePreviewData> {
            Ok(Default::default())
        }
        async fn rebase_preview(&self, _: &str, _: &str) -> AppResult<Vec<RebaseCommitDto>> {
            Ok(Vec::new())
        }
        async fn operation_context(
            &self,
            _: &str,
        ) -> AppResult<crate::version_control::application::ports::OperationContext> {
            Ok(Default::default())
        }
    }

    #[test]
    fn s5_las_queries_se_construyen_solo_con_lectores() {
        use crate::version_control::application::{
            MergePreviewHandler, RebasePreviewHandler, WorktreePrunePreviewHandler,
        };

        let wt: Arc<dyn WorkingTreeReader> = Arc::new(OnlyWorkingTreeReader);
        let _ = StatusQueryHandler::new(wt.clone());
        let _ = FileDiffQueryHandler::new(wt.clone());
        let _ = DiffQueryHandler::new(wt);

        let branches: Arc<dyn BranchReader> = Arc::new(OnlyBranchReader);
        let _ = BranchesQueryHandler::new(branches);

        let stashes: Arc<dyn StashReader> = Arc::new(OnlyStashReader);
        let _ = StashesQueryHandler::new(stashes.clone());
        let _ = StashDiffQueryHandler::new(stashes);

        let tags: Arc<dyn TagReader> = Arc::new(OnlyTagReader);
        let _ = TagsQueryHandler::new(tags.clone());
        let _ = PublishedTagsQueryHandler(tags);

        let worktrees: Arc<dyn WorktreeReader> = Arc::new(OnlyWorktreeReader);
        let _ = WorktreePrunePreviewHandler::new(worktrees);

        let remotes: Arc<dyn RemoteReader> = Arc::new(OnlyRemoteReader);
        let _ = RemotesQueryHandler::new(remotes.clone());
        let _ = ForcePushPreviewHandler::new(remotes);

        let integration: Arc<dyn IntegrationReader> = Arc::new(OnlyIntegrationReader);
        let _ = MergePreviewHandler::new(integration.clone());
        let _ = RebasePreviewHandler::new(integration);
    }
}
