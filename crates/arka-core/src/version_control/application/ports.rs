//! Puertos de `version-control` (los implementa `arka-infra`).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use arka_contract::{
    AuthorDto, BranchesDto, CommitDetailDto, FileChangeDto, HashDto, HistoryFilterDto,
    MergeCommitDto, RebaseCommitDto, RemoteDto, RepoOperation,
};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx, Progress};
use crate::version_control::domain::{
    BlameReport, FileHistoryEntry, FsckReport, MaintenanceStatus, OperationStep, RepositorySize,
    StaleRemoteBranch, StashEntry, TagEntry, Worktree, WorktreePathState,
};

/// Entrada cruda de `git log` (antes de calcular carriles).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub hash: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601
    pub date: String,
    /// Decoración `%D` de git, p. ej. `HEAD -> main, origin/main, tag: v1.0`
    pub decoration: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoStatus {
    pub branch: Option<String>,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<FileChangeDto>,
    pub operation: Option<RepoOperation>,
    /// F-26.1: entradas que son submódulos con cambios.
    pub submodules: Vec<arka_contract::SubmoduleChangeDto>,
}

/// Fecha de commit ya en la zona horaria local (`AAAA-MM-DD`) con su autor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDate {
    pub date: String,
    pub author_name: String,
    pub author_email: String,
}

#[async_trait]
pub trait CommitHistoryReader: Send + Sync {
    /// Commits en orden topológico (hijo antes que padre) aplicando el filtro, como máximo `limit`.
    async fn log(
        &self,
        repo: &str,
        filter: &HistoryFilterDto,
        limit: u32,
    ) -> AppResult<Vec<LogEntry>>;
    /// Página del historial: omite los primeros `skip` commits y devuelve como máximo `limit`.
    ///
    /// Los adaptadores pueden implementarlo con `git log --skip` para no volver a parsear el
    /// prefijo ya cargado (F-02.1, fluidez con 50 000 commits). Por defecto reutiliza `log` y
    /// recorta, de modo que los dobles de prueba no necesitan cambios.
    async fn log_page(
        &self,
        repo: &str,
        filter: &HistoryFilterDto,
        skip: u32,
        limit: u32,
    ) -> AppResult<Vec<LogEntry>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut entries = self.log(repo, filter, skip.saturating_add(limit)).await?;
        let start = (skip as usize).min(entries.len());
        Ok(entries.split_off(start))
    }
    /// Hashes del rango (`a..b`); vacío si el rango no se puede resolver (p. ej. sin upstream).
    async fn rev_list(&self, repo: &str, range: &str) -> AppResult<Vec<String>>;
    async fn commit_detail(&self, repo: &str, hash: &str) -> AppResult<CommitDetailDto>;
    async fn commit_file_diff(&self, repo: &str, hash: &str, path: &str) -> AppResult<String>;
    /// #94: detalle calculado contra un padre concreto (merges). Por defecto reutiliza
    /// `commit_detail`, de modo que los dobles de prueba no necesitan cambiar.
    async fn commit_detail_at(
        &self,
        repo: &str,
        hash: &str,
        parent: Option<&str>,
    ) -> AppResult<CommitDetailDto> {
        let _ = parent;
        self.commit_detail(repo, hash).await
    }
    /// #94: diff de un archivo contra un padre concreto (merges).
    async fn commit_file_diff_at(
        &self,
        repo: &str,
        hash: &str,
        path: &str,
        parent: Option<&str>,
    ) -> AppResult<String> {
        let _ = parent;
        self.commit_file_diff(repo, hash, path).await
    }
    async fn authors(&self, repo: &str) -> AppResult<Vec<AuthorDto>>;
    async fn commit_dates(
        &self,
        repo: &str,
        author: Option<&str>,
        since: &str,
    ) -> AppResult<Vec<CommitDate>>;
    async fn remote_names(&self, repo: &str) -> AppResult<Vec<String>>;
}

/// F-11: historial de un archivo con renombrados y blame línea a línea.
#[async_trait]
pub trait FileHistoryReader: Send + Sync {
    /// Commits que tocaron `path` (siguiendo renombrados), como máximo `limit`.
    async fn file_history(
        &self,
        repo: &str,
        path: &str,
        limit: u32,
    ) -> AppResult<Vec<FileHistoryEntry>>;
    /// Autores y líneas del archivo en el árbol de trabajo/HEAD.
    async fn blame(&self, repo: &str, path: &str) -> AppResult<BlameReport>;
}

/// F-04: lecturas del árbol de trabajo (estado y diffs).
///
/// Separado de [`WorkingTreeWriter`] (ISP, auditoría #417): las queries solo reciben este
/// puerto y no pueden preparar, descartar ni commitear cambios.
#[async_trait]
pub trait WorkingTreeReader: Send + Sync {
    async fn status(&self, repo: &str) -> AppResult<RepoStatus>;
    async fn diff(&self, repo: &str, path: &str, staged: bool) -> AppResult<String>;
    async fn staged_diff(&self, repo: &str) -> AppResult<String>;
    async fn unstaged_diff(&self, repo: &str) -> AppResult<String>;
}

/// F-04: operaciones que modifican el índice, el árbol de trabajo o crean commits.
#[async_trait]
pub trait WorkingTreeWriter: Send + Sync {
    async fn stage(&self, repo: &str, paths: &[String]) -> AppResult<()>;
    async fn unstage(&self, repo: &str, paths: &[String]) -> AppResult<()>;
    async fn discard(&self, repo: &str, paths: &[String]) -> AppResult<()>;
    /// `no_verify` (#362) salta los hooks `pre-commit` y `commit-msg`.
    async fn commit(
        &self,
        repo: &str,
        message: &str,
        amend: bool,
        no_verify: bool,
    ) -> AppResult<HashDto>;
    async fn stash(
        &self,
        repo: &str,
        message: Option<&str>,
        include_untracked: bool,
    ) -> AppResult<()>;
    async fn stash_pop(&self, repo: &str) -> AppResult<()>;
}

