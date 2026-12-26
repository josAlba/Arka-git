//! Dobles de prueba en memoria para los puertos de memoria (sin E/S).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use arka_contract::{ContextBundleDto, MemoryDoctorDto, SymbolEvolutionDto};
use arka_contract::{
    McpClientConfigDto, McpStatusDto, MemoryDeletePreviewDto, MemorySearchDto, MemoryStatusDto,
};
use async_trait::async_trait;

use super::ports::{
    BackgroundIndexer, ContextFacade, McpControl, MemoryStore, RepoSource, SearchPage, SourceFile,
};
use crate::memory::domain::types::{
    DeleteInfo, IndexMeta, JobProgress, Node, Snapshot, StoreDiagnostics, SymbolHit,
};
use crate::shared::{AppResult, Ctx, DomainError};

#[derive(Default)]
pub struct InMemoryMemoryStore {
    pub snapshots: Mutex<HashMap<String, Snapshot>>,
    pub metas: Mutex<HashMap<String, IndexMeta>>,
    pub jobs: Mutex<HashMap<String, JobProgress>>,
    /// Veces que se cargó un snapshot completo (lo caro del índice).
    pub snapshot_loads: AtomicUsize,
}

impl InMemoryMemoryStore {
    pub fn with_snapshot(repo: &str, snapshot: Snapshot) -> Self {
        let mut metas = HashMap::new();
        metas.insert(
            repo.into(),
            IndexMeta {
                repo_id: snapshot.repo_id.clone(),
                enabled: true,
                indexed_rev: Some(snapshot.rev.clone()),
                files: snapshot.files.len() as u64,
                symbols: snapshot.symbols().count() as u64,
                edges: snapshot.edges.len() as u64,
                ..Default::default()
            },
        );
        let mut snapshots = HashMap::new();
        snapshots.insert(repo.into(), snapshot);
        Self {
            snapshots: Mutex::new(snapshots),
            metas: Mutex::new(metas),
            jobs: Mutex::new(HashMap::new()),
            snapshot_loads: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl MemoryStore for InMemoryMemoryStore {
    async fn meta(&self, repo: &str) -> AppResult<IndexMeta> {
        Ok(self
            .metas
            .lock()
            .unwrap()
            .get(repo)
            .cloned()
            .unwrap_or_else(|| IndexMeta {
                repo_id: format!("repo-{repo}"),
                enabled: true,
                ..Default::default()
            }))
    }
    async fn save_snapshot(&self, repo: &str, snapshot: &Snapshot) -> AppResult<()> {
        self.snapshots
            .lock()
            .unwrap()
            .insert(repo.into(), snapshot.clone());
        Ok(())
    }
    async fn load_snapshot(&self, repo: &str, rev: Option<&str>) -> AppResult<Option<Snapshot>> {
        self.snapshot_loads.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .snapshots
            .lock()
            .unwrap()
            .get(repo)
            .filter(|s| rev.is_none_or(|r| r == s.rev))
            .cloned())
    }
    async fn search(
        &self,
        repo: &str,
        query: &str,
        limit: u32,
        _cursor: Option<&str>,
    ) -> AppResult<SearchPage> {
        let Some(snapshot) = self.snapshots.lock().unwrap().get(repo).cloned() else {
            return Ok(SearchPage::default());
        };
        let q = query.to_ascii_lowercase();
        let mut hits: Vec<SymbolHit> = snapshot
            .symbols()
            .filter(|n| {
                q.is_empty() || n.label.to_ascii_lowercase().contains(&q) || n.path.contains(&q)
            })
            .map(|n| SymbolHit {
                node: n.clone(),
                consumers: snapshot.consumers_of(&n.id).len() as u64,
                tests: snapshot.tests_of(&n.id).len() as u64,
            })
            .collect();
        hits.sort_by(|a, b| a.node.id.cmp(&b.node.id));
        let total = hits.len() as u64;
        hits.truncate(limit as usize);
        Ok(SearchPage {
            hits,
            total,
            next_cursor: None,
        })
    }
    async fn symbol(&self, repo: &str, id: &str) -> AppResult<Option<Node>> {
        Ok(self
            .snapshots
            .lock()
            .unwrap()
            .get(repo)
            .and_then(|s| s.node(id).cloned()))
    }
    async fn set_enabled(&self, repo: &str, enabled: bool) -> AppResult<IndexMeta> {
        let mut metas = self.metas.lock().unwrap();
        let meta = metas.entry(repo.into()).or_default();
        meta.enabled = enabled;
        Ok(meta.clone())
    }
    async fn delete_info(&self, repo: &str, running: bool) -> AppResult<DeleteInfo> {
        Ok(DeleteInfo {
            repo_id: format!("repo-{repo}"),
            size_bytes: 0,
            running,
        })
    }
    async fn delete(&self, repo: &str) -> AppResult<()> {
        self.snapshots.lock().unwrap().remove(repo);
        self.metas.lock().unwrap().remove(repo);
        Ok(())
    }
    async fn gc(&self, repo: &str) -> AppResult<IndexMeta> {
        self.meta(repo).await
    }
    async fn diagnostics(&self, _repo: Option<&str>) -> AppResult<StoreDiagnostics> {
        Ok(StoreDiagnostics {
            schema_version: Some(1),
            quick_check: Some("ok".into()),
            registry_ok: true,
            ..Default::default()
        })
    }
    async fn set_job(&self, repo: &str, job: &JobProgress) -> AppResult<()> {
        self.jobs.lock().unwrap().insert(repo.into(), job.clone());
        Ok(())
    }
    async fn job(&self, repo: &str) -> AppResult<Option<JobProgress>> {
        Ok(self.jobs.lock().unwrap().get(repo).cloned())
    }
}

#[derive(Default)]
pub struct InMemorySource {
    pub head: String,
    pub dirty: bool,
    pub files: HashMap<String, String>,
    /// Veces que se pidió `is_dirty` (equivale a un `git status` completo).
    pub dirty_checks: AtomicUsize,
    /// Rutas cambiadas que devuelve `changed_paths` (mutable entre llamadas).
    pub changed: Mutex<Vec<String>>,
    /// Ediciones sin commitear: sustituyen el contenido de `files` al leer.
    pub edits: Mutex<HashMap<String, String>>,
}

#[async_trait]
impl RepoSource for InMemorySource {
    async fn head_rev(&self, _repo: &str) -> AppResult<String> {
        Ok(self.head.clone())
    }
    async fn branch(&self, _repo: &str) -> AppResult<String> {
        Ok("main".into())
    }
    async fn is_dirty(&self, _repo: &str) -> AppResult<bool> {
        self.dirty_checks.fetch_add(1, Ordering::SeqCst);
        Ok(self.dirty)
    }
    async fn is_shallow(&self, _repo: &str) -> AppResult<bool> {
        Ok(false)
    }
    async fn list_files(&self, _repo: &str) -> AppResult<Vec<SourceFile>> {
        Ok(self
            .files
            .keys()
            .map(|p| SourceFile {
                path: p.clone(),
                ..Default::default()
            })
            .collect())
    }
    async fn read_text(&self, _repo: &str, path: &str) -> AppResult<String> {
        if let Some(edited) = self.edits.lock().ok().and_then(|e| e.get(path).cloned()) {
            return Ok(edited);
        }
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| DomainError::new("memory.not-found", path))
    }
    async fn changed_paths(&self, _repo: &str, _staged: bool) -> AppResult<Vec<String>> {
        Ok(self.changed.lock().map(|c| c.clone()).unwrap_or_default())
    }
}

pub use super::null::{NullEnricher, NullHistory};

#[derive(Default)]
pub struct ManualIndexer {
    pub job: Mutex<Option<JobProgress>>,
    /// Veces que se ha esperado a que el trabajo se detenga.
    pub waited: std::sync::atomic::AtomicUsize,
    pub watched: Mutex<Vec<String>>,
}

impl BackgroundIndexer for ManualIndexer {
    fn start(&self, repo: &str, _incremental: bool) -> AppResult<()> {
        *self.job.lock().unwrap() = Some(JobProgress {
            repo: repo.into(),
            running: true,
            phase: "scanning".into(),
            progress: Some(1),
            message: None,
        });
        Ok(())
    }
    fn pause(&self, _repo: &str) -> AppResult<()> {
        if let Some(j) = self.job.lock().unwrap().as_mut() {
            j.phase = "paused".into();
            j.running = false;
        }
        Ok(())
    }
    fn resume(&self, _repo: &str) -> AppResult<()> {
        if let Some(j) = self.job.lock().unwrap().as_mut() {
            j.running = true;
            j.phase = "scanning".into();
        }
        Ok(())
    }
    fn cancel(&self, _repo: &str) -> AppResult<()> {
        *self.job.lock().unwrap() = None;
        Ok(())
    }
    fn progress(&self, _repo: &str) -> Option<JobProgress> {
        self.job.lock().unwrap().clone()
    }
    fn running(&self, _repo: &str) -> bool {
        self.job.lock().unwrap().as_ref().is_some_and(|j| j.running)
    }
    fn wait_stopped(&self, _repo: &str) -> futures::future::BoxFuture<'static, ()> {
        self.waited
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(std::future::ready(()))
    }
    fn watch(&self, repo: &str) -> AppResult<()> {
        self.watched.lock().unwrap().push(repo.into());
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeMcp {
    pub status: Mutex<McpStatusDto>,
}

impl McpControl for FakeMcp {
    fn status(&self) -> McpStatusDto {
        self.status.lock().unwrap().clone()
    }
    fn start(&self) -> AppResult<()> {
        self.status.lock().unwrap().running = true;
        Ok(())
    }
    fn stop(&self) -> AppResult<()> {
        self.status.lock().unwrap().running = false;
        Ok(())
    }
    fn configure(
        &self,
        client: &str,
        _repo: Option<&str>,
        write: bool,
    ) -> AppResult<McpClientConfigDto> {
        Ok(McpClientConfigDto {
            client: client.into(),
            written: write,
            ..Default::default()
        })
    }
    fn revoke(&self, _client: &str) -> AppResult<()> {
        Ok(())
    }
}

/// Facade de prueba simple para el servidor MCP y el chat interno.
#[derive(Default)]
pub struct FakeFacade {
    pub context: Option<ContextBundleDto>,
    /// `None` = la implementación no expone repo map (como la nula).
    pub repo_map: Option<arka_contract::RepoMapDto>,
}

#[async_trait]
impl ContextFacade for FakeFacade {
    async fn repo_map(
        &self,
        _request: &arka_contract::MemoryRepoMap,
    ) -> AppResult<arka_contract::RepoMapDto> {
        self.repo_map.clone().ok_or_else(|| {
            crate::shared::DomainError::new("memory.repo-map-unsupported", "sin repo map")
        })
    }
    async fn status(&self, repo: &str, _ctx: &Ctx) -> AppResult<MemoryStatusDto> {
        Ok(MemoryStatusDto {
            repo: repo.into(),
            ..Default::default()
        })
    }
    async fn search(&self, _repo: &str, _query: &str, _limit: u32) -> AppResult<MemorySearchDto> {
        Ok(MemorySearchDto::default())
    }
    async fn get_context(
        &self,
        _request: crate::memory::domain::context::ContextRequest,
    ) -> AppResult<ContextBundleDto> {
        Ok(self.context.clone().unwrap_or_default())
    }
    async fn doctor(&self, _repo: Option<&str>) -> AppResult<MemoryDoctorDto> {
        Ok(MemoryDoctorDto::default())
    }
    async fn delete_preview(&self, repo: &str) -> AppResult<MemoryDeletePreviewDto> {
        Ok(MemoryDeletePreviewDto {
            repo: repo.into(),
            ..Default::default()
        })
    }
    async fn symbol_evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        _limit: u32,
    ) -> AppResult<SymbolEvolutionDto> {
        Ok(SymbolEvolutionDto {
            repo: repo.into(),
            path: path.into(),
            symbol: symbol.into(),
            ..Default::default()
        })
    }
    async fn explain(
        &self,
        repo: &str,
        topic: &str,
    ) -> AppResult<arka_contract::DecisionExplanationDto> {
        Ok(arka_contract::DecisionExplanationDto {
            repo: repo.into(),
            topic: topic.into(),
            ..Default::default()
        })
    }
}

// ───────────── F-21.33: dobles de la revisión de commits ─────────────

use super::ports::{
    BackgroundCommitReviewer, CommitInfo, CommitInsightStore, CommitLog, InsightModel, ReviewJob,
    ReviewProgress, ReviewSettings,
};

/// Historial fijo: `commits` del más reciente al más antiguo y el mismo diff para todos.
#[derive(Default)]
pub struct FakeCommitLog {
    pub main: Option<String>,
    pub commits: Vec<CommitInfo>,
    pub diff: String,
}

#[async_trait]
impl CommitLog for FakeCommitLog {
    async fn main_branch(&self, _repo: &str) -> AppResult<Option<String>> {
        Ok(self.main.clone())
    }
    async fn first_parent(
        &self,
        _repo: &str,
        _rev: &str,
        limit: u32,
    ) -> AppResult<Vec<CommitInfo>> {
        Ok(self.commits.iter().take(limit as usize).cloned().collect())
    }
    async fn commits(&self, _repo: &str, shas: &[String]) -> AppResult<Vec<CommitInfo>> {
        Ok(self
            .commits
            .iter()
            .filter(|c| shas.contains(&c.sha))
            .cloned()
            .collect())
    }
    async fn diff(&self, _repo: &str, _sha: &str, max_bytes: usize) -> AppResult<String> {
        Ok(self.diff.chars().take(max_bytes).collect())
    }
}

#[derive(Default)]
pub struct InMemoryInsightStore {
    pub settings: Mutex<HashMap<String, ReviewSettings>>,
    pub notes: Mutex<HashMap<String, Vec<arka_contract::CommitInsightDto>>>,
}

#[async_trait]
impl CommitInsightStore for InMemoryInsightStore {
    async fn review_settings(&self, repo: &str) -> AppResult<ReviewSettings> {
        Ok(self
            .settings
            .lock()
            .unwrap()
            .get(repo)
            .cloned()
            .unwrap_or_default())
    }
    async fn save_review_settings(&self, repo: &str, settings: &ReviewSettings) -> AppResult<()> {
        self.settings
            .lock()
            .unwrap()
            .insert(repo.into(), settings.clone());
        Ok(())
    }
    async fn reviewed_shas(&self, repo: &str) -> AppResult<std::collections::BTreeSet<String>> {
        Ok(self
            .notes
            .lock()
            .unwrap()
            .get(repo)
            .map(|n| n.iter().map(|i| i.sha.clone()).collect())
            .unwrap_or_default())
    }
    async fn save_insight(
        &self,
        repo: &str,
        insight: &arka_contract::CommitInsightDto,
    ) -> AppResult<()> {
        let mut notes = self.notes.lock().unwrap();
        let list = notes.entry(repo.into()).or_default();
        list.retain(|n| n.sha != insight.sha);
        list.push(insight.clone());
        Ok(())
    }
    async fn insights(
        &self,
        repo: &str,
        limit: u32,
        path: Option<&str>,
    ) -> AppResult<Vec<arka_contract::CommitInsightDto>> {
        let mut list: Vec<_> = self
            .notes
            .lock()
            .unwrap()
            .get(repo)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|n| path.is_none_or(|p| n.paths.iter().any(|x| x.starts_with(p))))
            .collect();
        list.sort_by(|a, b| {
            b.date
                .cmp(&a.date)
                .then_with(|| b.reviewed_at.cmp(&a.reviewed_at))
        });
        list.truncate(limit as usize);
        Ok(list)
    }
}

