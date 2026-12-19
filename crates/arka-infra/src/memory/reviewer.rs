//! F-21.33: cola en segundo plano de la revisión de commits con IA (un hilo por repositorio).
//!
//! La lógica (qué revisar, cuota, prompt, nota) vive en `CommitReviewService`; aquí solo se
//! encolan trabajos, se informa del progreso y se cancela.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use arka_contract::CommitReviewFailureDto;
use arka_core::memory::application::commit_review::CommitReviewService;
use arka_core::memory::application::ports::{BackgroundCommitReviewer, ReviewJob, ReviewProgress};
use arka_core::shared::{AppResult, Ctx};

const MAX_FAILURES: usize = 20;

#[derive(Default)]
struct RepoQueue {
    progress: ReviewProgress,
    jobs: VecDeque<ReviewJob>,
    ctx: Ctx,
}

/// Cola por repositorio. Clonable y compartida por el contenedor y el indexador.
#[derive(Clone)]
pub struct CommitReviewWorker {
    service: Arc<CommitReviewService>,
    queues: Arc<Mutex<HashMap<String, RepoQueue>>>,
}

impl CommitReviewWorker {
    pub fn new(service: Arc<CommitReviewService>) -> Self {
        Self {
            service,
            queues: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, RepoQueue>> {
        self.queues.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update(&self, repo: &str, f: impl FnOnce(&mut ReviewProgress)) {
        if let Some(q) = self.lock().get_mut(repo) {
            f(&mut q.progress);
        }
    }

    fn next_job(&self, repo: &str) -> Option<(ReviewJob, Ctx)> {
        let mut queues = self.lock();
        let q = queues.get_mut(repo)?;
        match q.jobs.pop_front() {
            Some(job) if !q.ctx.is_cancelled() => Some((job, q.ctx.clone())),
            _ => {
                q.jobs.clear();
                q.progress.running = false;
                q.progress.current = None;
                None
            }
        }
    }

    /// Procesa la cola del repositorio hasta vaciarla (se ejecuta en su propio hilo).
    pub async fn drain(&self, repo: &str) {
        let mut last_ctx = Ctx::default();
        while let Some((job, ctx)) = self.next_job(repo) {
            last_ctx = ctx.clone();
            let auto = job == ReviewJob::Auto;
            let commits = match self.service.pending(repo, &job).await {
                Ok(c) => c,
                Err(e) => {
                    self.update(repo, |p| p.message = Some(e.message));
                    continue;
                }
            };
            self.update(repo, |p| p.total += commits.len() as u32);
            for commit in commits {
                if ctx.is_cancelled() {
                    break;
                }
                let label = format!("{} {}", commit.short_sha(), commit.subject);
                self.update(repo, |p| p.current = Some(label));
                match self.service.review_one(repo, &commit, auto, &ctx).await {
                    Ok(_) => self.update(repo, |p| {
                        p.done += 1;
                        p.failures.retain(|f| f.sha != commit.sha);
                    }),
                    Err(e) if e.code == "memory.commit-review.quota" => {
                        self.update(repo, |p| p.message = Some(e.message));
                        break;
                    }
                    Err(e) if e.code == "memory.cancelled" => break,
                    Err(e) => self.update(repo, |p| {
                        p.done += 1;
                        p.failures.retain(|f| f.sha != commit.sha);
                        p.failures.push(CommitReviewFailureDto {
                            sha: commit.sha.clone(),
                            subject: commit.subject.clone(),
                            reason: e.message,
                        });
                        if p.failures.len() > MAX_FAILURES {
                            p.failures.remove(0);
                        }
                    }),
                }
            }
        }
        // F-21.34: lo pendiente de publicar sale al final de cada tanda (si está activado).
        if !last_ctx.is_cancelled() {
            self.service.publish_pending(repo, &last_ctx).await;
        }
        self.update(repo, |p| {
            // Una pasada automática sin commits nuevos no pisa el último mensaje.
            if p.message.is_none() && p.total > 0 {
                let ok = p.done.saturating_sub(p.failures.len() as u32);
                p.message = Some(format!("{ok} commits revisados"));
            }
        });
    }

    fn spawn(&self, repo: String) {
        let worker = self.clone();
        std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                worker.update(&repo, |p| p.running = false);
                return;
            };
            runtime.block_on(worker.drain(&repo));
        });
    }
}

impl BackgroundCommitReviewer for CommitReviewWorker {
    fn enqueue(&self, repo: &str, job: ReviewJob) -> AppResult<()> {
        let job_is_auto = job == ReviewJob::Auto;
        let start = {
            let mut queues = self.lock();
            let q = queues.entry(repo.to_string()).or_default();
            if !(job == ReviewJob::Auto && q.jobs.contains(&ReviewJob::Auto)) {
                q.jobs.push_back(job);
            }
            if q.progress.running {
                false
            } else {
                // Nueva tanda: progreso y cancelación limpios.
                q.ctx = Ctx::default();
                let message = if job_is_auto {
                    q.progress.message.take()
                } else {
                    None
                };
                q.progress = ReviewProgress {
                    running: true,
                    failures: std::mem::take(&mut q.progress.failures),
                    message,
                    ..ReviewProgress::default()
                };
                true
            }
        };
        if start {
            self.spawn(repo.to_string());
        }
        Ok(())
    }