/// Vista combinada de lectura y escritura del árbol de trabajo (compatibilidad).
#[async_trait]
pub trait WorkingTreeGateway: WorkingTreeReader + WorkingTreeWriter {
    async fn status(&self, repo: &str) -> AppResult<RepoStatus> {
        WorkingTreeReader::status(self, repo).await
    }
    async fn diff(&self, repo: &str, path: &str, staged: bool) -> AppResult<String> {
        WorkingTreeReader::diff(self, repo, path, staged).await
    }
    async fn staged_diff(&self, repo: &str) -> AppResult<String> {
        WorkingTreeReader::staged_diff(self, repo).await
    }
    async fn unstaged_diff(&self, repo: &str) -> AppResult<String> {
        WorkingTreeReader::unstaged_diff(self, repo).await
    }
    async fn stage(&self, repo: &str, paths: &[String]) -> AppResult<()> {
        WorkingTreeWriter::stage(self, repo, paths).await
    }
    async fn unstage(&self, repo: &str, paths: &[String]) -> AppResult<()> {
        WorkingTreeWriter::unstage(self, repo, paths).await
    }
    async fn discard(&self, repo: &str, paths: &[String]) -> AppResult<()> {
        WorkingTreeWriter::discard(self, repo, paths).await
    }
    async fn commit(
        &self,
        repo: &str,
        message: &str,
        amend: bool,
        no_verify: bool,
    ) -> AppResult<HashDto> {
        WorkingTreeWriter::commit(self, repo, message, amend, no_verify).await
    }
    async fn stash(
        &self,
        repo: &str,
        message: Option<&str>,
        include_untracked: bool,
    ) -> AppResult<()> {
        WorkingTreeWriter::stash(self, repo, message, include_untracked).await
    }
    async fn stash_pop(&self, repo: &str) -> AppResult<()> {
        WorkingTreeWriter::stash_pop(self, repo).await
    }
}

impl<T: WorkingTreeReader + WorkingTreeWriter + ?Sized> WorkingTreeGateway for T {}

/// F-09: lecturas de la pila de stashes.
#[async_trait]
pub trait StashReader: Send + Sync {
    async fn list(&self, repo: &str) -> AppResult<Vec<StashEntry>>;
    /// Diff del stash contra su commit base.
    async fn diff(&self, repo: &str, index: u32) -> AppResult<String>;
}

/// F-09: operaciones que aplican o eliminan stashes.
#[async_trait]
pub trait StashWriter: Send + Sync {
    /// Aplica sin borrar; los conflictos quedan en el árbol de trabajo.
    async fn apply(&self, repo: &str, index: u32) -> AppResult<OperationOutcome>;
    /// Aplica y borra; si hay conflictos, conserva el stash.
    async fn pop(&self, repo: &str, index: u32) -> AppResult<OperationOutcome>;
    async fn discard(&self, repo: &str, index: u32) -> AppResult<()>;
}

/// Vista combinada de lectura y escritura de stashes (compatibilidad).
#[async_trait]
pub trait StashGateway: StashReader + StashWriter {
    async fn list(&self, repo: &str) -> AppResult<Vec<StashEntry>> {
        StashReader::list(self, repo).await
    }
    async fn diff(&self, repo: &str, index: u32) -> AppResult<String> {
        StashReader::diff(self, repo, index).await
    }
    async fn apply(&self, repo: &str, index: u32) -> AppResult<OperationOutcome> {
        StashWriter::apply(self, repo, index).await
    }
    async fn pop(&self, repo: &str, index: u32) -> AppResult<OperationOutcome> {
        StashWriter::pop(self, repo, index).await
    }
    async fn discard(&self, repo: &str, index: u32) -> AppResult<()> {
        StashWriter::discard(self, repo, index).await
    }
}

impl<T: StashReader + StashWriter + ?Sized> StashGateway for T {}

/// Resultado del push de un tag (F-10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagPushResult {
    pub name: String,
    pub ok: bool,
    pub message: Option<String>,
}

/// F-10: lecturas de etiquetas locales y su publicación.
#[async_trait]
pub trait TagReader: Send + Sync {
    async fn list(&self, repo: &str) -> AppResult<Vec<TagEntry>>;
    async fn published_names(&self, repo: &str) -> AppResult<Vec<String>>;
}

/// F-10: creación, borrado y publicación de etiquetas.
#[async_trait]
pub trait TagWriter: Send + Sync {
    /// `message: None` crea un tag ligero; con mensaje, uno anotado.
    async fn create(
        &self,
        repo: &str,
        name: &str,
        target: &str,
        message: Option<&str>,
    ) -> AppResult<()>;
    /// `remote: true` borra además la referencia en el remoto.
    async fn delete(&self, repo: &str, name: &str, remote: bool) -> AppResult<()>;
    /// Publica los tags indicados y devuelve el resultado de cada uno.
    async fn push(
        &self,
        repo: &str,
        names: &[String],
        progress: Option<Progress>,
    ) -> AppResult<Vec<TagPushResult>>;
}

/// Vista combinada de lectura y escritura de etiquetas (compatibilidad).
#[async_trait]
pub trait TagGateway: TagReader + TagWriter {
    async fn list(&self, repo: &str) -> AppResult<Vec<TagEntry>> {
        TagReader::list(self, repo).await
    }
    async fn published_names(&self, repo: &str) -> AppResult<Vec<String>> {
        TagReader::published_names(self, repo).await
    }
    async fn create(
        &self,
        repo: &str,
        name: &str,
        target: &str,
        message: Option<&str>,
    ) -> AppResult<()> {
        TagWriter::create(self, repo, name, target, message).await
    }
    async fn delete(&self, repo: &str, name: &str, remote: bool) -> AppResult<()> {
        TagWriter::delete(self, repo, name, remote).await
    }
    async fn push(
        &self,
        repo: &str,
        names: &[String],
        progress: Option<Progress>,
    ) -> AppResult<Vec<TagPushResult>> {
        TagWriter::push(self, repo, names, progress).await
    }
}

impl<T: TagReader + TagWriter + ?Sized> TagGateway for T {}

/// Destino de un patch parcial construido por el dominio (F-04.2/F-04.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchApplication {
    /// `git apply --cached`: índice, sin tocar el árbol de trabajo.
    Stage,
    /// `git apply --cached`: revierte líneas del índice sin tocar el árbol de trabajo.
    Unstage,
    /// `git apply`: descarta líneas del árbol de trabajo sin tocar el índice.
    Discard,
}

/// Aplica un patch unificado ya validado por el dominio. La UI nunca envía el patch crudo.
#[async_trait]
pub trait PatchGateway: Send + Sync {
    async fn apply(&self, repo: &str, patch: &str, application: PatchApplication) -> AppResult<()>;
}

/// F-05: lecturas de ramas, tags y remotos visibles desde el repositorio.
#[async_trait]
pub trait BranchReader: Send + Sync {
    async fn list(&self, repo: &str) -> AppResult<BranchesDto>;
}