/// Modelo con respuesta fija que guarda los prompts recibidos.
pub struct FakeInsightModel {
    pub configured: bool,
    pub reply: String,
    pub prompts: Mutex<Vec<crate::shared::ai::Prompt>>,
    /// Se ejecuta mientras el modelo «responde» (para simular cambios simultáneos).
    pub on_complete: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl FakeInsightModel {
    pub fn new(configured: bool, reply: &str) -> Self {
        Self {
            configured,
            reply: reply.into(),
            prompts: Mutex::new(Vec::new()),
            on_complete: Mutex::default(),
        }
    }
}

#[async_trait]
impl InsightModel for FakeInsightModel {
    async fn describe(&self) -> Option<(String, String)> {
        self.configured
            .then(|| ("Fake".to_string(), "fake-model".to_string()))
    }
    async fn language(&self) -> arka_contract::Language {
        arka_contract::Language::Es
    }
    async fn complete(
        &self,
        prompt: crate::shared::ai::Prompt,
        _ctx: &Ctx,
    ) -> AppResult<(String, String)> {
        self.prompts.lock().unwrap().push(prompt);
        if let Some(during) = &*self.on_complete.lock().unwrap() {
            during();
        }
        Ok((self.reply.clone(), "fake-model".into()))
    }
}

/// Cola que solo anota lo que se le pide.
#[derive(Default)]
pub struct ManualReviewer {
    pub jobs: Mutex<Vec<(String, ReviewJob)>>,
    pub cancelled: Mutex<Vec<String>>,
    pub progress: Mutex<HashMap<String, ReviewProgress>>,
}

impl BackgroundCommitReviewer for ManualReviewer {
    fn enqueue(&self, repo: &str, job: ReviewJob) -> AppResult<()> {
        self.jobs.lock().unwrap().push((repo.into(), job));
        Ok(())
    }
    fn cancel(&self, repo: &str) -> AppResult<()> {
        self.cancelled.lock().unwrap().push(repo.into());
        Ok(())
    }
    fn progress(&self, repo: &str) -> Option<ReviewProgress> {
        self.progress.lock().unwrap().get(repo).cloned()
    }
}

// ───────────────────────────── F-21.34 ─────────────────────────────

use super::ports::{KnowledgeSink, NoteOutbox, OutboxCounts, OutboxEntry, SinkStatus};
use crate::memory::domain::external_note::ExternalNote;

/// Fila de la bandeja en memoria.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRow {
    pub note: ExternalNote,
    /// `pending`, `published` o `failed`.
    pub status: String,
    pub attempts: u32,
    pub next_at: i64,
    pub error: Option<String>,
}

