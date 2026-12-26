//! Dobles de prueba in-memory que implementan los puertos (constitución II).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use arka_contract::{
    AuthorDto, BranchesDto, CommitDetailDto, HashDto, HistoryFilterDto, RebaseCommitDto, RemoteDto,
};
use async_trait::async_trait;

use super::ports::{
    BranchReader, BranchWriter, CancelToken, CommitDate, CommitHistoryReader, ConflictGateway,
    ConflictVersions, FileHistoryReader, ForcePushPreview, IntegrationReader, IntegrationWriter,
    LogEntry, MergePreviewData, OperationContext, OperationOutcome, PatchApplication, PatchGateway,
    RemoteReader, RemoteWriter, RepoStatus, RepositoryMaintenanceReader,
    RepositoryMaintenanceWriter, StashReader, StashWriter, TagPushResult, TagReader, TagWriter,
    WorkingTreeReader, WorkingTreeWriter, WorktreeReader, WorktreeWriter,
};
use crate::shared::{AppResult, DomainError, Progress, fail};
use crate::version_control::domain::{
    BlameReport, FileHistoryEntry, FsckReport, MaintenanceStatus, MergeStrategy, RebasePlan,
    RepositorySize, ResetKind, StaleRemoteBranch, StashEntry, TagEntry, Worktree,
    WorktreePathState,
};

#[derive(Default)]
pub struct FakeHistory {
    pub entries: Vec<LogEntry>,
    pub ranges: HashMap<String, Vec<String>>,
    pub remotes: Vec<String>,
    pub dates: Vec<CommitDate>,
    pub log_error: Option<DomainError>,
    pub last_filter: Mutex<Option<HistoryFilterDto>>,
    pub last_limit: Mutex<Option<u32>>,
    pub last_skip: Mutex<Option<u32>>,
    /// Páginas pedidas al puerto como `(skip, limit)`.
    pub log_calls: Mutex<Vec<(u32, u32)>>,
    /// Rangos pedidos a `rev_list`.
    pub range_calls: Mutex<Vec<String>>,
    pub last_dates_query: Mutex<Option<(Option<String>, String)>>,
    /// Detalle por hash; los que no están fallan.
    pub details: HashMap<String, CommitDetailDto>,
}

impl FakeHistory {
    pub fn new() -> Self {
        Self {
            remotes: vec!["origin".into()],
            ..Default::default()
        }
    }
}

#[async_trait]
impl CommitHistoryReader for FakeHistory {
    async fn log(
        &self,
        _repo: &str,
        filter: &HistoryFilterDto,
        limit: u32,
    ) -> AppResult<Vec<LogEntry>> {
        *self.last_filter.lock().unwrap() = Some(filter.clone());
        *self.last_limit.lock().unwrap() = Some(limit);
        if let Some(e) = &self.log_error {
            return Err(e.clone());
        }
        Ok(self.entries.iter().take(limit as usize).cloned().collect())
    }
    async fn log_page(
        &self,
        _repo: &str,
        filter: &HistoryFilterDto,
        skip: u32,
        limit: u32,
    ) -> AppResult<Vec<LogEntry>> {
        *self.last_filter.lock().unwrap() = Some(filter.clone());
        *self.last_skip.lock().unwrap() = Some(skip);
        *self.last_limit.lock().unwrap() = Some(limit);
        self.log_calls.lock().unwrap().push((skip, limit));
        if let Some(e) = &self.log_error {
            return Err(e.clone());
        }
        let start = (skip as usize).min(self.entries.len());
        let end = start.saturating_add(limit as usize).min(self.entries.len());
        Ok(self.entries[start..end].to_vec())
    }
    async fn rev_list(&self, _repo: &str, range: &str) -> AppResult<Vec<String>> {
        self.range_calls.lock().unwrap().push(range.to_string());
        Ok(self.ranges.get(range).cloned().unwrap_or_default())
    }
    async fn commit_detail(&self, _repo: &str, hash: &str) -> AppResult<CommitDetailDto> {
        match self.details.get(hash) {
            Some(d) => Ok(d.clone()),
            None => fail("not-implemented", ""),
        }
    }
    async fn commit_file_diff(&self, _repo: &str, _hash: &str, _path: &str) -> AppResult<String> {
        Ok(String::new())
    }
    async fn authors(&self, _repo: &str) -> AppResult<Vec<AuthorDto>> {
        Ok(vec![])
    }
    async fn commit_dates(
        &self,
        _repo: &str,
        author: Option<&str>,
        since: &str,
    ) -> AppResult<Vec<CommitDate>> {
        *self.last_dates_query.lock().unwrap() =
            Some((author.map(str::to_string), since.to_string()));
        Ok(self.dates.clone())
    }
    async fn remote_names(&self, _repo: &str) -> AppResult<Vec<String>> {
        Ok(self.remotes.clone())
    }
}

/// F-11: historial de archivo y blame en memoria con registro de la última consulta.
#[derive(Default)]
pub struct FakeFileHistory {
    pub entries: Vec<FileHistoryEntry>,
    pub report: BlameReport,
    pub calls: Mutex<Vec<String>>,
    pub error: Option<DomainError>,
}

impl FakeFileHistory {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl FileHistoryReader for FakeFileHistory {
    async fn file_history(
        &self,
        _repo: &str,
        path: &str,
        limit: u32,
    ) -> AppResult<Vec<FileHistoryEntry>> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("history:{path}:{limit}"));
        Ok(self.entries.iter().take(limit as usize).cloned().collect())
    }

    async fn blame(&self, _repo: &str, path: &str) -> AppResult<BlameReport> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls.lock().unwrap().push(format!("blame:{path}"));
        Ok(self.report.clone())
    }
}

pub struct FakeWorkingTree {
    pub current: Mutex<RepoStatus>,
    pub staged: String,
    /// Diff por `(ruta, staged)` que devuelve la query y lee el comando de selección.
    pub diffs: Mutex<HashMap<(String, bool), String>>,
    pub commits: Mutex<Vec<(String, bool)>>,
    pub calls: Mutex<Vec<String>>,
    /// Rutas cuyo estado no se puede leer (`status` falla).
    pub status_failures: Mutex<Vec<String>>,
}

