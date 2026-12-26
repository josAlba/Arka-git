//! F-21.33: casos de uso de la revisión de commits con IA (ADR-0012).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use arka_contract::{
    CommitInsightDto, CommitReviewPlanDto, CommitReviewStatusDto, CommitTimelineDto,
    CommitTimelineItemDto,
};
use async_trait::async_trait;

use super::external_publish::NotePublisher;
use super::ports::{
    BackgroundCommitReviewer, CommitInfo, CommitInsightStore, CommitLog, InsightModel, ReviewJob,
    ReviewProgress,
};
use crate::memory::domain::commit_review::{
    AUTO_WINDOW, DIFF_BUDGET_BYTES, InsightMeta, MAX_BACKFILL, ReviewMode, ReviewSettings,
    build_prompt, empty_insight, estimate, insight_dto, parse_insight, prepare_diff, review_mode,
    select_auto, select_backfill,
};
use crate::memory::domain::module_map::modules_for_paths;
use crate::shared::ai::SecretsPolicy;
use crate::shared::{AppResult, Clock, Ctx, DomainError, Handler};

/// Veces que la revisión automática insiste en un commit cuya respuesta no se entiende (por sesión).
const MAX_AUTO_ATTEMPTS: u32 = 2;

/// ¿El modelo llegó a responder (y a cobrar) aunque su respuesta no sirva?
fn answered(error: &DomainError) -> bool {
    matches!(
        error.code.as_str(),
        "ai.truncated" | "ai.refused" | "ai.reasoning-only" | "ai.empty-response"
    )
}

fn not_configured() -> DomainError {
    DomainError::new(
        "ai.not-configured",
        "Configura un proveedor de IA para revisar commits",
    )
}

/// Servicio compartido por los handlers y la cola en segundo plano.
pub struct CommitReviewService {
    log: Arc<dyn CommitLog>,
    store: Arc<dyn CommitInsightStore>,
    model: Arc<dyn InsightModel>,
    clock: Arc<dyn Clock>,
    home: String,
    /// F-21.34: publicación opcional en Engram.
    publisher: Option<Arc<NotePublisher>>,
    /// Serializa leer-modificar-guardar los ajustes: los tocan el usuario y la cola.
    settings_lock: futures::lock::Mutex<()>,
    /// Respuestas inservibles por (repositorio, commit) en automático.
    failed: Mutex<HashMap<(String, String), u32>>,
}

impl CommitReviewService {
    pub fn new(
        log: Arc<dyn CommitLog>,
        store: Arc<dyn CommitInsightStore>,
        model: Arc<dyn InsightModel>,
        clock: Arc<dyn Clock>,
        home: String,
    ) -> Self {
        Self {
            log,
            store,
            model,
            clock,
            home,
            publisher: None,
            settings_lock: futures::lock::Mutex::new(()),
            failed: Mutex::default(),
        }
    }

    async fn update_settings(
        &self,
        repo: &str,
        change: impl FnOnce(&mut ReviewSettings) + Send,
    ) -> AppResult<()> {
        let _guard = self.settings_lock.lock().await;
        let mut settings = self.store.review_settings(repo).await?;
        change(&mut settings);
        self.store.save_review_settings(repo, &settings).await
    }

    fn failed(&self) -> MutexGuard<'_, HashMap<(String, String), u32>> {
        self.failed.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// F-21.34: encola cada nota guardada para publicarla fuera (si está activado).
    pub fn with_publisher(mut self, publisher: Arc<NotePublisher>) -> Self {
        self.publisher = Some(publisher);
        self
    }

    /// F-21.34: envía las notas pendientes. Un fallo de Engram nunca se propaga.
    pub async fn publish_pending(&self, repo: &str, ctx: &Ctx) -> u32 {
        match &self.publisher {
            Some(publisher) => publisher.drain(repo, ctx).await.unwrap_or(0),
            None => 0,
        }
    }

    async fn saved(&self, repo: &str, note: &CommitInsightDto) {
        if let Some(publisher) = &self.publisher {
            publisher.note_saved(repo, note).await;
        }
    }