/// F-05: creación, cambio y borrado de ramas.
#[async_trait]
pub trait BranchWriter: Send + Sync {
    async fn checkout(&self, repo: &str, reference: &str) -> AppResult<()>;
    async fn create(&self, repo: &str, name: &str, from: &str, checkout: bool) -> AppResult<()>;
    async fn delete(&self, repo: &str, name: &str, force: bool) -> AppResult<()>;
}

/// Vista combinada de lectura y escritura de ramas (compatibilidad).
#[async_trait]
pub trait BranchGateway: BranchReader + BranchWriter {
    async fn list(&self, repo: &str) -> AppResult<BranchesDto> {
        BranchReader::list(self, repo).await
    }
    async fn checkout(&self, repo: &str, reference: &str) -> AppResult<()> {
        BranchWriter::checkout(self, repo, reference).await
    }
    async fn create(&self, repo: &str, name: &str, from: &str, checkout: bool) -> AppResult<()> {
        BranchWriter::create(self, repo, name, from, checkout).await
    }
    async fn delete(&self, repo: &str, name: &str, force: bool) -> AppResult<()> {
        BranchWriter::delete(self, repo, name, force).await
    }
}

impl<T: BranchReader + BranchWriter + ?Sized> BranchGateway for T {}

/// Commit del remoto que se perdería al forzar (F-08).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostCommit {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    pub date: String,
}

/// Estado del remoto antes de un force push con lease (F-08).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForcePushPreview {
    pub remote: String,
    pub branch: String,
    pub remote_ref: String,
    pub local_hash: String,
    pub remote_hash: Option<String>,
    pub fast_forward: bool,
    pub lost_commits: Vec<LostCommit>,
}

/// F-08: lecturas de remotos configurados y previsualización de force push.
#[async_trait]
pub trait RemoteReader: Send + Sync {
    /// Remotos configurados con sus URLs de fetch y push.
    async fn list(&self, repo: &str) -> AppResult<Vec<RemoteDto>>;
    /// Compara la rama local con la rama remota real (`ls-remote`) para enseñar qué se perdería.
    async fn force_push_preview(
        &self,
        repo: &str,
        remote: Option<&str>,
        branch: Option<&str>,
    ) -> AppResult<ForcePushPreview>;
}

/// F-08: operaciones que sincronizan o modifican remotos.
#[async_trait]
pub trait RemoteWriter: Send + Sync {
    /// F-08: `fetch --all --prune`. Con `unattended` (F-08.1, fetch automático) nunca se piden
    /// credenciales de forma interactiva y el proceso tiene tiempo límite.
    async fn fetch(
        &self,
        repo: &str,
        unattended: bool,
        progress: Option<Progress>,
    ) -> AppResult<()>;
    async fn pull(
        &self,
        repo: &str,
        rebase: bool,
        ff_only: bool,
        progress: Option<Progress>,
    ) -> AppResult<()>;
    async fn push(
        &self,
        repo: &str,
        set_upstream: bool,
        progress: Option<Progress>,
    ) -> AppResult<()>;
    async fn add(&self, repo: &str, name: &str, url: &str, push_url: Option<&str>)
    -> AppResult<()>;
    async fn rename(&self, repo: &str, from: &str, to: &str) -> AppResult<()>;
    async fn set_url(
        &self,
        repo: &str,
        name: &str,
        fetch_url: &str,
        push_url: Option<&str>,
    ) -> AppResult<()>;
    async fn remove(&self, repo: &str, name: &str) -> AppResult<()>;
    /// `git push --force-with-lease=<ref>[:<hash esperado>] <remote> <branch>`.
    async fn force_push(
        &self,
        repo: &str,
        remote: &str,
        branch: &str,
        expected_remote: Option<&str>,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()>;
}

/// Vista combinada de lectura y escritura de remotos (compatibilidad).
#[async_trait]
pub trait RemoteGateway: RemoteReader + RemoteWriter {
    async fn list(&self, repo: &str) -> AppResult<Vec<RemoteDto>> {
        RemoteReader::list(self, repo).await
    }
    async fn force_push_preview(
        &self,
        repo: &str,
        remote: Option<&str>,
        branch: Option<&str>,
    ) -> AppResult<ForcePushPreview> {
        RemoteReader::force_push_preview(self, repo, remote, branch).await
    }
    async fn fetch(
        &self,
        repo: &str,
        unattended: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        RemoteWriter::fetch(self, repo, unattended, progress).await
    }
    async fn pull(
        &self,
        repo: &str,
        rebase: bool,
        ff_only: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        RemoteWriter::pull(self, repo, rebase, ff_only, progress).await
    }
    async fn push(
        &self,
        repo: &str,
        set_upstream: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        RemoteWriter::push(self, repo, set_upstream, progress).await
    }
    async fn add(
        &self,
        repo: &str,
        name: &str,
        url: &str,
        push_url: Option<&str>,
    ) -> AppResult<()> {
        RemoteWriter::add(self, repo, name, url, push_url).await
    }
    async fn rename(&self, repo: &str, from: &str, to: &str) -> AppResult<()> {
        RemoteWriter::rename(self, repo, from, to).await
    }
    async fn set_url(
        &self,
        repo: &str,
        name: &str,
        fetch_url: &str,
        push_url: Option<&str>,
    ) -> AppResult<()> {
        RemoteWriter::set_url(self, repo, name, fetch_url, push_url).await
    }
    async fn remove(&self, repo: &str, name: &str) -> AppResult<()> {
        RemoteWriter::remove(self, repo, name).await
    }
    async fn force_push(
        &self,
        repo: &str,
        remote: &str,
        branch: &str,
        expected_remote: Option<&str>,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        RemoteWriter::force_push(
            self,
            repo,
            remote,
            branch,
            expected_remote,
            progress,
            cancel,
        )
        .await
    }
}

impl<T: RemoteReader + RemoteWriter + ?Sized> RemoteGateway for T {}

/// F-16: lecturas de worktrees y estado de sus carpetas.
#[async_trait]
pub trait WorktreeReader: Send + Sync {
    /// Worktrees del repositorio en el orden de `git worktree list`.
    async fn list(&self, repo: &str) -> AppResult<Vec<Worktree>>;
    /// Si la carpeta no existe, está vacía o ya tiene contenido.
    async fn path_state(&self, path: &str) -> AppResult<WorktreePathState>;
    /// Nombres cortos de las ramas ya mergeadas en HEAD, en una sola llamada a git.
    async fn merged_branches(&self, repo: &str) -> AppResult<Vec<String>>;
    /// Si la rama ya está mergeada en HEAD. Para varias ramas, [`Self::merged_branches`].
    async fn is_branch_merged(&self, repo: &str, branch: &str) -> AppResult<bool> {
        Ok(self
            .merged_branches(repo)
            .await?
            .iter()
            .any(|b| b == branch))
    }
}

/// F-16: creación, borrado, bloqueo y poda de worktrees.
#[async_trait]
pub trait WorktreeWriter: Send + Sync {
    /// `git worktree add [-b nueva] <ruta> <ref>`.
    async fn add(
        &self,
        repo: &str,
        path: &str,
        reference: &str,
        new_branch: Option<&str>,
    ) -> AppResult<()>;
    async fn remove(&self, repo: &str, path: &str, force: bool) -> AppResult<()>;
    async fn lock(&self, repo: &str, path: &str, reason: Option<&str>) -> AppResult<()>;
    async fn unlock(&self, repo: &str, path: &str) -> AppResult<()>;
    async fn prune(&self, repo: &str) -> AppResult<()>;
}

/// Vista combinada de lectura y escritura de worktrees (compatibilidad).
#[async_trait]
pub trait WorktreeGateway: WorktreeReader + WorktreeWriter {
    async fn list(&self, repo: &str) -> AppResult<Vec<Worktree>> {
        WorktreeReader::list(self, repo).await
    }
    async fn path_state(&self, path: &str) -> AppResult<WorktreePathState> {
        WorktreeReader::path_state(self, path).await
    }
    async fn is_branch_merged(&self, repo: &str, branch: &str) -> AppResult<bool> {
        WorktreeReader::is_branch_merged(self, repo, branch).await
    }
    async fn add(
        &self,
        repo: &str,
        path: &str,
        reference: &str,
        new_branch: Option<&str>,
    ) -> AppResult<()> {
        WorktreeWriter::add(self, repo, path, reference, new_branch).await
    }
    async fn remove(&self, repo: &str, path: &str, force: bool) -> AppResult<()> {
        WorktreeWriter::remove(self, repo, path, force).await
    }
    async fn lock(&self, repo: &str, path: &str, reason: Option<&str>) -> AppResult<()> {
        WorktreeWriter::lock(self, repo, path, reason).await
    }
    async fn unlock(&self, repo: &str, path: &str) -> AppResult<()> {
        WorktreeWriter::unlock(self, repo, path).await
    }
    async fn prune(&self, repo: &str) -> AppResult<()> {
        WorktreeWriter::prune(self, repo).await
    }
}

impl<T: WorktreeReader + WorktreeWriter + ?Sized> WorktreeGateway for T {}

/// Señal cooperativa de cancelación compartida con el `Ctx` del mensaje.
pub type CancelToken = Arc<AtomicBool>;

/// Previsualización de un merge (F-06).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergePreviewData {
    pub commits: Vec<MergeCommitDto>,
    pub conflicted_files: Vec<String>,
    pub fast_forward: bool,
    pub already_up_to_date: bool,
}