impl Default for FakeWorkingTree {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeWorkingTree {
    pub fn new() -> Self {
        Self {
            current: Mutex::new(RepoStatus {
                branch: Some("main".into()),
                head: Some("abc".into()),
                upstream: Some("origin/main".into()),
                ..Default::default()
            }),
            staged: String::new(),
            diffs: Mutex::default(),
            commits: Mutex::default(),
            calls: Mutex::default(),
            status_failures: Mutex::default(),
        }
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn record(&self, action: &str, paths: &[String]) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{action}:{}", paths.join(",")));
        Ok(())
    }
}

#[async_trait]
impl WorkingTreeReader for FakeWorkingTree {
    async fn status(&self, repo: &str) -> AppResult<RepoStatus> {
        if self
            .status_failures
            .lock()
            .unwrap()
            .iter()
            .any(|p| p == repo)
        {
            return Err(DomainError::new(
                "git.status",
                format!("no se pudo leer {repo}"),
            ));
        }
        Ok(self.current.lock().unwrap().clone())
    }
    async fn diff(&self, _repo: &str, path: &str, staged: bool) -> AppResult<String> {
        Ok(self
            .diffs
            .lock()
            .unwrap()
            .get(&(path.to_string(), staged))
            .cloned()
            .unwrap_or_default())
    }
    async fn staged_diff(&self, _repo: &str) -> AppResult<String> {
        Ok(self.staged.clone())
    }
    async fn unstaged_diff(&self, _repo: &str) -> AppResult<String> {
        Ok(String::new())
    }
}

#[async_trait]
impl WorkingTreeWriter for FakeWorkingTree {
    async fn stage(&self, _repo: &str, paths: &[String]) -> AppResult<()> {
        self.record("stage", paths)
    }
    async fn unstage(&self, _repo: &str, paths: &[String]) -> AppResult<()> {
        self.record("unstage", paths)
    }
    async fn discard(&self, _repo: &str, paths: &[String]) -> AppResult<()> {
        self.record("discard", paths)
    }
    async fn commit(
        &self,
        _repo: &str,
        message: &str,
        amend: bool,
        no_verify: bool,
    ) -> AppResult<HashDto> {
        if no_verify {
            self.record("commit-no-verify", &[])?;
        }
        self.commits
            .lock()
            .unwrap()
            .push((message.to_string(), amend));
        Ok(HashDto {
            hash: "f".repeat(40),
        })
    }
    async fn stash(
        &self,
        _repo: &str,
        message: Option<&str>,
        include_untracked: bool,
    ) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!(
            "stash:{}:{include_untracked}",
            message.unwrap_or("")
        ));
        Ok(())
    }
    async fn stash_pop(&self, _repo: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push("stashPop".into());
        Ok(())
    }
}

/// F-09: pila de stashes en memoria con conflictos simulables.
#[derive(Default)]
pub struct FakeStashes {
    pub entries: Mutex<Vec<StashEntry>>,
    pub diff: String,
    pub conflicted: Mutex<Vec<String>>,
    pub calls: Mutex<Vec<String>>,
    pub error: Option<DomainError>,
}

impl FakeStashes {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn outcome(&self, action: &str, index: u32) -> AppResult<OperationOutcome> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls.lock().unwrap().push(format!("{action}:{index}"));
        let conflicted = self.conflicted.lock().unwrap().clone();
        Ok(OperationOutcome {
            operation: None,
            in_progress: !conflicted.is_empty(),
            conflicted_files: conflicted,
            message: format!("{action} {index}"),
        })
    }
}

#[async_trait]
impl StashReader for FakeStashes {
    async fn list(&self, _repo: &str) -> AppResult<Vec<StashEntry>> {
        self.calls.lock().unwrap().push("list".into());
        Ok(self.entries.lock().unwrap().clone())
    }
    async fn diff(&self, _repo: &str, index: u32) -> AppResult<String> {
        self.calls.lock().unwrap().push(format!("diff:{index}"));
        Ok(self.diff.clone())
    }
}

#[async_trait]
impl StashWriter for FakeStashes {
    async fn apply(&self, _repo: &str, index: u32) -> AppResult<OperationOutcome> {
        self.outcome("apply", index)
    }
    async fn pop(&self, _repo: &str, index: u32) -> AppResult<OperationOutcome> {
        self.outcome("pop", index)
    }
    async fn discard(&self, _repo: &str, index: u32) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("drop:{index}"));
        Ok(())
    }
}

/// F-10: tags en memoria.
#[derive(Default)]
pub struct FakeTags {
    pub entries: Mutex<Vec<TagEntry>>,
    pub push_results: Mutex<Vec<TagPushResult>>,
    pub calls: Mutex<Vec<String>>,
    pub error: Option<DomainError>,
}

impl FakeTags {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl TagReader for FakeTags {
    async fn published_names(&self, _repo: &str) -> AppResult<Vec<String>> {
        Ok(self
            .entries
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.published)
            .map(|t| t.name.clone())
            .collect())
    }
    async fn list(&self, _repo: &str) -> AppResult<Vec<TagEntry>> {
        self.calls.lock().unwrap().push("list".into());
        Ok(self.entries.lock().unwrap().clone())
    }
}

#[async_trait]
impl TagWriter for FakeTags {
    async fn create(
        &self,
        _repo: &str,
        name: &str,
        target: &str,
        message: Option<&str>,
    ) -> AppResult<()> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("create:{name}:{target}:{}", message.unwrap_or("")));
        Ok(())
    }
    async fn delete(&self, _repo: &str, name: &str, remote: bool) -> AppResult<()> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("delete:{name}:{remote}"));
        Ok(())
    }
    async fn push(
        &self,
        _repo: &str,
        names: &[String],
        _progress: Option<Progress>,
    ) -> AppResult<Vec<TagPushResult>> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("push:{}", names.join(",")));
        Ok(self.push_results.lock().unwrap().clone())
    }
}

/// Registra los patches aplicados y permite simular errores de `git apply`.
#[derive(Default)]
pub struct FakePatch {
    pub calls: Mutex<Vec<(String, PatchApplication, String)>>,
    pub error: Option<DomainError>,
}

impl FakePatch {
    pub fn calls(&self) -> Vec<(String, PatchApplication, String)> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl PatchGateway for FakePatch {
    async fn apply(&self, repo: &str, patch: &str, application: PatchApplication) -> AppResult<()> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls
            .lock()
            .unwrap()
            .push((repo.to_string(), application, patch.to_string()));
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeBranches {
    pub data: BranchesDto,
    pub calls: Mutex<Vec<String>>,
    /// Ramas cuyo `delete` falla con `git.branch-not-merged` (F-05, #407).
    pub delete_failures: Vec<String>,
    /// Ramas cuyo `create` falla al deshacer un borrado (F-05, #407).
    pub create_failures: Vec<String>,
    /// F-05 (#407): referencias en memoria para probar el diario de un borrado en lote.
    pub refs: Option<Arc<FakeRefs>>,
}

impl FakeBranches {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl BranchReader for FakeBranches {
    async fn list(&self, _repo: &str) -> AppResult<BranchesDto> {
        Ok(self.data.clone())
    }
}

#[async_trait]
impl BranchWriter for FakeBranches {
    async fn checkout(&self, _repo: &str, reference: &str) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("checkout:{reference}"));
        Ok(())
    }
    async fn create(&self, _repo: &str, name: &str, from: &str, checkout: bool) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("create:{name}:{from}:{checkout}"));
        if self.create_failures.iter().any(|n| n == name) {
            return Err(crate::shared::DomainError::new(
                "branch.create-failed",
                format!("No se pudo crear la rama {name}"),
            ));
        }
        if let Some(refs) = &self.refs {
            refs.set_branch(name, from);
        }
        Ok(())
    }
    async fn delete(&self, _repo: &str, name: &str, force: bool) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("delete:{name}:{force}"));
        if self.delete_failures.iter().any(|n| n == name) {
            return Err(crate::shared::DomainError::new(
                "git.branch-not-merged",
                "La rama no está fusionada. Usa \"forzar\" si estás seguro.",
            ));
        }
        if let Some(refs) = &self.refs {
            refs.remove_branch(name);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeWorktrees {
    pub items: Vec<Worktree>,
    /// Estado de las rutas que no son worktrees (validación de la carpeta destino).
    pub path_state: WorktreePathState,
    /// Rutas de worktrees cuya carpeta no existe (F-16.7: unidad desconectada).
    pub offline_paths: Vec<String>,
    pub merged_branches: Vec<String>,
    /// Consultas de ramas mergeadas (cada una es un proceso de git).
    pub merged_queries: Mutex<usize>,
    pub list_error: Option<DomainError>,
    pub add_error: Option<DomainError>,
    /// Rutas cuyo `remove` falla.
    pub remove_failures: Vec<String>,
    pub calls: Mutex<Vec<String>>,
}

impl FakeWorktrees {
    pub fn new(items: Vec<Worktree>) -> Self {
        Self {
            items,
            path_state: WorktreePathState::Missing,
            ..Default::default()
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl WorktreeReader for FakeWorktrees {
    async fn list(&self, _repo: &str) -> AppResult<Vec<Worktree>> {
        if let Some(e) = &self.list_error {
            return Err(e.clone());
        }
        Ok(self.items.clone())
    }
    async fn path_state(&self, path: &str) -> AppResult<WorktreePathState> {
        if self.offline_paths.iter().any(|offline| offline == path) {
            return Ok(WorktreePathState::Missing);
        }
        // Las rutas de worktrees ya listados existen salvo que se marquen como desconectadas;
        // el resto son candidatas a carpeta destino y usan el estado configurado en el test.
        if self.items.iter().any(|item| item.path == path) {
            return Ok(WorktreePathState::Occupied);
        }
        Ok(self.path_state)
    }
    async fn merged_branches(&self, _repo: &str) -> AppResult<Vec<String>> {
        *self.merged_queries.lock().unwrap() += 1;
        Ok(self.merged_branches.clone())
    }
}

#[async_trait]
impl WorktreeWriter for FakeWorktrees {
    async fn add(
        &self,
        _repo: &str,
        path: &str,
        reference: &str,
        new_branch: Option<&str>,
    ) -> AppResult<()> {
        if let Some(e) = &self.add_error {
            return Err(e.clone());
        }
        self.calls.lock().unwrap().push(format!(
            "add:{path}:{reference}:{}",
            new_branch.unwrap_or("")
        ));
        Ok(())
    }
    async fn remove(&self, _repo: &str, path: &str, force: bool) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("remove:{path}:{force}"));
        if self.remove_failures.iter().any(|p| p == path) {
            return Err(DomainError::new(
                "git.worktree-remove",
                format!("no se pudo eliminar {path}"),
            ));
        }
        Ok(())
    }
    async fn lock(&self, _repo: &str, path: &str, reason: Option<&str>) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("lock:{path}:{}", reason.unwrap_or("")));
        Ok(())
    }
    async fn unlock(&self, _repo: &str, path: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("unlock:{path}"));
        Ok(())
    }
    async fn prune(&self, _repo: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push("prune".into());
        Ok(())
    }
}