    fn today(&self) -> String {
        self.clock.now().format("%Y-%m-%d").to_string()
    }

    async fn main_branch(&self, repo: &str) -> AppResult<String> {
        self.log.main_branch(repo).await?.ok_or_else(|| {
            DomainError::new(
                "memory.commit-review.no-main",
                "No se encontró la rama principal (origin/HEAD, main, master o trunk)",
            )
        })
    }

    pub async fn status(
        &self,
        repo: &str,
        progress: Option<ReviewProgress>,
    ) -> AppResult<CommitReviewStatusDto> {
        let settings = self.store.review_settings(repo).await?;
        let notes = self.store.reviewed_shas(repo).await?.len() as u64;
        let main_branch = self.log.main_branch(repo).await.ok().flatten();
        let progress = progress.unwrap_or_default();
        let day = self.today();
        Ok(CommitReviewStatusDto {
            repo: repo.into(),
            auto_enabled: settings.auto,
            enabled_at: settings
                .enabled_at
                .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0).map(|d| d.to_rfc3339())),
            daily_limit: settings.daily_limit,
            used_today: settings.used_on(&day),
            ai_configured: self.model.describe().await.is_some(),
            main_branch,
            notes,
            running: progress.running,
            done: progress.done,
            total: progress.total,
            current: progress.current,
            failures: progress.failures,
            message: progress.message,
        })
    }

    pub async fn set_auto(
        &self,
        repo: &str,
        auto: bool,
        daily_limit: Option<u32>,
    ) -> AppResult<()> {
        if auto && self.model.describe().await.is_none() {
            return Err(not_configured());
        }
        let now = self.clock.now().timestamp();
        self.update_settings(repo, |settings| {
            settings.set_auto(auto, now);
            if let Some(limit) = daily_limit {
                settings.set_daily_limit(limit);
            }
        })
        .await
    }

    pub async fn ensure_ready(&self) -> AppResult<()> {
        self.model
            .describe()
            .await
            .map(drop)
            .ok_or_else(not_configured)
    }

    pub async fn plan(&self, repo: &str, limit: u32) -> AppResult<CommitReviewPlanDto> {
        let branch = self.main_branch(repo).await?;
        let (commits, already) = self.backfill(repo, &branch, limit).await?;
        let (bytes, tokens) = estimate(&commits);
        let described = self.model.describe().await;
        Ok(CommitReviewPlanDto {
            repo: repo.into(),
            branch,
            commits: commits.iter().map(CommitInfo::to_ref).collect(),
            already_reviewed: already,
            estimated_bytes: bytes,
            estimated_tokens: tokens,
            provider: described.as_ref().map(|d| d.0.clone()),
            model: described.map(|d| d.1),
        })
    }

    async fn backfill(
        &self,
        repo: &str,
        branch: &str,
        limit: u32,
    ) -> AppResult<(Vec<CommitInfo>, u32)> {
        let reviewed = self.store.reviewed_shas(repo).await?;
        let limit = limit.clamp(1, MAX_BACKFILL);
        let window = (limit as usize + reviewed.len()).min(MAX_BACKFILL as usize * 4) as u32;
        let main = self.log.first_parent(repo, branch, window).await?;
        Ok(select_backfill(&main, &reviewed, limit))
    }

    /// Commits que la cola debe revisar para un trabajo.
    pub async fn pending(&self, repo: &str, job: &ReviewJob) -> AppResult<Vec<CommitInfo>> {
        match job {
            ReviewJob::Auto => {
                let settings = self.store.review_settings(repo).await?;
                if !settings.auto {
                    return Ok(Vec::new());
                }
                let mut reviewed = self.store.reviewed_shas(repo).await?;
                reviewed.extend(
                    self.failed()
                        .iter()
                        .filter(|((r, _), n)| r == repo && **n >= MAX_AUTO_ATTEMPTS)
                        .map(|((_, sha), _)| sha.clone()),
                );
                let head = self.log.first_parent(repo, "HEAD", AUTO_WINDOW).await?;
                Ok(select_auto(&head, &reviewed, &settings, &self.today()))
            }
            ReviewJob::Backfill { limit } => {
                let branch = self.main_branch(repo).await?;
                Ok(self.backfill(repo, &branch, *limit).await?.0)
            }
            ReviewJob::Shas(shas) => self.log.commits(repo, shas).await,
            ReviewJob::Publish => Ok(Vec::new()),
        }
    }

    /// Revisa un commit y guarda su nota. En automático consume la cuota del día en cuanto el modelo
    /// responde, se entienda o no: es lo que se paga.
    pub async fn review_one(
        &self,
        repo: &str,
        commit: &CommitInfo,
        auto: bool,
        ctx: &Ctx,
    ) -> AppResult<CommitInsightDto> {
        let now = self.clock.now();
        let reviewed_at = now.to_rfc3339();
        let mode = review_mode(commit);
        if mode == ReviewMode::Skip {
            let note = empty_insight(commit, &reviewed_at);
            self.store.save_insight(repo, &note).await?;
            self.saved(repo, &note).await;
            return Ok(note);
        }
        let settings = self.store.review_settings(repo).await?;
        let day = self.today();
        if auto && settings.remaining(&day) == 0 {
            return Err(DomainError::new(
                "memory.commit-review.quota",
                format!(
                    "Se alcanzó el tope diario de {} commits revisados",
                    settings.daily_limit
                ),
            ));
        }
        let policy = SecretsPolicy::new(self.home.clone());
        let diff = if mode == ReviewMode::Full {
            let raw = self
                .log
                .diff(repo, &commit.sha, DIFF_BUDGET_BYTES * 4)
                .await?;
            Some(prepare_diff(&raw, &policy, DIFF_BUDGET_BYTES))
        } else {
            None
        };
        let language = self.model.language().await;
        let prompt = build_prompt(commit, diff.as_ref(), &policy, language);
        if ctx.is_cancelled() {
            return Err(DomainError::new("memory.cancelled", "Revisión cancelada"));
        }
        let reply = self.model.complete(prompt, ctx).await;
        if auto && reply.as_ref().err().is_none_or(answered) {
            self.update_settings(repo, |s| s.consume(&day, 1)).await?;
        }
        let parsed = match &reply {
            Ok((text, _)) => parse_insight(text),
            Err(e) => Err(e.clone()),
        };
        if auto {
            let key = (repo.to_string(), commit.sha.clone());
            match &parsed {
                Ok(_) => drop(self.failed().remove(&key)),
                Err(e) if reply.is_ok() || answered(e) => {
                    *self.failed().entry(key).or_default() += 1;
                }
                Err(_) => {}
            }
        }
        let (parsed, (_, model)) = (parsed?, reply?);
        let note = insight_dto(
            commit,
            parsed,
            InsightMeta {
                model: &model,
                reviewed_at: &reviewed_at,
                truncated: diff.as_ref().is_some_and(|d| d.truncated),
                partial: mode == ReviewMode::Summary,
            },
        );
        self.store.save_insight(repo, &note).await?;
        self.saved(repo, &note).await;
        Ok(note)
    }

    pub async fn insights(
        &self,
        repo: &str,
        limit: u32,
        path: Option<&str>,
    ) -> AppResult<Vec<CommitInsightDto>> {
        self.store
            .insights(repo, limit.clamp(1, MAX_BACKFILL), path)
            .await
    }

    pub async fn timeline(&self, repo: &str, limit: u32) -> AppResult<CommitTimelineDto> {
        let branch = self.main_branch(repo).await?;
        let commits = self
            .log
            .first_parent(repo, &branch, limit.clamp(1, MAX_BACKFILL))
            .await?;
        let mut notes: BTreeMap<String, CommitInsightDto> = self
            .store
            .insights(repo, MAX_BACKFILL * 4, None)
            .await?
            .into_iter()
            .map(|n| (n.sha.clone(), n))
            .collect();
        let items = commits
            .into_iter()
            .map(|commit| CommitTimelineItemDto {
                modules: modules_for_paths(&commit.paths),
                note: notes.remove(&commit.sha),
                commit: commit.to_ref(),
            })
            .collect();
        Ok(CommitTimelineDto {
            repo: repo.into(),
            branch,
            items,
        })
    }
}