/// Resultado de una operación que puede quedar a medias por conflictos (F-06).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OperationOutcome {
    pub operation: Option<RepoOperation>,
    pub in_progress: bool,
    pub conflicted_files: Vec<String>,
    pub message: String,
}

/// Tres versiones de un archivo en conflicto (F-07.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConflictVersions {
    pub base: Option<String>,
    pub ours: String,
    pub theirs: String,
    pub ours_label: String,
    pub theirs_label: String,
    /// Mensajes de los commits implicados en la operación en curso.
    pub commit_messages: Vec<String>,
}

/// Lectura/escritura de archivos en conflicto y `git add` para marcarlos resueltos (F-07).
#[async_trait]
pub trait ConflictGateway: Send + Sync {
    async fn read(&self, repo: &str, path: &str) -> AppResult<String>;
    async fn write(&self, repo: &str, path: &str, content: &str) -> AppResult<()>;
    /// `git show :1:path` (base), `:2:path` (ours) y `:3:path` (theirs).
    async fn versions(&self, repo: &str, path: &str) -> AppResult<ConflictVersions>;
    /// `git add -- <path>` cuando el archivo ya no tiene marcadores.
    async fn stage(&self, repo: &str, path: &str) -> AppResult<()>;
    /// F-07.6: diff unificado de `HEAD` al archivo del árbol de trabajo (`git diff HEAD -- path`).
    async fn result_diff(&self, repo: &str, path: &str) -> AppResult<String>;
}

/// F-07.6: operación detenida por conflictos tal como la deja git en `.git`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OperationContext {
    pub operation: Option<RepoOperation>,
    /// Rama actual o, en un rebase, la que se está reescribiendo.
    pub branch: Option<String>,
    /// Lado `HEAD` («ours»).
    pub ours: Option<String>,
    /// Lado que entra («theirs»): rama o commit.
    pub theirs: Option<String>,
    /// Asunto del commit que se aplica.
    pub commit_summary: Option<String>,
    pub step: Option<OperationStep>,
    /// Archivos que siguen sin fusionar (`git diff --diff-filter=U`).
    pub conflicted_files: Vec<String>,
}

impl OperationOutcome {
    pub fn done(message: impl Into<String>) -> Self {
        Self {
            operation: None,
            in_progress: false,
            conflicted_files: Vec::new(),
            message: message.into(),
        }
    }
}

/// F-06: lecturas de integración y de la operación en curso.
#[async_trait]
pub trait IntegrationReader: Send + Sync {
    async fn merge_preview(
        &self,
        repo: &str,
        source: &str,
        target: &str,
    ) -> AppResult<MergePreviewData>;

    async fn rebase_preview(&self, repo: &str, upstream: &str) -> AppResult<Vec<RebaseCommitDto>>;

    /// F-07.6: lados, rama, paso y archivos sin fusionar de la operación en curso.
    async fn operation_context(&self, repo: &str) -> AppResult<OperationContext>;
}