/// Registra las llamadas y reenvía una línea de progreso para comprobar el streaming.
pub struct FakeRemotes {
    pub calls: Mutex<Vec<String>>,
    pub list: Mutex<Vec<RemoteDto>>,
    pub preview: Mutex<ForcePushPreview>,
    pub error: Option<DomainError>,
}

impl Default for FakeRemotes {
    fn default() -> Self {
        Self {
            calls: Mutex::default(),
            list: Mutex::default(),
            preview: Mutex::new(ForcePushPreview {
                fast_forward: true,
                remote_ref: "refs/heads/main".into(),
                ..Default::default()
            }),
            error: None,
        }
    }
}

impl FakeRemotes {
    fn record(&self, call: String, progress: Option<Progress>) -> AppResult<()> {
        if let Some(p) = progress {
            p(format!("progreso {call}"));
        }
        self.calls.lock().unwrap().push(call);
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl RemoteReader for FakeRemotes {
    async fn list(&self, _repo: &str) -> AppResult<Vec<RemoteDto>> {
        self.record("list".into(), None)?;
        Ok(self.list.lock().unwrap().clone())
    }
    async fn force_push_preview(
        &self,
        _repo: &str,
        remote: Option<&str>,
        branch: Option<&str>,
    ) -> AppResult<ForcePushPreview> {
        self.record(
            format!("preview:{}:{}", remote.unwrap_or(""), branch.unwrap_or("")),
            None,
        )?;
        Ok(self.preview.lock().unwrap().clone())
    }
}

#[async_trait]
impl RemoteWriter for FakeRemotes {
    async fn fetch(
        &self,
        _repo: &str,
        unattended: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        let call = if unattended {
            "fetch:unattended"
        } else {
            "fetch"
        };
        self.record(call.into(), progress)
    }
    async fn pull(
        &self,
        _repo: &str,
        rebase: bool,
        ff_only: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        self.record(format!("pull:{rebase}:{ff_only}"), progress)
    }
    async fn push(
        &self,
        _repo: &str,
        set_upstream: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        self.record(format!("push:{set_upstream}"), progress)
    }
    async fn add(
        &self,
        _repo: &str,
        name: &str,
        url: &str,
        push_url: Option<&str>,
    ) -> AppResult<()> {
        self.record(format!("add:{name}:{url}:{}", push_url.unwrap_or("")), None)
    }
    async fn rename(&self, _repo: &str, from: &str, to: &str) -> AppResult<()> {
        self.record(format!("rename:{from}:{to}"), None)
    }
    async fn set_url(
        &self,
        _repo: &str,
        name: &str,
        fetch_url: &str,
        push_url: Option<&str>,
    ) -> AppResult<()> {
        self.record(
            format!("setUrl:{name}:{fetch_url}:{}", push_url.unwrap_or("")),
            None,
        )
    }
    async fn remove(&self, _repo: &str, name: &str) -> AppResult<()> {
        self.record(format!("remove:{name}"), None)
    }
    async fn force_push(
        &self,
        _repo: &str,
        remote: &str,
        branch: &str,
        expected_remote: Option<&str>,
        progress: Option<Progress>,
        _cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        self.record(
            format!(
                "forcePush:{remote}:{branch}:{}",
                expected_remote.unwrap_or("")
            ),
            progress,
        )
    }
}

/// F-17.1–F-17.4: tamaño, salud, fsck y mantenimiento configurables, con registro de llamadas.
#[derive(Default)]
pub struct FakeMaintenance {
    pub size: RepositorySize,
    pub calls: Mutex<Vec<String>>,
    pub error: Option<DomainError>,
    pub cancelled: Mutex<Option<bool>>,
    pub remotes: Vec<String>,
    pub stale: Vec<StaleRemoteBranch>,
    pub fsck: FsckReport,
    pub status: MaintenanceStatus,
}

impl FakeMaintenance {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn check(&self) -> AppResult<()> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }

    fn record(&self, call: String, progress: Option<Progress>, cancel: Option<CancelToken>) {
        if let Some(p) = progress {
            p(format!("progreso {call}"));
        }
        *self.cancelled.lock().unwrap() = Some(cancel.is_some());
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait]
impl RepositoryMaintenanceReader for FakeMaintenance {
    async fn size(&self, _repo: &str) -> AppResult<RepositorySize> {
        self.check()?;
        Ok(self.size)
    }

    async fn remotes(&self, _repo: &str) -> AppResult<Vec<String>> {
        self.check()?;
        Ok(self.remotes.clone())
    }

    async fn stale_remote_branches(&self, _repo: &str) -> AppResult<Vec<StaleRemoteBranch>> {
        self.check()?;
        Ok(self.stale.clone())
    }

    async fn fsck(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<FsckReport> {
        self.check()?;
        self.record(format!("fsck:{repo}"), progress, cancel);
        Ok(self.fsck.clone())
    }

    async fn maintenance_status(&self, _repo: &str) -> AppResult<MaintenanceStatus> {
        self.check()?;
        Ok(self.status.clone())
    }
}

#[async_trait]
impl RepositoryMaintenanceWriter for FakeMaintenance {
    async fn optimize(
        &self,
        repo: &str,
        aggressive: bool,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        self.check()?;
        if let Some(p) = progress {
            p(format!("progreso optimize:{aggressive}"));
        }
        *self.cancelled.lock().unwrap() = Some(cancel.is_some());
        self.calls
            .lock()
            .unwrap()
            .push(format!("optimize:{repo}:{aggressive}"));
        Ok(())
    }

    async fn prune_remote(
        &self,
        repo: &str,
        remote: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        self.check()?;
        self.record(format!("pruneRemote:{repo}:{remote}"), progress, cancel);
        Ok(())
    }

    async fn maintenance_run(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        self.check()?;
        self.record(format!("maintenanceRun:{repo}"), progress, cancel);
        Ok(())
    }

    async fn maintenance_start(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        self.check()?;
        self.record(format!("maintenanceStart:{repo}"), progress, cancel);
        Ok(())
    }

    async fn maintenance_stop(&self, repo: &str) -> AppResult<()> {
        self.check()?;
        self.calls
            .lock()
            .unwrap()
            .push(format!("maintenanceStop:{repo}"));
        Ok(())
    }

    async fn clear_stale_lock(&self, repo: &str) -> AppResult<bool> {
        self.check()?;
        self.calls
            .lock()
            .unwrap()
            .push(format!("clearStaleLock:{repo}"));
        Ok(true)
    }
}

/// F-07: archivos en conflicto en memoria y registro de escrituras/`git add`.
#[derive(Default)]
pub struct FakeConflicts {
    pub files: Mutex<HashMap<String, String>>,
    pub versions: Mutex<HashMap<String, ConflictVersions>>,
    pub staged: Mutex<Vec<String>>,
    pub writes: Mutex<Vec<(String, String)>>,
    /// F-07.6: diff `HEAD` → resultado por archivo.
    pub result_diffs: Mutex<HashMap<String, String>>,
    pub error: Option<DomainError>,
}

impl FakeConflicts {
    fn check(&self) -> AppResult<()> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl ConflictGateway for FakeConflicts {
    async fn read(&self, _repo: &str, path: &str) -> AppResult<String> {
        self.check()?;
        Ok(self
            .files
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .unwrap_or_default())
    }

    async fn write(&self, _repo: &str, path: &str, content: &str) -> AppResult<()> {
        self.check()?;
        self.files
            .lock()
            .unwrap()
            .insert(path.to_string(), content.to_string());
        self.writes
            .lock()
            .unwrap()
            .push((path.to_string(), content.to_string()));
        Ok(())
    }

    async fn versions(&self, _repo: &str, path: &str) -> AppResult<ConflictVersions> {
        self.check()?;
        Ok(self
            .versions
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .unwrap_or_default())
    }

    async fn stage(&self, _repo: &str, path: &str) -> AppResult<()> {
        self.check()?;
        self.staged.lock().unwrap().push(path.to_string());
        Ok(())
    }

    async fn result_diff(&self, _repo: &str, path: &str) -> AppResult<String> {
        self.check()?;
        Ok(self
            .result_diffs
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .unwrap_or_default())
    }
}

/// F-06: doble de prueba de integración de ramas; registra cada operación.
#[derive(Default)]
pub struct FakeIntegration {
    pub preview: MergePreviewData,
    pub rebase_commits: Vec<RebaseCommitDto>,
    pub outcome: Mutex<OperationOutcome>,
    pub merges: Mutex<Vec<String>>,
    pub rebases: Mutex<Vec<String>>,
    pub cherry_picks: Mutex<Vec<String>>,
    pub reverts: Mutex<Vec<String>>,
    pub resets: Mutex<Vec<String>>,
    pub operation_calls: Mutex<Vec<String>>,
    /// F-07.6: contexto que devuelve `operation_context`.
    pub context: Mutex<OperationContext>,
    pub error: Option<DomainError>,
}

impl FakeIntegration {
    fn result(&self) -> AppResult<OperationOutcome> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(self.outcome.lock().unwrap().clone()),
        }
    }
}
#[async_trait]
impl IntegrationReader for FakeIntegration {
    async fn merge_preview(
        &self,
        _repo: &str,
        _source: &str,
        _target: &str,
    ) -> AppResult<MergePreviewData> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(self.preview.clone()),
        }
    }