    fn cancel(&self, repo: &str) -> AppResult<()> {
        if let Some(q) = self.lock().get_mut(repo) {
            q.ctx.cancel();
            q.jobs.clear();
            if q.progress.running {
                q.progress.message = Some("Revisión cancelada".into());
            }
        }
        Ok(())
    }

    fn progress(&self, repo: &str) -> Option<ReviewProgress> {
        self.lock().get(repo).map(|q| q.progress.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_core::memory::application::fakes::{
        FakeCommitLog, FakeInsightModel, InMemoryInsightStore,
    };
    use arka_core::memory::application::ports::{CommitInfo, CommitInsightStore};
    use arka_core::shared::FixedClock;

    fn commit(sha: &str) -> CommitInfo {
        CommitInfo {
            sha: sha.into(),
            subject: sha.into(),
            date: "2026-12-10T00:00:00Z".into(),
            timestamp: 1,
            parents: 1,
            paths: vec!["src/a.rs".into()],
            insertions: 1,
            ..CommitInfo::default()
        }
    }

    fn worker(reply: &str) -> (CommitReviewWorker, Arc<InMemoryInsightStore>) {
        let store = Arc::new(InMemoryInsightStore::default());
        let service = Arc::new(CommitReviewService::new(
            Arc::new(FakeCommitLog {
                main: Some("main".into()),
                commits: vec![commit("c2"), commit("c1")],
                diff: "diff --git a/src/a.rs b/src/a.rs\n+x\n".into(),
            }),
            store.clone(),
            Arc::new(FakeInsightModel::new(true, reply)),
            Arc::new(FixedClock(chrono::Utc::now())),
            "/home/ana".into(),
        ));
        (CommitReviewWorker::new(service), store)
    }

    #[tokio::test]
    async fn f_21_33_la_cola_revisa_el_historial_y_cuenta_el_progreso() {
        let (worker, store) = worker(r#"{"summary":"ok"}"#);
        {
            let mut queues = worker.lock();
            let q = queues.entry("/r".into()).or_default();
            q.jobs.push_back(ReviewJob::Backfill { limit: 10 });
            q.progress.running = true;
        }
        worker.drain("/r").await;
        let progress = worker.progress("/r").unwrap();
        assert!(!progress.running);
        assert_eq!((progress.done, progress.total), (2, 2));
        assert!(progress.failures.is_empty());
        assert_eq!(store.reviewed_shas("/r").await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn f_21_33_los_fallos_quedan_listados_para_reintentar() {
        let (worker, store) = worker("no es json");
        {
            let mut queues = worker.lock();
            let q = queues.entry("/r".into()).or_default();
            q.jobs.push_back(ReviewJob::Shas(vec!["c1".into()]));
            q.progress.running = true;
        }
        worker.drain("/r").await;
        let progress = worker.progress("/r").unwrap();
        assert_eq!(progress.failures.len(), 1);
        assert_eq!(progress.failures[0].sha, "c1");
        assert!(store.reviewed_shas("/r").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn f_21_34_la_tanda_publica_las_notas_si_esta_activado() {
        use arka_core::memory::application::external_publish::NotePublisher;
        use arka_core::memory::application::fakes::{FakeSink, InMemoryOutbox};

        let store = Arc::new(InMemoryInsightStore::default());
        let sink = Arc::new(FakeSink::available());
        let publisher = Arc::new(NotePublisher::new(
            store.clone(),
            Arc::new(InMemoryOutbox::default()),
            sink.clone(),
            Arc::new(FixedClock(chrono::Utc::now())),
            "/home/ana".into(),
        ));
        publisher.set_enabled("/r", true).await.unwrap();
        let service = Arc::new(
            CommitReviewService::new(
                Arc::new(FakeCommitLog {
                    main: Some("main".into()),
                    commits: vec![commit("c2"), commit("c1")],
                    diff: "diff --git a/src/a.rs b/src/a.rs\n+x\n".into(),
                }),
                store.clone(),
                Arc::new(FakeInsightModel::new(true, r#"{"summary":"ok"}"#)),
                Arc::new(FixedClock(chrono::Utc::now())),
                "/home/ana".into(),
            )
            .with_publisher(publisher),
        );
        let worker = CommitReviewWorker::new(service);
        {
            let mut queues = worker.lock();
            let q = queues.entry("/r".into()).or_default();
            q.jobs.push_back(ReviewJob::Backfill { limit: 10 });
            q.progress.running = true;
        }
        worker.drain("/r").await;
        assert_eq!(sink.published.lock().unwrap().len(), 2);
        assert_eq!(worker.progress("/r").unwrap().done, 2);
    }

    #[tokio::test]
    async fn f_21_33_cancelar_vacia_la_cola() {
        let (worker, store) = worker(r#"{"summary":"ok"}"#);
        {
            let mut queues = worker.lock();
            let q = queues.entry("/r".into()).or_default();
            q.jobs.push_back(ReviewJob::Backfill { limit: 10 });
            q.progress.running = true;
        }
        worker.cancel("/r").unwrap();
        worker.drain("/r").await;
        assert!(store.reviewed_shas("/r").await.unwrap().is_empty());
        assert!(!worker.progress("/r").unwrap().running);
    }
}