/// F-06: operaciones de integración de ramas: merge, rebase, cherry-pick, revert y reset.
#[async_trait]
pub trait IntegrationWriter: Send + Sync {
    async fn merge(
        &self,
        repo: &str,
        source: &str,
        target: &str,
        strategy: crate::version_control::domain::MergeStrategy,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome>;

    async fn rebase(
        &self,
        repo: &str,
        upstream: &str,
        plan: &crate::version_control::domain::RebasePlan,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome>;

    async fn cherry_pick(
        &self,
        repo: &str,
        hashes: &[String],
        no_commit: bool,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome>;

    async fn revert(
        &self,
        repo: &str,
        hashes: &[String],
        no_commit: bool,
        message: Option<&str>,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome>;

    async fn reset(
        &self,
        repo: &str,
        target: &str,
        kind: crate::version_control::domain::ResetKind,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome>;

    async fn continue_operation(&self, repo: &str) -> AppResult<OperationOutcome>;
    async fn abort_operation(&self, repo: &str) -> AppResult<OperationOutcome>;
    async fn skip_operation(&self, repo: &str) -> AppResult<OperationOutcome>;
}

/// Vista combinada de lectura y escritura de integración (compatibilidad).
#[async_trait]
pub trait IntegrationGateway: IntegrationReader + IntegrationWriter {
    async fn merge_preview(
        &self,
        repo: &str,
        source: &str,
        target: &str,
    ) -> AppResult<MergePreviewData> {
        IntegrationReader::merge_preview(self, repo, source, target).await
    }
    async fn rebase_preview(&self, repo: &str, upstream: &str) -> AppResult<Vec<RebaseCommitDto>> {
        IntegrationReader::rebase_preview(self, repo, upstream).await
    }
    async fn operation_context(&self, repo: &str) -> AppResult<OperationContext> {
        IntegrationReader::operation_context(self, repo).await
    }
    async fn merge(
        &self,
        repo: &str,
        source: &str,
        target: &str,
        strategy: crate::version_control::domain::MergeStrategy,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        IntegrationWriter::merge(self, repo, source, target, strategy, progress, cancel).await
    }
    async fn rebase(
        &self,
        repo: &str,
        upstream: &str,
        plan: &crate::version_control::domain::RebasePlan,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        IntegrationWriter::rebase(self, repo, upstream, plan, progress, cancel).await
    }
    async fn cherry_pick(
        &self,
        repo: &str,
        hashes: &[String],
        no_commit: bool,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        IntegrationWriter::cherry_pick(self, repo, hashes, no_commit, progress, cancel).await
    }
    async fn revert(
        &self,
        repo: &str,
        hashes: &[String],
        no_commit: bool,
        message: Option<&str>,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        IntegrationWriter::revert(self, repo, hashes, no_commit, message, progress, cancel).await
    }
    async fn reset(
        &self,
        repo: &str,
        target: &str,
        kind: crate::version_control::domain::ResetKind,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        IntegrationWriter::reset(self, repo, target, kind, progress, cancel).await
    }
    async fn continue_operation(&self, repo: &str) -> AppResult<OperationOutcome> {
        IntegrationWriter::continue_operation(self, repo).await
    }
    async fn abort_operation(&self, repo: &str) -> AppResult<OperationOutcome> {
        IntegrationWriter::abort_operation(self, repo).await
    }
    async fn skip_operation(&self, repo: &str) -> AppResult<OperationOutcome> {
        IntegrationWriter::skip_operation(self, repo).await
    }
}

impl<T: IntegrationReader + IntegrationWriter + ?Sized> IntegrationGateway for T {}

/// F-17.1–F-17.4: lecturas del almacén de objetos, salud, fsck y mantenimiento programado.
///
/// Separado de [`RepositoryMaintenanceWriter`] (ISP, auditoría #417): las queries solo
/// reciben este puerto y no pueden podar, optimizar ni cambiar la programación.
#[async_trait]
pub trait RepositoryMaintenanceReader: Send + Sync {
    /// Salida interpretada de `git count-objects -v`.
    async fn size(&self, repo: &str) -> AppResult<RepositorySize>;
    /// F-17.2: remotos configurados (`git remote`).
    async fn remotes(&self, repo: &str) -> AppResult<Vec<String>>;
    /// F-17.2: ramas que `git remote prune` eliminaría, sin tocar ninguna referencia.
    async fn stale_remote_branches(&self, repo: &str) -> AppResult<Vec<StaleRemoteBranch>>;
    /// F-17.3: `git fsck` interpretado; los hallazgos no se convierten en error de dominio.
    async fn fsck(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<FsckReport>;
    /// F-17.4: si git soporta `maintenance`, si el repo está registrado y sus tareas.
    async fn maintenance_status(&self, repo: &str) -> AppResult<MaintenanceStatus>;
}

/// F-17.1–F-17.4: operaciones que modifican el almacén, los remotos o la programación.
#[async_trait]
pub trait RepositoryMaintenanceWriter: Send + Sync {
    /// `git gc --prune=now` (con `--aggressive` si se pide), reportando progreso.
    async fn optimize(
        &self,
        repo: &str,
        aggressive: bool,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()>;
    /// F-17.2: `git remote prune <remoto>` con progreso y cancelación.
    async fn prune_remote(
        &self,
        repo: &str,
        remote: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()>;
    /// F-17.4: `git maintenance run` una vez, con progreso y cancelación.
    async fn maintenance_run(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()>;
    /// F-17.4: `git maintenance start` (registra y programa).
    async fn maintenance_start(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()>;
    /// F-17.4: `git maintenance stop` (desregistra y detiene).
    async fn maintenance_stop(&self, repo: &str) -> AppResult<()>;
    /// #329: borra un `index.lock` huérfano si no hay ningún git vivo en el repositorio.
    /// `true` si había lock y se borró; `git.lock-in-use` si hay un git en marcha.
    async fn clear_stale_lock(&self, repo: &str) -> AppResult<bool>;
}

/// F-25: cómo mueve HEAD el adaptador al restaurar o deshacer (nunca `--hard`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreMode {
    /// `git reset --soft`: conserva índice y árbol de trabajo.
    Soft,
    /// `git reset --mixed`: conserva el árbol de trabajo y vacía el índice.
    Mixed,
    /// `git reset --keep`: conserva los cambios locales y aborta si chocarían.
    Keep,
}

/// F-25: lectura de referencias, reflog y movimientos seguros de HEAD/ramas.
#[async_trait]
pub trait RefGateway: Send + Sync {
    /// Rama actual, hash de HEAD y, si se pide, el hash de `refs/heads/<tracked>`.
    async fn snapshot(
        &self,
        repo: &str,
        tracked: Option<&str>,
    ) -> AppResult<crate::version_control::domain::RefSnapshot>;
    /// Entradas de `git reflog <reference>`, más reciente primero, como máximo `limit`.
    async fn reflog(
        &self,
        repo: &str,
        reference: &str,
        limit: u32,
    ) -> AppResult<Vec<crate::version_control::domain::ReflogEntry>>;
    async fn reset_to(&self, repo: &str, target: &str, mode: RestoreMode) -> AppResult<()>;
    /// `git branch -f <branch> <target>` para una rama que no es la actual.
    async fn move_branch(&self, repo: &str, branch: &str, target: &str) -> AppResult<()>;
    /// F-25.3: `git diff HEAD <target>` (o `git show <target>` con `own_changes`).
    async fn diff_to(&self, repo: &str, target: &str, own_changes: bool) -> AppResult<String>;
    /// F-25.4: commits colgantes según `git fsck --no-reflogs` (no alcanzables desde refs).
    async fn lost_commits(
        &self,
        repo: &str,
    ) -> AppResult<Vec<crate::version_control::domain::UnreachableCommit>>;
    /// F-25.5: `git reflog expire --expire=<e> --expire-unreachable=<e> --all`.
    async fn expire_reflog(&self, repo: &str, expire: &str) -> AppResult<()>;
    /// F-25.7: valores configurados de `gc.reflogExpire` y `gc.reflogExpireUnreachable`
    /// (`None` si no están configurados).
    async fn expiry_config(&self, repo: &str) -> AppResult<(Option<String>, Option<String>)>;
}

/// F-26.1: submódulos (lectura y acciones `update`/`sync`).
#[async_trait]
pub trait SubmoduleGateway: Send + Sync {
    async fn snapshot(
        &self,
        repo: &str,
    ) -> AppResult<crate::version_control::domain::SubmoduleSnapshot>;
    /// `git submodule update --init --recursive [-- <ruta>]`.
    async fn update(
        &self,
        repo: &str,
        path: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()>;
    /// `git submodule sync --recursive [-- <ruta>]`.
    async fn sync(&self, repo: &str, path: Option<&str>) -> AppResult<()>;
    /// F-26.4: ¿hay algo en esa ruta (en disco o en el índice)?
    async fn path_exists(&self, repo: &str, path: &str) -> AppResult<bool>;
    /// F-26.4: `git submodule add [-b <rama>] -- <url> <ruta>` (sin commit).
    async fn add(
        &self,
        repo: &str,
        url: &str,
        path: &str,
        branch: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()>;
    /// F-26.5: ejecuta un paso de la retirada de un submódulo.
    async fn remove_step(
        &self,
        repo: &str,
        step: crate::version_control::domain::SubmoduleRemovalStep,
        path: &str,
        name: &str,
    ) -> AppResult<()>;
    /// F-26.6: commits de `HEAD..<upstream>` dentro del submódulo (refs locales, sin fetch).
    async fn remote_range(
        &self,
        repo: &str,
        path: &str,
        upstream: &str,
        limit: usize,
    ) -> AppResult<SubmoduleRange>;
    /// F-26.6: `git submodule update --remote -- <ruta>`.
    async fn update_remote(
        &self,
        repo: &str,
        path: &str,
        progress: Option<Progress>,
    ) -> AppResult<()>;
}

/// F-26.6: rango que traería «Actualizar al remoto».
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleRange {
    pub from: Option<String>,
    pub to: Option<String>,
    /// Más recientes primero; como mucho `limit + 1` (el extra indica que hay más).
    pub commits: Vec<arka_contract::SubmoduleCommitDto>,
}

/// F-26.2: Git LFS (solo estado y acciones; no se reimplementa LFS).
#[async_trait]
pub trait LfsGateway: Send + Sync {
    /// Contenido de `.gitattributes` en la raíz (vacío si no existe).
    async fn gitattributes(&self, repo: &str) -> AppResult<String>;
    /// `git lfs version`; `None` si `git-lfs` no está instalado.
    async fn version(&self, repo: &str) -> Option<String>;
    /// `git lfs ls-files`: archivos rastreados y si están descargados.
    async fn files(&self, repo: &str) -> AppResult<Vec<arka_contract::LfsFileDto>>;
    /// `git lfs pull [--include=<ruta>]` (F-26.13: una sola ruta si se indica).
    async fn pull(
        &self,
        repo: &str,
        include: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()>;
    /// F-26.13: `git lfs fetch [--include=<ruta>]` (solo a `.git/lfs`, sin tocar el árbol).
    async fn fetch(
        &self,
        repo: &str,
        include: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()>;
    /// F-26.14: `git lfs fsck --dry-run` interpretado.
    async fn fsck(&self, repo: &str) -> AppResult<arka_contract::LfsFsckDto>;
    /// F-26.14: el filtro `lfs` está configurado y el hook `pre-push` de LFS instalado.
    async fn hooks_installed(&self, repo: &str) -> bool;
    /// F-26.10: tamaños de los archivos del último commit (`git ls-tree -r -l HEAD`) y de los
    /// nuevos sin seguimiento (no ignorados).
    async fn file_sizes(
        &self,
        repo: &str,
    ) -> AppResult<Vec<crate::version_control::domain::RepoFileSize>>;
    /// F-26.11: `git lfs install --local`.
    async fn install(&self, repo: &str) -> AppResult<()>;
    /// F-26.11: `git lfs track -- <patrón>`.
    async fn track(&self, repo: &str, pattern: &str) -> AppResult<()>;
    /// F-26.11: `git lfs untrack -- <patrón>`.
    async fn untrack(&self, repo: &str, pattern: &str) -> AppResult<()>;
}

/// F-29: hooks de git (carpeta efectiva, archivos y ejecución manual).
#[async_trait]
pub trait HookGateway: Send + Sync {
    /// Carpeta de hooks, sus archivos, marcadores de gestores, versión de git y últimas ejecuciones.
    async fn snapshot(&self, repo: &str)
    -> AppResult<crate::version_control::domain::HookSnapshot>;
    /// Contenido de un archivo de la carpeta de hooks (como mucho `limit` bytes; `true` si se recortó).
    async fn read(&self, repo: &str, file_name: &str, limit: usize) -> AppResult<(String, bool)>;
    /// Renombra un archivo dentro de la carpeta de hooks (falla si el destino existe).
    async fn rename(&self, repo: &str, from: &str, to: &str) -> AppResult<()>;
    /// Ejecuta el hook (`git hook run` si `via_git`, si no el script directamente) y guarda la salida.
    async fn run(
        &self,
        repo: &str,
        name: &str,
        message: Option<&str>,
        via_git: bool,
    ) -> AppResult<arka_contract::HookRunDto>;
    /// Crea un hook ejecutable nuevo (nunca sobrescribe).
    async fn install(&self, repo: &str, name: &str, content: &str) -> AppResult<()>;
}

/// F-27: archivos de reglas de ignorado y seguimiento de rutas.
#[async_trait]
pub trait IgnoreGateway: Send + Sync {
    /// Ruta del archivo destino relativa a la raíz (`.gitignore`, `.git/info/exclude`).
    async fn rules_file(
        &self,
        repo: &str,
        target: arka_contract::IgnoreTargetDto,
    ) -> AppResult<String>;
    /// Contenido actual del archivo destino (vacío si no existe).
    async fn read_rules(
        &self,
        repo: &str,
        target: arka_contract::IgnoreTargetDto,
    ) -> AppResult<String>;
    /// Sustituye el contenido del archivo destino (crea la carpeta si falta).
    async fn write_rules(
        &self,
        repo: &str,
        target: arka_contract::IgnoreTargetDto,
        content: &str,
    ) -> AppResult<()>;
    /// ¿Hay archivos bajo seguimiento en esa ruta (archivo o carpeta)?
    async fn is_tracked(&self, repo: &str, path: &str) -> AppResult<bool>;
    /// `git rm --cached -r -- <ruta>`: deja de seguirla sin borrarla del disco.
    async fn untrack(&self, repo: &str, path: &str) -> AppResult<()>;
    /// F-27.2/F-27.3: contenido de un archivo relativo a la raíz (`None` si no existe).
    async fn read_file(&self, repo: &str, file: &str) -> AppResult<Option<String>>;
    /// F-27.2/F-27.3: escribe el texto tal cual (crea el archivo y su carpeta si faltan).
    async fn write_file(&self, repo: &str, file: &str, content: &str) -> AppResult<()>;
    /// F-27.2: última regla que casa con la ruta (`git check-ignore -v --no-index`), si hay.
    async fn check_ignore(
        &self,
        repo: &str,
        path: &str,
    ) -> AppResult<Option<crate::version_control::domain::IgnoreMatch>>;
    /// F-27.3: archivos (con y sin seguimiento) bajo `dir` que casan con `exclude`
    /// (`git ls-files -c -o -i --exclude=<patrón> -- <dir>`), como mucho `limit`.
    async fn matching_files(
        &self,
        repo: &str,
        dir: &str,
        exclude: &str,
        limit: usize,
    ) -> AppResult<Vec<String>>;
    /// F-27.4: archivos con seguimiento que las reglas ignoran (`git ls-files -ci
    /// --exclude-standard`), como mucho `limit`.
    async fn tracked_ignored(&self, repo: &str, limit: usize) -> AppResult<Vec<String>>;
    /// F-27.4: `git rm --cached -r -q -- <rutas>`.
    async fn untrack_paths(&self, repo: &str, paths: &[String]) -> AppResult<()>;
}

/// F-31: entorno de verificación (el `GNUPGHOME` configurado en Ajustes, si lo hay).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignatureEnv {
    pub gnupg_home: Option<String>,
}

/// F-31: tag anotado y si su objeto lleva firma (sin verificarla todavía).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotatedTag {
    pub name: String,
    /// Id del objeto tag: cambia si el tag se recrea, así que sirve de clave de caché.
    pub object: String,
    pub signed: bool,
}

/// F-31: verificación de firmas con git (`%G?`, `verify-commit`, `verify-tag`) y lectura de las
/// claves de confianza (llavero GPG y `gpg.ssh.allowedSignersFile`).
#[async_trait]
pub trait SignatureGateway: Send + Sync {
    /// Huella barata de la configuración de confianza: si cambia, la caché se invalida.
    async fn trust_token(&self, repo: Option<&str>, env: &SignatureEnv) -> String;
    /// `git log --no-walk=unsorted --format=SIGNATURE_LOG_FORMAT <hashes>`.
    async fn signature_log(
        &self,
        repo: &str,
        hashes: &[String],
        env: &SignatureEnv,
    ) -> AppResult<String>;
    /// `git verify-commit --raw <hash>`: stdout y stderr, sea cual sea el código de salida.
    async fn verify_commit(&self, repo: &str, hash: &str, env: &SignatureEnv) -> AppResult<String>;
    /// Tags anotados del repositorio.
    async fn annotated_tags(&self, repo: &str) -> AppResult<Vec<AnnotatedTag>>;
    /// `git verify-tag --raw <nombre>`: stdout y stderr, sea cual sea el código de salida.
    async fn verify_tag(&self, repo: &str, name: &str, env: &SignatureEnv) -> AppResult<String>;
    /// `gpg --list-keys --with-colons`; `None` si `gpg` no está instalado.
    async fn gpg_keys(&self, env: &SignatureEnv) -> Option<String>;
    /// `GNUPGHOME` efectivo (el configurado, el del entorno o `~/.gnupg`).
    async fn gnupg_home(&self, env: &SignatureEnv) -> Option<String>;
    /// Ruta y contenido de `gpg.ssh.allowedSignersFile` (si está configurado).
    async fn allowed_signers(&self, repo: Option<&str>) -> Option<(String, String)>;
}

/// F-30: lecturas de git para comparar dos refs (salidas crudas; se interpretan en el dominio).
#[async_trait]
pub trait RefCompareGateway: Send + Sync {
    /// Hash del commit al que apunta la ref; `compare.unknown-ref` si no existe.
    async fn resolve(&self, repo: &str, reference: &str) -> AppResult<String>;
    /// Salida de `git rev-list --left-right --count <base>...<compared>`.
    async fn left_right_count(&self, repo: &str, base: &str, compared: &str) -> AppResult<String>;
    /// Salida de `git merge-base <base> <compared>` (vacía si no hay ancestro común).
    async fn merge_base(&self, repo: &str, base: &str, compared: &str) -> AppResult<String>;
    /// Salida de `git log --left-right --name-only` en formato
    /// [`crate::version_control::domain::COMPARE_LOG_FORMAT`] sobre `<base>...<compared>`,
    /// como máximo `limit` commits por lado.
    async fn exclusive_log(
        &self,
        repo: &str,
        base: &str,
        compared: &str,
        limit: usize,
    ) -> AppResult<String>;
    /// Archivos con estado A/M/D/R y `+/−` entre dos commits.
    async fn changed_files(
        &self,
        repo: &str,
        from: &str,
        to: &str,
    ) -> AppResult<Vec<arka_contract::CommitFileDto>>;
    /// Rutas cambiadas entre dos commits.
    async fn changed_paths(&self, repo: &str, from: &str, to: &str) -> AppResult<Vec<String>>;
    /// Diff unificado de un archivo entre dos commits.
    async fn file_diff(&self, repo: &str, from: &str, to: &str, path: &str) -> AppResult<String>;
}

/// F-35: bisect guiado sobre git (salidas crudas; el estado se construye en el dominio).
#[async_trait]
pub trait BisectGateway: Send + Sync {
    /// Hash del commit al que apunta la ref; `bisect.unknown-ref` si no existe.
    async fn resolve(&self, repo: &str, reference: &str) -> AppResult<String>;
    /// `git merge-base --is-ancestor <ancestor> <descendant>`.
    async fn is_ancestor(&self, repo: &str, ancestor: &str, descendant: &str) -> AppResult<bool>;
    /// Número de commits de `<good>..<bad>` (incluye el malo).
    async fn count_range(&self, repo: &str, good: &str, bad: &str) -> AppResult<u32>;
    /// Salida de `git bisect log`; `None` si no hay un bisect en curso.
    async fn log(&self, repo: &str) -> AppResult<Option<String>>;
    /// Rama o commit previo al bisect (`.git/BISECT_START`).
    async fn original_head(&self, repo: &str) -> AppResult<Option<String>>;
    /// Commit en [`crate::version_control::domain::BISECT_LOG_FORMAT`] (vacío si no existe).
    async fn describe(&self, repo: &str, rev: &str) -> AppResult<String>;
    /// `git log <bad> --not <good>…` en [`crate::version_control::domain::BISECT_LOG_FORMAT`].
    async fn range(&self, repo: &str, bad: &str, good: &[String]) -> AppResult<String>;
    /// `git bisect start <bad> <good>`.
    async fn start(&self, repo: &str, bad: &str, good: &str) -> AppResult<()>;
    /// `git bisect good|bad|skip` sobre HEAD.
    async fn mark(&self, repo: &str, verdict: arka_contract::BisectVerdictDto) -> AppResult<()>;
    /// `git bisect reset`: vuelve al HEAD previo y borra el estado.
    async fn reset(&self, repo: &str) -> AppResult<()>;
}

/// F-38.1: archivar una rama, tag o commit con `git archive`.
#[async_trait]
pub trait ArchiveGateway: Send + Sync {
    /// Hash del commit al que apunta la ref; `archive.unknown-ref` si no existe.
    async fn resolve(&self, repo: &str, reference: &str) -> AppResult<String>;
    /// ¿Existe ya un archivo en esa ruta?
    async fn exists(&self, path: &str) -> bool;
    /// Ejecuta `git archive` con [`crate::version_control::domain::archive_args`] y devuelve el
    /// tamaño en bytes del archivo creado. Si falla, no deja un archivo a medias.
    async fn archive(
        &self,
        repo: &str,
        plan: &crate::version_control::domain::ArchivePlan,
        commit: &str,
        progress: Option<Progress>,
    ) -> AppResult<u64>;
}

/// F-38.2–F-38.5: notas de commit en `refs/notes/commits` (salidas crudas).
#[async_trait]
pub trait NotesGateway: Send + Sync {
    /// Salida de `git notes show <hash>` (vacía si el commit no tiene nota).
    async fn show(&self, repo: &str, hash: &str) -> AppResult<String>;
    /// `git notes add -f -F - <hash>` con el texto por stdin.
    async fn set(&self, repo: &str, hash: &str, text: &str) -> AppResult<()>;
    /// `git notes remove --ignore-missing <hash>`.
    async fn remove(&self, repo: &str, hash: &str) -> AppResult<()>;
    /// Salida de `git notes list` (vacía si no hay notas).
    async fn list(&self, repo: &str) -> AppResult<String>;
    /// `git log --no-walk` de esos commits con
    /// [`crate::version_control::domain::NOTES_LOG_FORMAT`].
    async fn log(&self, repo: &str, hashes: &[String]) -> AppResult<String>;
    /// `git push <remoto> refs/notes/*:refs/notes/*`.
    async fn push(&self, repo: &str, remote: &str, progress: Option<Progress>) -> AppResult<()>;
}

/// F-40: sparse checkout en cono y clonado parcial del worktree.
#[async_trait]
pub trait SparseGateway: Send + Sync {
    /// `core.sparseCheckout`, `core.sparseCheckoutCone`, filtro parcial y carpetas del conjunto.
    async fn state(&self, repo: &str) -> AppResult<crate::version_control::domain::SparseState>;
    /// Carpetas de primer nivel de HEAD (vacío en un repositorio sin commits).
    async fn top_level_dirs(&self, repo: &str) -> AppResult<Vec<String>>;
    /// Rutas con cambios sin commit (incluidos los archivos sin seguimiento).
    async fn dirty_paths(&self, repo: &str) -> AppResult<Vec<String>>;
    /// `git sparse-checkout set --cone -- <dirs>` (también activa sparse; vacío = solo la raíz).
    async fn set(&self, repo: &str, dirs: &[String]) -> AppResult<()>;
    /// `git sparse-checkout add <dirs>`.
    async fn add(&self, repo: &str, dirs: &[String]) -> AppResult<()>;
    /// `git sparse-checkout disable`.
    async fn disable(&self, repo: &str) -> AppResult<()>;
}

/// Utilidad para handlers: el progreso del contexto como `Option<Progress>`.
pub fn progress_of(ctx: &Ctx) -> Option<Progress> {
    ctx.sink.clone()
}

/// F-36: exportar e importar parches con git (salidas crudas; se interpretan en el dominio).
#[async_trait]
pub trait PatchFileGateway: Send + Sync {
    /// Salida de `git log --numstat --format=PATCH_LOG_FORMAT <revs>`.
    async fn export_log(&self, repo: &str, revs: &[String]) -> AppResult<String>;
    /// `git format-patch --stdout <revs>` escrito en `path`; `patch.file-exists` si ya existe.
    async fn export_single(&self, repo: &str, revs: &[String], path: &str) -> AppResult<()>;
    /// `git format-patch -o <dir> <revs>`: rutas de la serie numerada creada.
    async fn export_series(&self, repo: &str, revs: &[String], dir: &str)
    -> AppResult<Vec<String>>;
    /// Contenido de un archivo de parche (ya validado).
    async fn read_file(&self, path: &str) -> AppResult<String>;
    /// `git apply --check`: `None` si aplica limpio; si no, la salida de error.
    async fn check(&self, repo: &str, patch: &str) -> AppResult<Option<String>>;
    /// `git am --3way`: los conflictos dejan la operación en curso.
    async fn am(&self, repo: &str, patch: &str) -> AppResult<OperationOutcome>;
    /// `git apply`: solo el árbol de trabajo, todo o nada.
    async fn apply(&self, repo: &str, patch: &str) -> AppResult<()>;
}