    async fn rebase_preview(
        &self,
        _repo: &str,
        _upstream: &str,
    ) -> AppResult<Vec<RebaseCommitDto>> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(self.rebase_commits.clone()),
        }
    }

    async fn operation_context(&self, _repo: &str) -> AppResult<OperationContext> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(self.context.lock().unwrap().clone()),
        }
    }
}

#[async_trait]
impl IntegrationWriter for FakeIntegration {
    async fn merge(
        &self,
        _repo: &str,
        source: &str,
        target: &str,
        strategy: MergeStrategy,
        _progress: Option<Progress>,
        _cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        self.merges
            .lock()
            .unwrap()
            .push(format!("{source}:{target}:{}", strategy.flag()));
        self.result()
    }

    async fn rebase(
        &self,
        _repo: &str,
        upstream: &str,
        plan: &RebasePlan,
        _progress: Option<Progress>,
        _cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        let steps: Vec<String> = plan
            .steps()
            .iter()
            .map(|s| format!("{}:{}", s.hash, s.action.label().to_lowercase()))
            .collect();
        self.rebases
            .lock()
            .unwrap()
            .push(format!("{upstream}:{}", steps.join(",")));
        self.result()
    }

    async fn cherry_pick(
        &self,
        _repo: &str,
        hashes: &[String],
        no_commit: bool,
        _progress: Option<Progress>,
        _cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        self.cherry_picks
            .lock()
            .unwrap()
            .push(format!("{}:{no_commit}", hashes.join(",")));
        self.result()
    }

    async fn revert(
        &self,
        _repo: &str,
        hashes: &[String],
        no_commit: bool,
        message: Option<&str>,
        _progress: Option<Progress>,
        _cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        self.reverts.lock().unwrap().push(format!(
            "{}:{no_commit}:{}",
            hashes.join(","),
            message.unwrap_or("")
        ));
        self.result()
    }

    async fn reset(
        &self,
        _repo: &str,
        target: &str,
        kind: ResetKind,
        _progress: Option<Progress>,
        _cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        self.resets
            .lock()
            .unwrap()
            .push(format!("{target}:{}", kind.label().to_lowercase()));
        self.result()
    }

    async fn continue_operation(&self, _repo: &str) -> AppResult<OperationOutcome> {
        self.operation_calls.lock().unwrap().push("continue".into());
        self.result()
    }

    async fn abort_operation(&self, _repo: &str) -> AppResult<OperationOutcome> {
        self.operation_calls.lock().unwrap().push("abort".into());
        self.result()
    }

    async fn skip_operation(&self, _repo: &str) -> AppResult<OperationOutcome> {
        self.operation_calls.lock().unwrap().push("skip".into());
        self.result()
    }
}

/// F-25: referencias en memoria. `after_next_call` simula que la operación movió HEAD.
#[derive(Default)]
pub struct FakeRefs {
    pub state: Mutex<(Option<String>, Option<String>)>,
    pub branches: Mutex<HashMap<String, String>>,
    pub pending: Mutex<Option<(String, String)>>,
    pub snapshots: Mutex<u32>,
    pub calls: Mutex<Vec<String>>,
    /// F-25.3: diff que devuelve `diff_to`.
    pub diff: Mutex<String>,
    /// F-25.4: commits perdidos que devuelve `lost_commits`.
    pub lost: Mutex<Vec<crate::version_control::domain::UnreachableCommit>>,
    /// F-25.7: `(gc.reflogExpire, gc.reflogExpireUnreachable)` configurados.
    pub expiry: Mutex<(Option<String>, Option<String>)>,
}