// ───────────────────────────── Handlers CQRS ─────────────────────────────

/// Declara un handler que solo necesita el servicio (un struct por mensaje, constitución IV).
macro_rules! service_handler {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        pub struct $name {
            service: Arc<CommitReviewService>,
        }

        impl $name {
            pub fn new(service: Arc<CommitReviewService>) -> Self {
                Self { service }
            }
        }
    };
}

/// Declara un handler que además habla con la cola en segundo plano.
macro_rules! queue_handler {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        pub struct $name {
            service: Arc<CommitReviewService>,
            worker: Arc<dyn BackgroundCommitReviewer>,
        }

        impl $name {
            pub fn new(
                service: Arc<CommitReviewService>,
                worker: Arc<dyn BackgroundCommitReviewer>,
            ) -> Self {
                Self { service, worker }
            }
        }
    };
}

service_handler!(
    /// Query: notas de la IA sobre los commits.
    CommitNotesHandler
);
service_handler!(
    /// Query: línea de tiempo de commits revisados.
    CommitTimelineHandler
);
service_handler!(
    /// Query: qué se revisaría y cuánto costaría.
    CommitReviewPlanHandler
);
queue_handler!(
    /// Query: estado de la revisión (incluido el progreso de la cola).
    CommitReviewStatusHandler
);
queue_handler!(
    /// Command: encola la revisión de commits.
    ReviewCommitsHandler
);
queue_handler!(
    /// Command: activa o desactiva la revisión automática.
    SetCommitReviewHandler
);

