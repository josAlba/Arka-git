//! #327: saca del runtime async las consultas síncronas del índice (rusqlite).
//!
//! `SqliteMemoryStore` implementa los puertos con métodos `async` cuyo cuerpo es E/S de disco
//! bloqueante. Este decorador ejecuta cada llamada en el pool de `spawn_blocking` para no
//! dejar sin hilos a los workers de Tokio mientras la UI sondea el estado.

use std::collections::BTreeSet;
use std::sync::Arc;

use arka_contract::CommitInsightDto;
use arka_core::memory::application::ports::{
    CommitInsightStore, MemoryStore, NoteOutbox, OutboxCounts, OutboxEntry, ReviewSettings,
    SearchPage,
};
use arka_core::memory::domain::external_note::ExternalNote;
use arka_core::memory::domain::types::{
    DeleteInfo, IndexMeta, JobProgress, Node, Snapshot, StoreDiagnostics,
};
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;
use futures::executor::block_on;

/// Ejecuta `job` en el pool bloqueante de Tokio; sin runtime, en el hilo actual.
pub async fn offload<T, F>(job: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> AppResult<T> + Send + 'static,
{
    if tokio::runtime::Handle::try_current().is_err() {
        return job();
    }
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| DomainError::new("memory.sqlite", format!("tarea bloqueante: {e}")))?
}

/// Decorador de un almacén síncrono que ejecuta cada operación fuera de los workers async.
pub struct BlockingMemoryStore<S> {
    inner: Arc<S>,
}

impl<S> BlockingMemoryStore<S> {
    pub fn new(inner: Arc<S>) -> Self {
        Self { inner }
    }
}

/// Clona el almacén y los argumentos y ejecuta la llamada en el pool bloqueante.
macro_rules! offloaded {
    ($self:ident, |$inner:ident $(, $arg:ident)*| $call:expr) => {{
        let $inner = $self.inner.clone();
        $(let $arg = $arg.to_owned();)*
        offload(move || block_on($call)).await
    }};
}