impl FakeRefs {
    pub fn at(branch: &str, head: &str) -> Self {
        let refs = Self::default();
        *refs.state.lock().unwrap() = (Some(branch.into()), Some(head.into()));
        refs.set_branch(branch, head);
        refs
    }

    pub fn set_branch(&self, name: &str, hash: &str) {
        self.branches
            .lock()
            .unwrap()
            .insert(name.into(), hash.into());
    }

    pub fn remove_branch(&self, name: &str) {
        self.branches.lock().unwrap().remove(name);
    }

    pub fn branch(&self, name: &str) -> Option<String> {
        self.branches.lock().unwrap().get(name).cloned()
    }

    /// Tras la primera foto, HEAD pasa a `branch@head` (simula la operación real).
    pub fn after_next_call(&self, branch: &str, head: &str) {
        *self.pending.lock().unwrap() = Some((branch.into(), head.into()));
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl super::ports::RefGateway for FakeRefs {
    async fn snapshot(
        &self,
        _repo: &str,
        tracked: Option<&str>,
    ) -> AppResult<crate::version_control::domain::RefSnapshot> {
        let mut n = self.snapshots.lock().unwrap();
        *n += 1;
        if *n == 2
            && let Some((branch, head)) = self.pending.lock().unwrap().take()
        {
            self.set_branch(&branch, &head);
            *self.state.lock().unwrap() = (Some(branch), Some(head));
        }
        let (branch, head) = self.state.lock().unwrap().clone();
        Ok(crate::version_control::domain::RefSnapshot {
            branch,
            head,
            tracked: tracked.and_then(|t| self.branches.lock().unwrap().get(t).cloned()),
            tracked_branches: Vec::new(),
        })
    }
    async fn reflog(
        &self,
        _repo: &str,
        reference: &str,
        limit: u32,
    ) -> AppResult<Vec<crate::version_control::domain::ReflogEntry>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("reflog:{reference}:{limit}"));
        Ok(vec![crate::version_control::domain::ReflogEntry {
            selector: "HEAD@{0}".into(),
            hash: "abc1234def".into(),
            action: arka_contract::ReflogActionDto::Commit,
            message: "feat: x".into(),
            date: "2026-12-08T10:00:00+01:00".into(),
        }])
    }
    async fn reset_to(
        &self,
        _repo: &str,
        target: &str,
        mode: super::ports::RestoreMode,
    ) -> AppResult<()> {
        let mode = match mode {
            super::ports::RestoreMode::Soft => "soft",
            super::ports::RestoreMode::Mixed => "mixed",
            super::ports::RestoreMode::Keep => "keep",
        };
        self.calls
            .lock()
            .unwrap()
            .push(format!("reset:{mode}:{target}"));
        Ok(())
    }
    async fn move_branch(&self, _repo: &str, branch: &str, target: &str) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("branch-f:{branch}:{target}"));
        Ok(())
    }
    async fn diff_to(&self, _repo: &str, target: &str, own_changes: bool) -> AppResult<String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("diff:{target}:{own_changes}"));
        Ok(self.diff.lock().unwrap().clone())
    }
    async fn lost_commits(
        &self,
        _repo: &str,
    ) -> AppResult<Vec<crate::version_control::domain::UnreachableCommit>> {
        Ok(self.lost.lock().unwrap().clone())
    }
    async fn expire_reflog(&self, _repo: &str, expire: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("expire:{expire}"));
        Ok(())
    }
    async fn expiry_config(&self, _repo: &str) -> AppResult<(Option<String>, Option<String>)> {
        Ok(self.expiry.lock().unwrap().clone())
    }
}

/// F-26: submódulos en memoria.
#[derive(Default)]
pub struct FakeSubmodules {
    pub snapshot: crate::version_control::domain::SubmoduleSnapshot,
    pub calls: Mutex<Vec<String>>,
    /// F-26.4: rutas ocupadas.
    pub existing: Vec<String>,
    /// F-26.6: rango que devuelve `remote_range`.
    pub range: super::ports::SubmoduleRange,
}

impl FakeSubmodules {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl super::ports::SubmoduleGateway for FakeSubmodules {
    async fn snapshot(
        &self,
        _repo: &str,
    ) -> AppResult<crate::version_control::domain::SubmoduleSnapshot> {
        Ok(self.snapshot.clone())
    }
    async fn update(
        &self,
        _repo: &str,
        path: Option<&str>,
        _progress: Option<Progress>,
    ) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("update:{}", path.unwrap_or("*")));
        Ok(())
    }
    async fn sync(&self, _repo: &str, path: Option<&str>) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("sync:{}", path.unwrap_or("*")));
        Ok(())
    }
    async fn path_exists(&self, _repo: &str, path: &str) -> AppResult<bool> {
        Ok(self.existing.iter().any(|p| p == path))
    }
    async fn add(
        &self,
        _repo: &str,
        url: &str,
        path: &str,
        branch: Option<&str>,
        _progress: Option<Progress>,
    ) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("add:{url}:{path}:{}", branch.unwrap_or("-")));
        Ok(())
    }
    async fn remove_step(
        &self,
        _repo: &str,
        step: crate::version_control::domain::SubmoduleRemovalStep,
        path: &str,
        name: &str,
    ) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{step:?}:{path}:{name}"));
        Ok(())
    }
    async fn remote_range(
        &self,
        _repo: &str,
        path: &str,
        upstream: &str,
        limit: usize,
    ) -> AppResult<super::ports::SubmoduleRange> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("range:{path}:{upstream}:{limit}"));
        Ok(self.range.clone())
    }
    async fn update_remote(
        &self,
        _repo: &str,
        path: &str,
        _progress: Option<Progress>,
    ) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("update-remote:{path}"));
        Ok(())
    }
}

/// F-26: Git LFS en memoria (`version: None` = no instalado).
#[derive(Default)]
pub struct FakeLfs {
    pub attributes: String,
    pub version: Option<String>,
    pub files: Vec<arka_contract::LfsFileDto>,
    pub calls: Mutex<Vec<String>>,
    /// F-26.10: tamaños que devuelve `file_sizes`.
    pub sizes: Vec<crate::version_control::domain::RepoFileSize>,
    /// F-26.14: resultado de `fsck` y de `hooks_installed`.
    pub fsck: arka_contract::LfsFsckDto,
    pub hooks: bool,
}

impl FakeLfs {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl super::ports::LfsGateway for FakeLfs {
    async fn gitattributes(&self, _repo: &str) -> AppResult<String> {
        Ok(self.attributes.clone())
    }
    async fn version(&self, _repo: &str) -> Option<String> {
        self.version.clone()
    }
    async fn files(&self, _repo: &str) -> AppResult<Vec<arka_contract::LfsFileDto>> {
        Ok(self.files.clone())
    }
    async fn pull(
        &self,
        _repo: &str,
        include: Option<&str>,
        _progress: Option<Progress>,
    ) -> AppResult<()> {
        let call = include.map_or("pull".to_string(), |i| format!("pull:{i}"));
        self.calls.lock().unwrap().push(call);
        Ok(())
    }
    async fn fetch(
        &self,
        _repo: &str,
        include: Option<&str>,
        _progress: Option<Progress>,
    ) -> AppResult<()> {
        let call = include.map_or("fetch".to_string(), |i| format!("fetch:{i}"));
        self.calls.lock().unwrap().push(call);
        Ok(())
    }
    async fn fsck(&self, _repo: &str) -> AppResult<arka_contract::LfsFsckDto> {
        self.calls.lock().unwrap().push("fsck".into());
        Ok(self.fsck.clone())
    }
    async fn hooks_installed(&self, _repo: &str) -> bool {
        self.hooks
    }
    async fn file_sizes(
        &self,
        _repo: &str,
    ) -> AppResult<Vec<crate::version_control::domain::RepoFileSize>> {
        Ok(self.sizes.clone())
    }
    async fn install(&self, _repo: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push("install".into());
        Ok(())
    }
    async fn track(&self, _repo: &str, pattern: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("track:{pattern}"));
        Ok(())
    }
    async fn untrack(&self, _repo: &str, pattern: &str) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("untrack:{pattern}"));
        Ok(())
    }
}