/// Command: cancela la revisión en curso.
pub struct CancelCommitReviewHandler {
    worker: Arc<dyn BackgroundCommitReviewer>,
}

impl CancelCommitReviewHandler {
    pub fn new(worker: Arc<dyn BackgroundCommitReviewer>) -> Self {
        Self { worker }
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryCommitNotes> for CommitNotesHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemoryCommitNotes,
        _ctx: &Ctx,
    ) -> AppResult<Vec<CommitInsightDto>> {
        self.service
            .insights(&msg.repo, msg.limit, msg.path.as_deref())
            .await
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryCommitTimeline> for CommitTimelineHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemoryCommitTimeline,
        _ctx: &Ctx,
    ) -> AppResult<CommitTimelineDto> {
        self.service.timeline(&msg.repo, msg.limit).await
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryCommitReviewPlan> for CommitReviewPlanHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemoryCommitReviewPlan,
        _ctx: &Ctx,
    ) -> AppResult<CommitReviewPlanDto> {
        self.service.plan(&msg.repo, msg.limit).await
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryCommitReviewStatus> for CommitReviewStatusHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemoryCommitReviewStatus,
        _ctx: &Ctx,
    ) -> AppResult<CommitReviewStatusDto> {
        let progress = self.worker.progress(&msg.repo);
        self.service.status(&msg.repo, progress).await
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryReviewCommits> for ReviewCommitsHandler {
    async fn handle(&self, msg: arka_contract::MemoryReviewCommits, _ctx: &Ctx) -> AppResult<()> {
        self.service.ensure_ready().await?;
        let job = if msg.shas.is_empty() {
            ReviewJob::Backfill { limit: msg.limit }
        } else {
            ReviewJob::Shas(msg.shas)
        };
        self.worker.enqueue(&msg.repo, job)
    }
}

#[async_trait]
impl Handler<arka_contract::MemorySetCommitReview> for SetCommitReviewHandler {
    async fn handle(&self, msg: arka_contract::MemorySetCommitReview, _ctx: &Ctx) -> AppResult<()> {
        let repo = msg.repo.clone();
        let auto = msg.auto;
        self.service
            .set_auto(&msg.repo, msg.auto, msg.daily_limit)
            .await?;
        // #415: un fallo de la cola se informa en vez de perderse en silencio.
        if auto {
            // Revisa ya lo que haya llegado desde la activación (normalmente nada).
            self.worker.enqueue(&repo, ReviewJob::Auto)
        } else {
            self.worker.cancel(&repo)
        }
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryCancelCommitReview> for CancelCommitReviewHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemoryCancelCommitReview,
        _ctx: &Ctx,
    ) -> AppResult<()> {
        self.worker.cancel(&msg.repo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::application::fakes::{
        FakeCommitLog, FakeInsightModel, InMemoryInsightStore, ManualReviewer,
    };
    use crate::shared::FixedClock;
    use arka_contract::{
        MemoryCommitReviewPlan, MemoryCommitReviewStatus, MemoryCommitTimeline,
        MemoryReviewCommits, MemorySetCommitReview,
    };

    const REPO: &str = "/repo";
    const OK_JSON: &str = r#"{"summary":"Añade la cola","intent":"Revisar en segundo plano","decisions":["un hilo por repo"],"risks":["sin límite de memoria"]}"#;

    fn commit(sha: &str, ts: i64, path: &str) -> CommitInfo {
        CommitInfo {
            sha: sha.into(),
            subject: format!("feat: {sha}"),
            author: "Ana".into(),
            date: "2026-12-10T10:00:00Z".into(),
            timestamp: ts,
            parents: 1,
            paths: vec![path.into()],
            insertions: 5,
            deletions: 1,
            ..CommitInfo::default()
        }
    }

    struct Fixture {
        service: Arc<CommitReviewService>,
        store: Arc<InMemoryInsightStore>,
        model: Arc<FakeInsightModel>,
        log: Arc<FakeCommitLog>,
    }

    fn fixture(configured: bool, reply: &str) -> Fixture {
        let log = Arc::new(FakeCommitLog {
            main: Some("main".into()),
            commits: vec![
                commit("c3", 1_765_400_000, "crates/core/src/memory/a.rs"),
                commit("c2", 1_765_300_000, "crates/ui/src/screens/m.rs"),
                commit("c1", 1_765_200_000, "README.md"),
            ],
            diff: "diff --git a/.env b/.env\n+SECRET=1\ndiff --git a/src/a.rs b/src/a.rs\n+fn a() {}\n".into(),
        });
        let store = Arc::new(InMemoryInsightStore::default());
        let model = Arc::new(FakeInsightModel::new(configured, reply));
        let clock = Arc::new(FixedClock(
            chrono::DateTime::parse_from_rfc3339("2026-12-10T12:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        ));
        let service = Arc::new(CommitReviewService::new(
            log.clone(),
            store.clone(),
            model.clone(),
            clock,
            "/home/ana".into(),
        ));
        Fixture {
            service,
            store,
            model,
            log,
        }
    }

    fn ctx() -> Ctx {
        Ctx::default()
    }

    #[test]
    fn f_21_33_revisa_un_commit_y_guarda_la_nota_inferida() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let c = f.log.commits[0].clone();
            let note = f.service.review_one(REPO, &c, false, &ctx()).await.unwrap();
            assert_eq!(note.summary, "Añade la cola");
            assert_eq!(note.risks, vec!["sin límite de memoria"]);
            assert_eq!(note.model, "fake-model");
            let prompt = f.model.prompts.lock().unwrap()[0].messages[0]
                .content
                .clone();
            assert!(!prompt.contains("SECRET=1"), "el .env no sale del equipo");
            assert!(prompt.contains("fn a()"));
            assert_eq!(f.store.reviewed_shas(REPO).await.unwrap().len(), 1);
        });
    }

    #[test]
    fn f_21_34_engram_caido_no_hace_fallar_la_revision_ni_gasta_cuota() {
        use crate::memory::application::external_publish::NotePublisher;
        use crate::memory::application::fakes::{FakeSink, InMemoryOutbox};
        use crate::memory::application::ports::SinkStatus;
        use crate::memory::domain::external_note::ENGRAM_TARGET;
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let outbox = Arc::new(InMemoryOutbox::default());
            let sink = Arc::new(FakeSink::available());
            let publisher = Arc::new(NotePublisher::new(
                f.store.clone(),
                outbox.clone(),
                sink.clone(),
                Arc::new(FixedClock::at("2026-12-10T12:00:00Z")),
                "/home/ana".into(),
            ));
            publisher.set_enabled(REPO, true).await.unwrap();
            sink.set_status(SinkStatus::Unreachable {
                host: None,
                reason: "parado".into(),
            });
            let service = CommitReviewService::new(
                f.log.clone(),
                f.store.clone(),
                f.model.clone(),
                Arc::new(FixedClock::at("2026-12-10T12:00:00Z")),
                "/home/ana".into(),
            )
            .with_publisher(publisher);
            f.service.set_auto(REPO, true, Some(5)).await.unwrap();

            let c = f.log.commits[0].clone();
            service.review_one(REPO, &c, true, &ctx()).await.unwrap();
            assert_eq!(service.publish_pending(REPO, &ctx()).await, 0);

            // La nota está en local, la cuota solo cuenta la IA y la publicación espera.
            assert_eq!(f.store.reviewed_shas(REPO).await.unwrap().len(), 1);
            let settings = f.store.review_settings(REPO).await.unwrap();
            assert_eq!(settings.used, 1);
            let rows = outbox.rows_of(REPO, ENGRAM_TARGET);
            assert_eq!(rows.len(), 1);
            assert_eq!((rows[0].status.as_str(), rows[0].attempts), ("pending", 0));

            sink.set_status(SinkStatus::Available { host: None });
            assert_eq!(service.publish_pending(REPO, &ctx()).await, 1);
            assert!(
                service
                    .pending(REPO, &ReviewJob::Publish)
                    .await
                    .unwrap()
                    .is_empty()
            );
        });
    }

    #[test]
    fn f_21_33_respuesta_invalida_no_guarda_nada() {
        futures::executor::block_on(async {
            let f = fixture(true, "lo siento");
            let c = f.log.commits[0].clone();
            let err = f
                .service
                .review_one(REPO, &c, false, &ctx())
                .await
                .unwrap_err();
            assert_eq!(err.code, "memory.commit-review.unparseable");
            assert!(f.store.reviewed_shas(REPO).await.unwrap().is_empty());
        });
    }

    /// La respuesta se paga aunque no se entienda: sin contarla, cada indexado la repetiría sin fin.
    #[test]
    fn f_21_33_una_respuesta_invalida_gasta_cuota_y_deja_de_reintentarse() {
        futures::executor::block_on(async {
            let f = fixture(true, "lo siento");
            f.service.set_auto(REPO, true, Some(10)).await.unwrap();
            let mut settings = f.store.review_settings(REPO).await.unwrap();
            settings.enabled_at = Some(1_765_350_000);
            f.store.save_review_settings(REPO, &settings).await.unwrap();
            for attempt in 1..=MAX_AUTO_ATTEMPTS {
                let pending = f.service.pending(REPO, &ReviewJob::Auto).await.unwrap();
                assert_eq!(pending.len(), 1);
                let err = f.service.review_one(REPO, &pending[0], true, &ctx()).await;
                assert_eq!(err.unwrap_err().code, "memory.commit-review.unparseable");
                let status = f.service.status(REPO, None).await.unwrap();
                assert_eq!(status.used_today, attempt);
            }
            assert!(
                f.service
                    .pending(REPO, &ReviewJob::Auto)
                    .await
                    .unwrap()
                    .is_empty()
            );
            // Pedirlo a mano sigue siendo posible.
            let by_hand = ReviewJob::Shas(vec!["c3".into()]);
            assert_eq!(f.service.pending(REPO, &by_hand).await.unwrap().len(), 1);
        });
    }

    /// Los ajustes que el usuario cambia mientras la IA responde no se pierden al anotar la cuota.
    #[test]
    fn f_21_33_anotar_la_cuota_no_pisa_los_ajustes_cambiados_mientras_tanto() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            f.service.set_auto(REPO, true, Some(5)).await.unwrap();
            let mut changed = f.store.review_settings(REPO).await.unwrap();
            changed.set_daily_limit(9);
            changed.set_auto(false, 0);
            let (store, during) = (f.store.clone(), changed.clone());
            *f.model.on_complete.lock().unwrap() = Some(Box::new(move || {
                // Otro hilo, como la petición de la UI.
                let (store, during) = (store.clone(), during.clone());
                std::thread::spawn(move || {
                    futures::executor::block_on(store.save_review_settings(REPO, &during)).unwrap();
                })
                .join()
                .unwrap();
            }));
            let c = f.log.commits[0].clone();
            f.service.review_one(REPO, &c, true, &ctx()).await.unwrap();
            let after = f.store.review_settings(REPO).await.unwrap();
            assert_eq!((after.daily_limit, after.auto, after.used), (9, false, 1));
        });
    }

    #[test]
    fn f_21_33_commit_vacio_no_llama_a_la_ia() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let mut c = commit("e", 1, "x");
            c.paths.clear();
            c.insertions = 0;
            c.deletions = 0;
            f.service.review_one(REPO, &c, true, &ctx()).await.unwrap();
            assert!(f.model.prompts.lock().unwrap().is_empty());
        });
    }

    #[test]
    fn f_21_33_el_automatico_consume_cuota_y_para_al_llegar_al_tope() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            f.service.set_auto(REPO, true, Some(1)).await.unwrap();
            let c = f.log.commits[0].clone();
            f.service.review_one(REPO, &c, true, &ctx()).await.unwrap();
            let c2 = f.log.commits[1].clone();
            let err = f
                .service
                .review_one(REPO, &c2, true, &ctx())
                .await
                .unwrap_err();
            assert_eq!(err.code, "memory.commit-review.quota");
            let status = f.service.status(REPO, None).await.unwrap();
            assert_eq!(status.used_today, 1);
            assert!(status.auto_enabled);
        });
    }

    #[test]
    fn f_21_33_sin_ia_no_se_activa_ni_se_encola() {
        futures::executor::block_on(async {
            let f = fixture(false, OK_JSON);
            let err = f.service.set_auto(REPO, true, None).await.unwrap_err();
            assert_eq!(err.code, "ai.not-configured");
            let worker = Arc::new(ManualReviewer::default());
            let queue = ReviewCommitsHandler::new(f.service.clone(), worker.clone());
            let msg = MemoryReviewCommits {
                repo: REPO.into(),
                limit: 10,
                shas: vec![],
            };
            assert!(queue.handle(msg, &ctx()).await.is_err());
            assert!(worker.jobs.lock().unwrap().is_empty());
            let status = CommitReviewStatusHandler::new(f.service.clone(), worker.clone())
                .handle(MemoryCommitReviewStatus { repo: REPO.into() }, &ctx())
                .await
                .unwrap();
            assert!(!status.ai_configured);
        });
    }

    #[test]
    fn f_21_33_el_plan_estima_y_salta_los_revisados() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let c = f.log.commits[0].clone();
            f.service.review_one(REPO, &c, false, &ctx()).await.unwrap();
            let plan = CommitReviewPlanHandler::new(f.service.clone())
                .handle(
                    MemoryCommitReviewPlan {
                        repo: REPO.into(),
                        limit: 10,
                    },
                    &ctx(),
                )
                .await
                .unwrap();
            assert_eq!(plan.branch, "main");
            assert_eq!(plan.already_reviewed, 1);
            assert_eq!(plan.commits.len(), 2);
            assert!(plan.estimated_tokens > 0);
            assert_eq!(plan.model.as_deref(), Some("fake-model"));
        });
    }

    #[test]
    fn f_21_33_encola_historial_o_reintento() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let worker = Arc::new(ManualReviewer::default());
            let queue = ReviewCommitsHandler::new(f.service.clone(), worker.clone());
            queue
                .handle(
                    MemoryReviewCommits {
                        repo: REPO.into(),
                        limit: 20,
                        shas: vec![],
                    },
                    &ctx(),
                )
                .await
                .unwrap();
            queue
                .handle(
                    MemoryReviewCommits {
                        repo: REPO.into(),
                        limit: 1,
                        shas: vec!["c2".into()],
                    },
                    &ctx(),
                )
                .await
                .unwrap();
            assert_eq!(
                *worker.jobs.lock().unwrap(),
                vec![
                    (REPO.to_string(), ReviewJob::Backfill { limit: 20 }),
                    (REPO.to_string(), ReviewJob::Shas(vec!["c2".into()])),
                ]
            );
        });
    }

    #[test]
    fn f_21_33_activar_encola_automatico_y_desactivar_cancela() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let worker = Arc::new(ManualReviewer::default());
            let queue = SetCommitReviewHandler::new(f.service.clone(), worker.clone());
            let set = |auto| MemorySetCommitReview {
                repo: REPO.into(),
                auto,
                daily_limit: None,
            };
            queue.handle(set(true), &ctx()).await.unwrap();
            queue.handle(set(false), &ctx()).await.unwrap();
            assert_eq!(
                *worker.jobs.lock().unwrap(),
                vec![(REPO.to_string(), ReviewJob::Auto)]
            );
            assert_eq!(*worker.cancelled.lock().unwrap(), vec![REPO.to_string()]);
        });
    }

    /// Cola de revisión que no puede arrancar (p. ej. sin hilos disponibles).
    struct BrokenReviewer;

    impl BackgroundCommitReviewer for BrokenReviewer {
        fn enqueue(&self, _repo: &str, _job: ReviewJob) -> AppResult<()> {
            crate::shared::fail("memory.review-queue", "cola no disponible")
        }
        fn cancel(&self, _repo: &str) -> AppResult<()> {
            crate::shared::fail("memory.review-queue", "cola no disponible")
        }
        fn progress(
            &self,
            _repo: &str,
        ) -> Option<crate::memory::application::ports::ReviewProgress> {
            None
        }
    }

    /// #415 (auditoría, hallazgo 9): activar/desactivar la revisión automática propaga el fallo
    /// de la cola en vez de ignorarlo.
    #[test]
    fn audit_415_activar_o_desactivar_propaga_el_fallo_de_la_cola() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let queue = SetCommitReviewHandler::new(f.service.clone(), Arc::new(BrokenReviewer));
            for auto in [true, false] {
                let err = queue
                    .handle(
                        MemorySetCommitReview {
                            repo: REPO.into(),
                            auto,
                            daily_limit: None,
                        },
                        &ctx(),
                    )
                    .await
                    .unwrap_err();
                assert_eq!(err.code, "memory.review-queue");
            }
        });
    }

    #[test]
    fn f_21_33_automatico_solo_lo_nuevo_desde_la_activacion() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            // Activación (12:00 del 10-12) posterior a todos los commits del fake: nada pendiente.
            f.service.set_auto(REPO, true, None).await.unwrap();
            assert!(
                f.service
                    .pending(REPO, &ReviewJob::Auto)
                    .await
                    .unwrap()
                    .is_empty()
            );
            let backfill = f
                .service
                .pending(REPO, &ReviewJob::Backfill { limit: 2 })
                .await
                .unwrap();
            assert_eq!(backfill.len(), 2);
        });
    }

    #[test]
    fn f_21_33_la_linea_de_tiempo_une_commits_notas_y_modulos() {
        futures::executor::block_on(async {
            let f = fixture(true, OK_JSON);
            let c = f.log.commits[0].clone();
            f.service.review_one(REPO, &c, false, &ctx()).await.unwrap();
            let timeline = CommitTimelineHandler::new(f.service.clone())
                .handle(
                    MemoryCommitTimeline {
                        repo: REPO.into(),
                        limit: 10,
                    },
                    &ctx(),
                )
                .await
                .unwrap();
            assert_eq!(timeline.items.len(), 3);
            assert!(timeline.items[0].note.is_some());
            assert!(timeline.items[1].note.is_none());
            assert_eq!(timeline.items[0].modules, vec!["core::memory"]);
        });
    }
}