#[async_trait]
impl<S> MemoryStore for BlockingMemoryStore<S>
where
    S: MemoryStore + 'static,
{
    async fn meta(&self, repo: &str) -> AppResult<IndexMeta> {
        offloaded!(self, |inner, repo| inner.meta(&repo))
    }
    async fn save_snapshot(&self, repo: &str, snapshot: &Snapshot) -> AppResult<()> {
        let snapshot = snapshot.clone();
        offloaded!(self, |inner, repo| inner.save_snapshot(&repo, &snapshot))
    }
    async fn load_snapshot(&self, repo: &str, rev: Option<&str>) -> AppResult<Option<Snapshot>> {
        let rev = rev.map(str::to_owned);
        offloaded!(self, |inner, repo| inner
            .load_snapshot(&repo, rev.as_deref()))
    }
    async fn search(
        &self,
        repo: &str,
        query: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> AppResult<SearchPage> {
        let cursor = cursor.map(str::to_owned);
        offloaded!(self, |inner, repo, query| inner.search(
            &repo,
            &query,
            limit,
            cursor.as_deref()
        ))
    }
    async fn symbol(&self, repo: &str, id: &str) -> AppResult<Option<Node>> {
        offloaded!(self, |inner, repo, id| inner.symbol(&repo, &id))
    }
    async fn set_enabled(&self, repo: &str, enabled: bool) -> AppResult<IndexMeta> {
        offloaded!(self, |inner, repo| inner.set_enabled(&repo, enabled))
    }
    async fn delete_info(&self, repo: &str, running: bool) -> AppResult<DeleteInfo> {
        offloaded!(self, |inner, repo| inner.delete_info(&repo, running))
    }
    async fn delete(&self, repo: &str) -> AppResult<()> {
        offloaded!(self, |inner, repo| inner.delete(&repo))
    }
    async fn gc(&self, repo: &str) -> AppResult<IndexMeta> {
        offloaded!(self, |inner, repo| inner.gc(&repo))
    }
    async fn diagnostics(&self, repo: Option<&str>) -> AppResult<StoreDiagnostics> {
        let repo = repo.map(str::to_owned);
        offloaded!(self, |inner| inner.diagnostics(repo.as_deref()))
    }
    async fn set_job(&self, repo: &str, job: &JobProgress) -> AppResult<()> {
        let job = job.clone();
        offloaded!(self, |inner, repo| inner.set_job(&repo, &job))
    }
    async fn job(&self, repo: &str) -> AppResult<Option<JobProgress>> {
        offloaded!(self, |inner, repo| inner.job(&repo))
    }
}

#[async_trait]
impl<S> CommitInsightStore for BlockingMemoryStore<S>
where
    S: CommitInsightStore + 'static,
{
    async fn review_settings(&self, repo: &str) -> AppResult<ReviewSettings> {
        offloaded!(self, |inner, repo| inner.review_settings(&repo))
    }
    async fn save_review_settings(&self, repo: &str, settings: &ReviewSettings) -> AppResult<()> {
        let settings = settings.clone();
        offloaded!(self, |inner, repo| inner
            .save_review_settings(&repo, &settings))
    }
    async fn reviewed_shas(&self, repo: &str) -> AppResult<BTreeSet<String>> {
        offloaded!(self, |inner, repo| inner.reviewed_shas(&repo))
    }
    async fn save_insight(&self, repo: &str, insight: &CommitInsightDto) -> AppResult<()> {
        let insight = insight.clone();
        offloaded!(self, |inner, repo| inner.save_insight(&repo, &insight))
    }
    async fn insights(
        &self,
        repo: &str,
        limit: u32,
        path: Option<&str>,
    ) -> AppResult<Vec<CommitInsightDto>> {
        let path = path.map(str::to_owned);
        offloaded!(self, |inner, repo| inner.insights(
            &repo,
            limit,
            path.as_deref()
        ))
    }
}

#[async_trait]
impl<S> NoteOutbox for BlockingMemoryStore<S>
where
    S: NoteOutbox + 'static,
{
    async fn publish_enabled(&self, repo: &str, target: &str) -> AppResult<bool> {
        offloaded!(self, |inner, repo, target| inner
            .publish_enabled(&repo, &target))
    }
    async fn set_publish_enabled(&self, repo: &str, target: &str, enabled: bool) -> AppResult<()> {
        offloaded!(self, |inner, repo, target| inner
            .set_publish_enabled(&repo, &target, enabled))
    }
    async fn enqueue(
        &self,
        repo: &str,
        target: &str,
        note: &ExternalNote,
        now: i64,
    ) -> AppResult<()> {
        let note = note.clone();
        offloaded!(self, |inner, repo, target| inner
            .enqueue(&repo, &target, &note, now))
    }
    async fn due(
        &self,
        repo: &str,
        target: &str,
        now: i64,
        limit: u32,
    ) -> AppResult<Vec<OutboxEntry>> {
        offloaded!(self, |inner, repo, target| inner
            .due(&repo, &target, now, limit))
    }
    async fn mark_published(&self, repo: &str, target: &str, sha: &str, now: i64) -> AppResult<()> {
        offloaded!(self, |inner, repo, target, sha| inner
            .mark_published(&repo, &target, &sha, now))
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
        offloaded!(self, |inner, repo, target, sha, error| inner
            .mark_failed(&repo, &target, &sha, attempts, next_at, &error))
    }
    async fn retry_failed(&self, repo: &str, target: &str, now: i64) -> AppResult<u32> {
        offloaded!(self, |inner, repo, target| inner
            .retry_failed(&repo, &target, now))
    }
    async fn counts(&self, repo: &str, target: &str) -> AppResult<OutboxCounts> {
        offloaded!(self, |inner, repo, target| inner.counts(&repo, &target))
    }
    async fn known(&self, repo: &str, target: &str) -> AppResult<BTreeSet<String>> {
        offloaded!(self, |inner, repo, target| inner.known(&repo, &target))
    }
    async fn last_error(&self, repo: &str, target: &str) -> AppResult<Option<String>> {
        offloaded!(self, |inner, repo, target| inner.last_error(&repo, &target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::sqlite::SqliteMemoryStore;
    use tempfile::tempdir;

    #[tokio::test]
    async fn f_21_4_las_consultas_salen_del_hilo_del_runtime() {
        let caller = std::thread::current().id();
        let worker = offload(|| Ok(std::thread::current().id())).await.unwrap();
        assert_ne!(worker, caller, "rusqlite no debe bloquear el worker async");
    }

    #[test]
    fn f_21_4_sin_runtime_se_ejecuta_en_el_hilo_actual() {
        let caller = std::thread::current().id();
        let worker = block_on(offload(|| Ok(std::thread::current().id()))).unwrap();
        assert_eq!(worker, caller);
    }

    #[tokio::test]
    async fn f_21_4_el_decorador_delega_en_el_almacen_sqlite() {
        let data = tempdir().unwrap();
        let repo = tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".git")).unwrap();
        let path = repo.path().to_string_lossy().to_string();
        let store = BlockingMemoryStore::new(Arc::new(
            SqliteMemoryStore::new(data.path(), "/home/ana").unwrap(),
        ));
        let snapshot = Snapshot {
            rev: "r1".into(),
            ..Default::default()
        };
        store.save_snapshot(&path, &snapshot).await.unwrap();
        let meta = store.meta(&path).await.unwrap();
        assert_eq!(meta.indexed_rev.as_deref(), Some("r1"));
        assert!(store.insights(&path, 10, None).await.unwrap().is_empty());
    }
}