/// F-27: archivos de reglas en memoria.
#[derive(Default)]
pub struct FakeIgnore {
    pub gitignore: Mutex<String>,
    pub exclude: Mutex<String>,
    pub tracked: Vec<String>,
    pub calls: Mutex<Vec<String>>,
    /// Archivos de reglas por ruta relativa (`web/.gitignore`, `.gitattributes`…).
    pub files: Mutex<std::collections::HashMap<String, String>>,
    /// Resultado de `check-ignore -v` por ruta.
    pub ignored:
        Mutex<std::collections::HashMap<String, crate::version_control::domain::IgnoreMatch>>,
    /// Archivos que casan con cada patrón `--exclude`.
    pub matches: Mutex<std::collections::HashMap<String, Vec<String>>>,
    pub tracked_ignored: Vec<String>,
}

impl FakeIgnore {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn slot(&self, target: arka_contract::IgnoreTargetDto) -> &Mutex<String> {
        match target {
            arka_contract::IgnoreTargetDto::Gitignore
            | arka_contract::IgnoreTargetDto::FolderGitignore => &self.gitignore,
            arka_contract::IgnoreTargetDto::Exclude => &self.exclude,
        }
    }
}

#[async_trait]
impl super::ports::IgnoreGateway for FakeIgnore {
    async fn rules_file(
        &self,
        _repo: &str,
        target: arka_contract::IgnoreTargetDto,
    ) -> AppResult<String> {
        Ok(match target {
            arka_contract::IgnoreTargetDto::Gitignore
            | arka_contract::IgnoreTargetDto::FolderGitignore => ".gitignore".into(),
            arka_contract::IgnoreTargetDto::Exclude => ".git/info/exclude".into(),
        })
    }
    async fn read_rules(
        &self,
        _repo: &str,
        target: arka_contract::IgnoreTargetDto,
    ) -> AppResult<String> {
        Ok(self.slot(target).lock().unwrap().clone())
    }
    async fn write_rules(
        &self,
        _repo: &str,
        target: arka_contract::IgnoreTargetDto,
        content: &str,
    ) -> AppResult<()> {
        *self.slot(target).lock().unwrap() = content.to_string();
        self.calls.lock().unwrap().push(format!("write {target:?}"));
        Ok(())
    }
    async fn is_tracked(&self, _repo: &str, path: &str) -> AppResult<bool> {
        let p = path.trim_end_matches('/');
        Ok(self
            .tracked
            .iter()
            .any(|t| t == p || t.starts_with(&format!("{p}/"))))
    }
    async fn untrack(&self, _repo: &str, path: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("untrack {path}"));
        Ok(())
    }
    async fn read_file(&self, _repo: &str, file: &str) -> AppResult<Option<String>> {
        Ok(self.files.lock().unwrap().get(file).cloned())
    }
    async fn write_file(&self, _repo: &str, file: &str, content: &str) -> AppResult<()> {
        self.files
            .lock()
            .unwrap()
            .insert(file.to_string(), content.to_string());
        self.calls.lock().unwrap().push(format!("write {file}"));
        Ok(())
    }
    async fn check_ignore(
        &self,
        _repo: &str,
        path: &str,
    ) -> AppResult<Option<crate::version_control::domain::IgnoreMatch>> {
        Ok(self.ignored.lock().unwrap().get(path).cloned())
    }
    async fn matching_files(
        &self,
        _repo: &str,
        dir: &str,
        exclude: &str,
        limit: usize,
    ) -> AppResult<Vec<String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("match {dir}:{exclude}"));
        Ok(self
            .matches
            .lock()
            .unwrap()
            .get(exclude)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .take(limit)
            .collect())
    }
    async fn tracked_ignored(&self, _repo: &str, limit: usize) -> AppResult<Vec<String>> {
        Ok(self.tracked_ignored.iter().take(limit).cloned().collect())
    }
    async fn untrack_paths(&self, _repo: &str, paths: &[String]) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("untrack {}", paths.join(" ")));
        Ok(())
    }
}

/// F-29: carpeta de hooks en memoria. `rename`/`install` modifican el snapshot.
#[derive(Default)]
pub struct FakeHooks {
    pub snapshot: Mutex<crate::version_control::domain::HookSnapshot>,
    pub contents: HashMap<String, String>,
    pub exit_code: i32,
    pub calls: Mutex<Vec<String>>,
}

impl FakeHooks {
    pub fn with(snapshot: crate::version_control::domain::HookSnapshot) -> Self {
        Self {
            snapshot: Mutex::new(snapshot),
            ..Default::default()
        }
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl super::ports::HookGateway for FakeHooks {
    async fn snapshot(
        &self,
        _repo: &str,
    ) -> AppResult<crate::version_control::domain::HookSnapshot> {
        Ok(self.snapshot.lock().unwrap().clone())
    }
    async fn read(&self, _repo: &str, file_name: &str, limit: usize) -> AppResult<(String, bool)> {
        let content = self.contents.get(file_name).cloned().unwrap_or_default();
        let truncated = content.len() > limit;
        Ok((content.chars().take(limit).collect(), truncated))
    }
    async fn rename(&self, _repo: &str, from: &str, to: &str) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("rename:{from}->{to}"));
        for f in self.snapshot.lock().unwrap().files.iter_mut() {
            if f.file_name == from {
                f.file_name = to.to_string();
            }
        }
        Ok(())
    }
    async fn run(
        &self,
        _repo: &str,
        name: &str,
        message: Option<&str>,
        via_git: bool,
    ) -> AppResult<arka_contract::HookRunDto> {
        self.calls.lock().unwrap().push(format!(
            "run:{name}:{}:{}",
            message.unwrap_or("-"),
            if via_git { "git" } else { "direct" }
        ));
        Ok(arka_contract::HookRunDto {
            hook: name.to_string(),
            exit_code: self.exit_code,
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: 1,
            via_git,
            at: String::new(),
        })
    }
    async fn install(&self, _repo: &str, name: &str, content: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("install:{name}"));
        self.snapshot
            .lock()
            .unwrap()
            .files
            .push(crate::version_control::domain::HookFile {
                file_name: name.to_string(),
                path: format!("/r/.git/hooks/{name}"),
                executable: true,
                head: content.chars().take(200).collect(),
            });
        Ok(())
    }
}

/// F-31: verificación de firmas en memoria. Registra cada «proceso» lanzado.
#[derive(Default)]
pub struct FakeSignatures {
    pub token: Mutex<String>,
    /// Salida de `signature_log` por hash (una línea con `SIGNATURE_LOG_FORMAT`).
    pub log: HashMap<String, String>,
    pub verify: HashMap<String, String>,
    pub tags: Vec<super::ports::AnnotatedTag>,
    pub gpg: Option<String>,
    pub allowed: Option<(String, String)>,
    pub calls: Mutex<Vec<String>>,
    pub envs: Mutex<Vec<super::ports::SignatureEnv>>,
}