/// Bandeja de salida en memoria.
#[derive(Default)]
pub struct InMemoryOutbox {
    pub enabled: Mutex<HashMap<(String, String), bool>>,
    /// Por (repo, destino), en orden de llegada.
    pub rows: Mutex<HashMap<(String, String), Vec<OutboxRow>>>,
}

impl InMemoryOutbox {
    pub fn rows_of(&self, repo: &str, target: &str) -> Vec<OutboxRow> {
        self.rows
            .lock()
            .unwrap()
            .get(&(repo.to_string(), target.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    fn with_row(&self, repo: &str, target: &str, sha: &str, f: impl FnOnce(&mut OutboxRow)) {
        if let Some(row) = self
            .rows
            .lock()
            .unwrap()
            .get_mut(&(repo.to_string(), target.to_string()))
            .and_then(|rows| rows.iter_mut().find(|r| r.note.sha == sha))
        {
            f(row);
        }
    }
}

#[async_trait]
impl NoteOutbox for InMemoryOutbox {
    async fn publish_enabled(&self, repo: &str, target: &str) -> AppResult<bool> {
        Ok(*self
            .enabled
            .lock()
            .unwrap()
            .get(&(repo.to_string(), target.to_string()))
            .unwrap_or(&false))
    }
    async fn set_publish_enabled(&self, repo: &str, target: &str, enabled: bool) -> AppResult<()> {
        self.enabled
            .lock()
            .unwrap()
            .insert((repo.to_string(), target.to_string()), enabled);
        Ok(())
    }
    async fn enqueue(
        &self,
        repo: &str,
        target: &str,
        note: &ExternalNote,
        now: i64,
    ) -> AppResult<()> {
        let mut rows = self.rows.lock().unwrap();
        let list = rows
            .entry((repo.to_string(), target.to_string()))
            .or_default();
        list.retain(|r| r.note.sha != note.sha);
        list.push(OutboxRow {
            note: note.clone(),
            status: "pending".into(),
            attempts: 0,
            next_at: now,
            error: None,
        });
        Ok(())
    }
    async fn due(
        &self,
        repo: &str,
        target: &str,
        now: i64,
        limit: u32,
    ) -> AppResult<Vec<OutboxEntry>> {
        Ok(self
            .rows_of(repo, target)
            .into_iter()
            .filter(|r| r.status == "pending" && r.next_at <= now)
            .take(limit as usize)
            .map(|r| OutboxEntry {
                note: r.note,
                attempts: r.attempts,
            })
            .collect())
    }
    async fn mark_published(
        &self,
        repo: &str,
        target: &str,
        sha: &str,
        _now: i64,
    ) -> AppResult<()> {
        self.with_row(repo, target, sha, |r| {
            r.status = "published".into();
            r.error = None;
        });
        Ok(())
    }
    async fn mark_failed(
        &self,
        repo: &str,
        target: &str,
        sha: &str,
        attempts: u32,
        next_at: Option<i64>,
        error: &str,
    ) -> AppResult<()> {
        self.with_row(repo, target, sha, |r| {
            r.attempts = attempts;
            r.error = Some(error.into());
            match next_at {
                Some(at) => r.next_at = at,
                None => r.status = "failed".into(),
            }
        });
        Ok(())
    }
    async fn retry_failed(&self, repo: &str, target: &str, now: i64) -> AppResult<u32> {
        let mut count = 0;
        if let Some(rows) = self
            .rows
            .lock()
            .unwrap()
            .get_mut(&(repo.to_string(), target.to_string()))
        {
            for r in rows.iter_mut().filter(|r| r.status == "failed") {
                r.status = "pending".into();
                r.attempts = 0;
                r.next_at = now;
                count += 1;
            }
        }
        Ok(count)
    }
    async fn counts(&self, repo: &str, target: &str) -> AppResult<OutboxCounts> {
        let rows = self.rows_of(repo, target);
        let count = |s: &str| rows.iter().filter(|r| r.status == s).count() as u32;
        Ok(OutboxCounts {
            pending: count("pending"),
            published: count("published"),
            failed: count("failed"),
        })
    }
    async fn known(
        &self,
        repo: &str,
        target: &str,
    ) -> AppResult<std::collections::BTreeSet<String>> {
        Ok(self
            .rows_of(repo, target)
            .into_iter()
            .map(|r| r.note.sha)
            .collect())
    }
    async fn last_error(&self, repo: &str, target: &str) -> AppResult<Option<String>> {
        Ok(self
            .rows_of(repo, target)
            .into_iter()
            .filter(|r| r.status != "published")
            .filter_map(|r| r.error)
            .next_back())
    }
}

/// Destino falso: estado configurable y registro de lo publicado.
pub struct FakeSink {
    pub status: Mutex<SinkStatus>,
    pub published: Mutex<Vec<(String, ExternalNote)>>,
    /// Si es `Some`, cada publicación falla con este mensaje.
    pub fail_with: Mutex<Option<String>>,
}

impl FakeSink {
    pub fn available() -> Self {
        Self {
            status: Mutex::new(SinkStatus::Available {
                host: Some("127.0.0.1:7437".into()),
            }),
            published: Mutex::new(Vec::new()),
            fail_with: Mutex::new(None),
        }
    }
    pub fn not_detected() -> Self {
        let sink = Self::available();
        *sink.status.lock().unwrap() = SinkStatus::NotDetected;
        sink
    }
    pub fn set_status(&self, status: SinkStatus) {
        *self.status.lock().unwrap() = status;
    }
    pub fn fail(&self, message: Option<&str>) {
        *self.fail_with.lock().unwrap() = message.map(str::to_string);
    }
}

#[async_trait]
impl KnowledgeSink for FakeSink {
    async fn status(&self) -> SinkStatus {
        self.status.lock().unwrap().clone()
    }
    async fn publish(&self, repo: &str, note: &ExternalNote) -> AppResult<()> {
        if let Some(message) = self.fail_with.lock().unwrap().clone() {
            return Err(DomainError::new("memory.engram.publish", message));
        }
        self.published
            .lock()
            .unwrap()
            .push((repo.to_string(), note.clone()));
        Ok(())
    }
}