impl FakeSignatures {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, call: String, env: &super::ports::SignatureEnv) {
        self.calls.lock().unwrap().push(call);
        self.envs.lock().unwrap().push(env.clone());
    }
}

#[async_trait]
impl super::ports::SignatureGateway for FakeSignatures {
    async fn trust_token(&self, _repo: Option<&str>, _env: &super::ports::SignatureEnv) -> String {
        self.token.lock().unwrap().clone()
    }
    async fn signature_log(
        &self,
        _repo: &str,
        hashes: &[String],
        env: &super::ports::SignatureEnv,
    ) -> AppResult<String> {
        self.record(format!("log:{}", hashes.join(",")), env);
        Ok(hashes
            .iter()
            .filter_map(|h| self.log.get(h).cloned())
            .collect::<Vec<_>>()
            .join("\n"))
    }
    async fn verify_commit(
        &self,
        _repo: &str,
        hash: &str,
        env: &super::ports::SignatureEnv,
    ) -> AppResult<String> {
        self.record(format!("verify-commit:{hash}"), env);
        Ok(self.verify.get(hash).cloned().unwrap_or_default())
    }
    async fn annotated_tags(&self, _repo: &str) -> AppResult<Vec<super::ports::AnnotatedTag>> {
        Ok(self.tags.clone())
    }
    async fn verify_tag(
        &self,
        _repo: &str,
        name: &str,
        env: &super::ports::SignatureEnv,
    ) -> AppResult<String> {
        self.record(format!("verify-tag:{name}"), env);
        Ok(self.verify.get(name).cloned().unwrap_or_default())
    }
    async fn gpg_keys(&self, _env: &super::ports::SignatureEnv) -> Option<String> {
        self.gpg.clone()
    }
    async fn gnupg_home(&self, env: &super::ports::SignatureEnv) -> Option<String> {
        env.gnupg_home
            .clone()
            .or_else(|| Some("/home/ana/.gnupg".into()))
    }
    async fn allowed_signers(&self, _repo: Option<&str>) -> Option<(String, String)> {
        self.allowed.clone()
    }
}

/// F-30: comparación de refs en memoria.
#[derive(Default)]
pub struct FakeCompare {
    /// Ref → hash; las que no están fallan con `compare.unknown-ref`.
    pub refs: HashMap<String, String>,
    pub counts: String,
    pub merge_base: String,
    pub log: String,
    pub files: Vec<arka_contract::CommitFileDto>,
    pub base_paths: Vec<String>,
    pub diff: String,
    /// F-33.7: diff por `"<from>..<to>:<ruta>"`; si no está, `diff`.
    pub diffs: HashMap<String, String>,
    /// F-33.7: commits que «no existen» en local (`file_diff` falla).
    pub missing: Vec<String>,
    pub calls: Mutex<Vec<String>>,
    /// `file_diff` en curso y el máximo simultáneo observado (para comprobar el paralelismo).
    pub diffs_in_flight: std::sync::atomic::AtomicUsize,
    pub max_diffs_in_flight: std::sync::atomic::AtomicUsize,
}

impl FakeCompare {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    pub fn max_diffs_in_flight(&self) -> usize {
        self.max_diffs_in_flight
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait]
impl super::ports::RefCompareGateway for FakeCompare {
    async fn resolve(&self, _repo: &str, reference: &str) -> AppResult<String> {
        match self.refs.get(reference) {
            Some(hash) => Ok(hash.clone()),
            None => fail("compare.unknown-ref", format!("No existe {reference}")),
        }
    }
    async fn left_right_count(&self, _repo: &str, base: &str, compared: &str) -> AppResult<String> {
        self.record(format!("count:{base}...{compared}"));
        Ok(self.counts.clone())
    }
    async fn merge_base(&self, _repo: &str, base: &str, compared: &str) -> AppResult<String> {
        self.record(format!("merge-base:{base} {compared}"));
        Ok(self.merge_base.clone())
    }
    async fn exclusive_log(
        &self,
        _repo: &str,
        base: &str,
        compared: &str,
        limit: usize,
    ) -> AppResult<String> {
        self.record(format!("log:{base}...{compared}:{limit}"));
        Ok(self.log.clone())
    }
    async fn changed_files(
        &self,
        _repo: &str,
        from: &str,
        to: &str,
    ) -> AppResult<Vec<arka_contract::CommitFileDto>> {
        self.record(format!("files:{from}..{to}"));
        Ok(self.files.clone())
    }
    async fn changed_paths(&self, _repo: &str, from: &str, to: &str) -> AppResult<Vec<String>> {
        self.record(format!("paths:{from}..{to}"));
        Ok(self.base_paths.clone())
    }
    async fn file_diff(&self, _repo: &str, from: &str, to: &str, path: &str) -> AppResult<String> {
        use std::sync::atomic::Ordering::SeqCst;
        let now = self.diffs_in_flight.fetch_add(1, SeqCst) + 1;
        self.max_diffs_in_flight.fetch_max(now, SeqCst);
        // Cede una vez el control, como haría un proceso git real.
        let mut yielded = false;
        std::future::poll_fn(|cx| {
            if yielded {
                std::task::Poll::Ready(())
            } else {
                yielded = true;
                cx.waker().wake_by_ref();
                std::task::Poll::Pending
            }
        })
        .await;
        self.diffs_in_flight.fetch_sub(1, SeqCst);
        let key = format!("{from}..{to}:{path}");
        self.record(format!("diff:{key}"));
        if self.missing.iter().any(|m| m == from || m == to) {
            return fail("git.unknown-revision", format!("No existe {from}"));
        }
        Ok(self
            .diffs
            .get(&key)
            .cloned()
            .unwrap_or_else(|| self.diff.clone()))
    }
}

/// F-35: bisect en memoria (los comandos se registran; el log se escribe en la prueba).
#[derive(Default)]
pub struct FakeBisect {
    /// Ref → hash; las que no están fallan con `bisect.unknown-ref`.
    pub refs: HashMap<String, String>,
    /// Pares `(ancestro, descendiente)` válidos.
    pub ancestry: Vec<(String, String)>,
    pub count: u32,
    pub log: Mutex<Option<String>>,
    pub original_head: Option<String>,
    pub commits: HashMap<String, String>,
    pub range: String,
    pub calls: Mutex<Vec<String>>,
}

impl FakeBisect {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait]
impl super::ports::BisectGateway for FakeBisect {
    async fn resolve(&self, _repo: &str, reference: &str) -> AppResult<String> {
        match self.refs.get(reference) {
            Some(hash) => Ok(hash.clone()),
            None => fail("bisect.unknown-ref", format!("No existe {reference}")),
        }
    }
    async fn is_ancestor(&self, _repo: &str, ancestor: &str, descendant: &str) -> AppResult<bool> {
        Ok(self
            .ancestry
            .iter()
            .any(|(a, d)| a == ancestor && d == descendant))
    }
    async fn count_range(&self, _repo: &str, good: &str, bad: &str) -> AppResult<u32> {
        self.record(format!("count:{good}..{bad}"));
        Ok(self.count)
    }
    async fn log(&self, _repo: &str) -> AppResult<Option<String>> {
        Ok(self.log.lock().unwrap().clone())
    }
    async fn original_head(&self, _repo: &str) -> AppResult<Option<String>> {
        Ok(self.original_head.clone())
    }
    async fn describe(&self, _repo: &str, rev: &str) -> AppResult<String> {
        Ok(self.commits.get(rev).cloned().unwrap_or_default())
    }
    async fn range(&self, _repo: &str, bad: &str, good: &[String]) -> AppResult<String> {
        self.record(format!("range:{bad}^{}", good.join(",")));
        Ok(self.range.clone())
    }
    async fn start(&self, _repo: &str, bad: &str, good: &str) -> AppResult<()> {
        self.record(format!("start:{bad} {good}"));
        *self.log.lock().unwrap() = Some(String::new());
        Ok(())
    }
    async fn mark(&self, _repo: &str, verdict: arka_contract::BisectVerdictDto) -> AppResult<()> {
        self.record(format!("mark:{verdict:?}"));
        Ok(())
    }
    async fn reset(&self, _repo: &str) -> AppResult<()> {
        self.record("reset".into());
        *self.log.lock().unwrap() = None;
        Ok(())
    }
}

/// F-38.1: archivado en memoria (registra el plan y el commit pedidos).
#[derive(Default)]
pub struct FakeArchive {
    /// Ref → hash; las que no están fallan con `archive.unknown-ref`.
    pub refs: HashMap<String, String>,
    /// Rutas que «ya existen».
    pub existing: Vec<String>,
    pub size: u64,
    pub error: Option<DomainError>,
    pub calls: Mutex<Vec<(crate::version_control::domain::ArchivePlan, String)>>,
}

#[async_trait]
impl super::ports::ArchiveGateway for FakeArchive {
    async fn resolve(&self, _repo: &str, reference: &str) -> AppResult<String> {
        match self.refs.get(reference) {
            Some(h) => Ok(h.clone()),
            None => fail("archive.unknown-ref", format!("No existe {reference}")),
        }
    }
    async fn exists(&self, path: &str) -> bool {
        self.existing.iter().any(|p| p == path)
    }
    async fn archive(
        &self,
        _repo: &str,
        plan: &crate::version_control::domain::ArchivePlan,
        commit: &str,
        _progress: Option<Progress>,
    ) -> AppResult<u64> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.calls
            .lock()
            .unwrap()
            .push((plan.clone(), commit.to_string()));
        Ok(self.size)
    }
}

/// F-38.2–F-38.5: notas en memoria (hash → texto) y log simulado.
#[derive(Default)]
pub struct FakeNotes {
    pub notes: Mutex<HashMap<String, String>>,
    /// Salida del log que devuelve `log`.
    pub log_out: String,
    pub calls: Mutex<Vec<String>>,
}

impl FakeNotes {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    pub fn note(&self, hash: &str) -> Option<String> {
        self.notes.lock().unwrap().get(hash).cloned()
    }
}

#[async_trait]
impl super::ports::NotesGateway for FakeNotes {
    async fn show(&self, _repo: &str, hash: &str) -> AppResult<String> {
        Ok(self.note(hash).unwrap_or_default())
    }
    async fn set(&self, _repo: &str, hash: &str, text: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("set:{hash}"));
        self.notes
            .lock()
            .unwrap()
            .insert(hash.to_string(), text.to_string());
        Ok(())
    }
    async fn remove(&self, _repo: &str, hash: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("remove:{hash}"));
        self.notes.lock().unwrap().remove(hash);
        Ok(())
    }
    async fn list(&self, _repo: &str) -> AppResult<String> {
        let mut keys: Vec<String> = self.notes.lock().unwrap().keys().cloned().collect();
        keys.sort();
        Ok(keys
            .iter()
            .map(|h| format!("{} {h}\n", "0".repeat(40)))
            .collect())
    }
    async fn log(&self, _repo: &str, hashes: &[String]) -> AppResult<String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("log:{}", hashes.len()));
        Ok(self.log_out.clone())
    }
    async fn push(&self, _repo: &str, remote: &str, _progress: Option<Progress>) -> AppResult<()> {
        self.calls.lock().unwrap().push(format!("push:{remote}"));
        Ok(())
    }
}

/// F-36: parches en memoria.
#[derive(Default)]
pub struct FakePatches {
    pub log: String,
    pub files: HashMap<String, String>,
    pub check: Option<String>,
    pub am: super::ports::OperationOutcome,
    pub calls: Mutex<Vec<String>>,
}

impl FakePatches {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn record(&self, c: String) {
        self.calls.lock().unwrap().push(c);
    }
}

#[async_trait]
impl super::ports::PatchFileGateway for FakePatches {
    async fn export_log(&self, _repo: &str, revs: &[String]) -> AppResult<String> {
        self.record(format!("log:{}", revs.join(" ")));
        Ok(self.log.clone())
    }
    async fn export_single(&self, _repo: &str, revs: &[String], path: &str) -> AppResult<()> {
        self.record(format!("single:{}:{path}", revs.join(" ")));
        Ok(())
    }
    async fn export_series(
        &self,
        _repo: &str,
        revs: &[String],
        dir: &str,
    ) -> AppResult<Vec<String>> {
        self.record(format!("series:{}:{dir}", revs.join(" ")));
        Ok(vec![format!("{dir}/0001-x.patch")])
    }
    async fn read_file(&self, path: &str) -> AppResult<String> {
        self.record(format!("read:{path}"));
        match self.files.get(path) {
            Some(c) => Ok(c.clone()),
            None => fail("patch.read", "no existe"),
        }
    }
    async fn check(&self, _repo: &str, patch: &str) -> AppResult<Option<String>> {
        self.record(format!("check:{}", patch.len()));
        Ok(self.check.clone())
    }
    async fn am(&self, _repo: &str, _patch: &str) -> AppResult<super::ports::OperationOutcome> {
        self.record("am".into());
        Ok(self.am.clone())
    }
    async fn apply(&self, _repo: &str, _patch: &str) -> AppResult<()> {
        self.record("apply".into());
        Ok(())
    }
}

/// F-40: worktree sparse en memoria. Las acciones se registran en `calls` y actualizan el estado.
#[derive(Default)]
pub struct FakeSparse {
    pub state: Mutex<crate::version_control::domain::SparseState>,
    pub top_level: Vec<String>,
    pub dirty: Vec<String>,
    pub calls: Mutex<Vec<String>>,
}

impl FakeSparse {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn log(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait]
impl super::ports::SparseGateway for FakeSparse {
    async fn state(&self, _repo: &str) -> AppResult<crate::version_control::domain::SparseState> {
        Ok(self.state.lock().unwrap().clone())
    }
    async fn top_level_dirs(&self, _repo: &str) -> AppResult<Vec<String>> {
        Ok(self.top_level.clone())
    }
    async fn dirty_paths(&self, _repo: &str) -> AppResult<Vec<String>> {
        Ok(self.dirty.clone())
    }
    async fn set(&self, _repo: &str, dirs: &[String]) -> AppResult<()> {
        self.log(format!("set:{}", dirs.join(",")));
        let mut s = self.state.lock().unwrap();
        s.sparse = true;
        s.cone = true;
        s.paths = dirs.to_vec();
        Ok(())
    }
    async fn add(&self, _repo: &str, dirs: &[String]) -> AppResult<()> {
        self.log(format!("add:{}", dirs.join(",")));
        self.state
            .lock()
            .unwrap()
            .paths
            .extend(dirs.iter().cloned());
        Ok(())
    }
    async fn disable(&self, _repo: &str) -> AppResult<()> {
        self.log("disable".into());
        let mut s = self.state.lock().unwrap();
        s.sparse = false;
        s.paths.clear();
        Ok(())
    }
}
