//! F-21.34: publicación opcional de las notas de commits en Engram (ADR-0015).
//!
//! Guardar la nota en local nunca depende de Engram: aquí solo se encola en la bandeja y se
//! envía en segundo plano. Sin Engram, o con la opción desactivada, no se hace nada.

use std::sync::Arc;

use arka_contract::{CommitInsightDto, EngramPublishStatusDto};
use async_trait::async_trait;

use super::ports::{
    BackgroundCommitReviewer, CommitInsightStore, KnowledgeSink, NoteOutbox, ReviewJob, SinkStatus,
};
use crate::memory::domain::external_note::{ENGRAM_TARGET, external_note, next_attempt_at};
use crate::memory::domain::redaction::SecretsPolicy;
use crate::shared::{AppResult, Clock, Ctx, DomainError, Handler};

/// Publicaciones que se envían como mucho en una pasada.
const BATCH: u32 = 50;
/// Notas locales que se consideran al publicar las existentes.
const MAX_EXISTING: u32 = 5_000;

/// Servicio compartido por los handlers y la cola de revisión.
pub struct NotePublisher {
    store: Arc<dyn CommitInsightStore>,
    outbox: Arc<dyn NoteOutbox>,
    sink: Arc<dyn KnowledgeSink>,
    clock: Arc<dyn Clock>,
    policy: SecretsPolicy,
}

impl NotePublisher {
    pub fn new(
        store: Arc<dyn CommitInsightStore>,
        outbox: Arc<dyn NoteOutbox>,
        sink: Arc<dyn KnowledgeSink>,
        clock: Arc<dyn Clock>,
        home: String,
    ) -> Self {
        Self {
            store,
            outbox,
            sink,
            clock,
            policy: SecretsPolicy::new(home),
        }
    }

    fn now(&self) -> i64 {
        self.clock.now().timestamp()
    }

    /// Tras guardar una nota: si la publicación está activa, la encola. Nunca falla.
    pub async fn note_saved(&self, repo: &str, insight: &CommitInsightDto) {
        if !self
            .outbox
            .publish_enabled(repo, ENGRAM_TARGET)
            .await
            .unwrap_or(false)
        {
            return;
        }
        if let Some(note) = external_note(insight, &self.policy) {
            let _ = self
                .outbox
                .enqueue(repo, ENGRAM_TARGET, &note, self.now())
                .await;
        }
    }

    /// Envía lo pendiente. Si Engram no está disponible, no gasta intentos: las notas esperan.
    pub async fn drain(&self, repo: &str, ctx: &Ctx) -> AppResult<u32> {
        if !self.outbox.publish_enabled(repo, ENGRAM_TARGET).await? {
            return Ok(0);
        }
        let due = self
            .outbox
            .due(repo, ENGRAM_TARGET, self.now(), BATCH)
            .await?;
        if due.is_empty() || !self.sink.status().await.is_available() {
            return Ok(0);
        }
        let mut published = 0;
        for entry in due {
            if ctx.is_cancelled() {
                break;
            }
            match self.sink.publish(repo, &entry.note).await {
                Ok(()) => {
                    self.outbox
                        .mark_published(repo, ENGRAM_TARGET, &entry.note.sha, self.now())
                        .await?;
                    published += 1;
                }
                Err(e) => {
                    let attempts = entry.attempts + 1;
                    self.outbox
                        .mark_failed(
                            repo,
                            ENGRAM_TARGET,
                            &entry.note.sha,
                            attempts,
                            next_attempt_at(attempts, self.now()),
                            &e.message,
                        )
                        .await?;
                }
            }
        }
        Ok(published)
    }

    pub async fn status(&self, repo: &str) -> AppResult<EngramPublishStatusDto> {
        let (state, host, reason) = match self.sink.status().await {
            SinkStatus::NotDetected => ("not-detected", None, None),
            SinkStatus::Unreachable { host, reason } => ("unreachable", host, Some(reason)),
            SinkStatus::Available { host } => ("available", host, None),
        };
        let counts = self.outbox.counts(repo, ENGRAM_TARGET).await?;
        let known = self.outbox.known(repo, ENGRAM_TARGET).await?;
        let unpublished = self
            .store
            .insights(repo, MAX_EXISTING, None)
            .await?
            .iter()
            .filter(|i| !known.contains(&i.sha))
            .filter(|i| external_note(i, &self.policy).is_some())
            .count() as u32;
        Ok(EngramPublishStatusDto {
            repo: repo.into(),
            state: state.into(),
            endpoint_host: host,
            reason,
            publishing: self.outbox.publish_enabled(repo, ENGRAM_TARGET).await?,
            pending: counts.pending,
            published: counts.published,
            failed: counts.failed,
            unpublished,
            last_error: self.outbox.last_error(repo, ENGRAM_TARGET).await?,
        })
    }

    /// Activar exige que Engram esté disponible; desactivar siempre se puede.
    pub async fn set_enabled(&self, repo: &str, enabled: bool) -> AppResult<()> {
        if enabled && !self.sink.status().await.is_available() {
            return Err(unavailable());
        }
        self.outbox
            .set_publish_enabled(repo, ENGRAM_TARGET, enabled)
            .await
    }

    /// Encola las notas locales que aún no están en la bandeja (y, si se pide, las fallidas).
    pub async fn publish_existing(&self, repo: &str, retry_failed: bool) -> AppResult<u32> {
        if !self.outbox.publish_enabled(repo, ENGRAM_TARGET).await? {
            return Err(DomainError::new(
                "memory.engram.disabled",
                "Activa primero la publicación en Engram",
            ));
        }
        let now = self.now();
        let mut queued = if retry_failed {
            self.outbox.retry_failed(repo, ENGRAM_TARGET, now).await?
        } else {
            0
        };
        let known = self.outbox.known(repo, ENGRAM_TARGET).await?;
        for insight in self.store.insights(repo, MAX_EXISTING, None).await? {
            if known.contains(&insight.sha) {
                continue;
            }
            if let Some(note) = external_note(&insight, &self.policy) {
                self.outbox.enqueue(repo, ENGRAM_TARGET, &note, now).await?;
                queued += 1;
            }
        }
        Ok(queued)
    }
}

fn unavailable() -> DomainError {
    DomainError::new(
        "memory.engram.unavailable",
        "Engram no está disponible: inícialo en Herramientas → Engram o configura ENGRAM_HTTP_URL",
    )
}

// ───────────────────────────── Handlers CQRS ─────────────────────────────

/// F-21.34: estado de la publicación. Si Engram responde y hay notas esperando, las envía.
pub struct EngramPublishStatusHandler {
    publisher: Arc<NotePublisher>,
    worker: Arc<dyn BackgroundCommitReviewer>,
}

impl EngramPublishStatusHandler {
    pub fn new(publisher: Arc<NotePublisher>, worker: Arc<dyn BackgroundCommitReviewer>) -> Self {
        Self { publisher, worker }
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryEngramPublishStatus> for EngramPublishStatusHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemoryEngramPublishStatus,
        _ctx: &Ctx,
    ) -> AppResult<EngramPublishStatusDto> {
        let status = self.publisher.status(&msg.repo).await?;
        if status.publishing && status.state == "available" && status.pending > 0 {
            let _ = self.worker.enqueue(&msg.repo, ReviewJob::Publish);
        }
        Ok(status)
    }
}

/// F-21.34: activa o desactiva la publicación en Engram.
pub struct SetEngramPublishHandler {
    publisher: Arc<NotePublisher>,
}

impl SetEngramPublishHandler {
    pub fn new(publisher: Arc<NotePublisher>) -> Self {
        Self { publisher }
    }
}

#[async_trait]
impl Handler<arka_contract::MemorySetEngramPublish> for SetEngramPublishHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemorySetEngramPublish,
        _ctx: &Ctx,
    ) -> AppResult<()> {
        self.publisher.set_enabled(&msg.repo, msg.enabled).await
    }
}

/// F-21.34: encola las notas existentes (y las fallidas, si se pide) y las envía en segundo plano.
pub struct PublishCommitNotesHandler {
    publisher: Arc<NotePublisher>,
    worker: Arc<dyn BackgroundCommitReviewer>,
}

impl PublishCommitNotesHandler {
    pub fn new(publisher: Arc<NotePublisher>, worker: Arc<dyn BackgroundCommitReviewer>) -> Self {
        Self { publisher, worker }
    }
}

#[async_trait]
impl Handler<arka_contract::MemoryPublishCommitNotes> for PublishCommitNotesHandler {
    async fn handle(
        &self,
        msg: arka_contract::MemoryPublishCommitNotes,
        _ctx: &Ctx,
    ) -> AppResult<()> {
        self.publisher
            .publish_existing(&msg.repo, msg.retry_failed)
            .await?;
        self.worker.enqueue(&msg.repo, ReviewJob::Publish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::application::fakes::{
        FakeSink, InMemoryInsightStore, InMemoryOutbox, ManualReviewer,
    };
    use crate::memory::domain::external_note::MAX_ATTEMPTS;
    use crate::shared::FixedClock;
    use arka_contract::{
        MemoryEngramPublishStatus, MemoryPublishCommitNotes, MemorySetEngramPublish,
    };

    const REPO: &str = "/repo";

    struct Fixture {
        store: Arc<InMemoryInsightStore>,
        outbox: Arc<InMemoryOutbox>,
        sink: Arc<FakeSink>,
        publisher: Arc<NotePublisher>,
    }

    fn fixture(sink: FakeSink) -> Fixture {
        let store = Arc::new(InMemoryInsightStore::default());
        let outbox = Arc::new(InMemoryOutbox::default());
        let sink = Arc::new(sink);
        let publisher = Arc::new(NotePublisher::new(
            store.clone(),
            outbox.clone(),
            sink.clone(),
            Arc::new(FixedClock::at("2026-12-18T10:00:00Z")),
            "/home/ana".into(),
        ));
        Fixture {
            store,
            outbox,
            sink,
            publisher,
        }
    }

    fn insight(sha: &str) -> CommitInsightDto {
        CommitInsightDto {
            sha: sha.into(),
            short_sha: sha.chars().take(7).collect(),
            subject: format!("feat: {sha}"),
            summary: "Resumen.".into(),
            model: "m".into(),
            ..CommitInsightDto::default()
        }
    }

    fn run<T>(f: impl std::future::Future<Output = T>) -> T {
        futures::executor::block_on(f)
    }

    #[test]
    fn f_21_34_sin_engram_no_se_encola_ni_se_publica_nada() {
        let f = fixture(FakeSink::not_detected());
        run(async {
            f.publisher.note_saved(REPO, &insight("a")).await;
            assert_eq!(f.publisher.drain(REPO, &Ctx::default()).await.unwrap(), 0);
            let status = f.publisher.status(REPO).await.unwrap();
            assert_eq!(status.state, "not-detected");
            assert!(!status.publishing);
            assert_eq!(status.pending, 0);
        });
        assert!(f.outbox.rows_of(REPO, ENGRAM_TARGET).is_empty());
        assert!(f.sink.published.lock().unwrap().is_empty());
    }

    #[test]
    fn f_21_34_no_se_activa_si_engram_no_esta_disponible() {
        let f = fixture(FakeSink::not_detected());
        let err = run(f.publisher.set_enabled(REPO, true)).unwrap_err();
        assert_eq!(err.code, "memory.engram.unavailable");
        // Desactivar siempre se puede.
        run(f.publisher.set_enabled(REPO, false)).unwrap();
    }

    #[test]
    fn f_21_34_con_la_opcion_activa_publica_con_clave_estable() {
        let f = fixture(FakeSink::available());
        run(async {
            f.publisher.set_enabled(REPO, true).await.unwrap();
            f.publisher.note_saved(REPO, &insight("abc123456")).await;
            assert_eq!(f.publisher.drain(REPO, &Ctx::default()).await.unwrap(), 1);
        });
        let published = f.sink.published.lock().unwrap().clone();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].0, REPO);
        assert_eq!(published[0].1.key, "arka/commit/abc123456");
        let status = run(f.publisher.status(REPO)).unwrap();
        assert_eq!((status.pending, status.published), (0, 1));
    }

    #[test]
    fn f_21_34_engram_caido_las_notas_esperan_sin_gastar_intentos() {
        let f = fixture(FakeSink::available());
        run(f.publisher.set_enabled(REPO, true)).unwrap();
        f.sink.set_status(SinkStatus::Unreachable {
            host: Some("127.0.0.1:7437".into()),
            reason: "sin respuesta".into(),
        });
        run(async {
            for sha in ["a", "b", "c"] {
                f.publisher.note_saved(REPO, &insight(sha)).await;
            }
            assert_eq!(f.publisher.drain(REPO, &Ctx::default()).await.unwrap(), 0);
        });
        let rows = f.outbox.rows_of(REPO, ENGRAM_TARGET);
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .all(|r| r.attempts == 0 && r.status == "pending")
        );

        // Vuelve: se publican las 3 sin duplicados.
        f.sink.set_status(SinkStatus::Available { host: None });
        assert_eq!(run(f.publisher.drain(REPO, &Ctx::default())).unwrap(), 3);
        assert_eq!(run(f.publisher.drain(REPO, &Ctx::default())).unwrap(), 0);
        assert_eq!(f.sink.published.lock().unwrap().len(), 3);
    }

    #[test]
    fn f_21_34_un_error_al_publicar_reintenta_con_espera_y_acaba_fallida() {
        let f = fixture(FakeSink::available());
        run(f.publisher.set_enabled(REPO, true)).unwrap();
        run(f.publisher.note_saved(REPO, &insight("a")));
        f.sink.fail(Some("HTTP 500"));
        run(f.publisher.drain(REPO, &Ctx::default())).unwrap();
        let row = f.outbox.rows_of(REPO, ENGRAM_TARGET)[0].clone();
        assert_eq!(row.attempts, 1);
        assert_eq!(row.status, "pending");
        assert!(row.next_at > 0);
        // No vuelve a intentarlo antes de tiempo.
        run(f.publisher.drain(REPO, &Ctx::default())).unwrap();
        assert_eq!(f.outbox.rows_of(REPO, ENGRAM_TARGET)[0].attempts, 1);

        // Al agotar los intentos queda fallida, con el motivo, y se puede reintentar.
        run(f
            .outbox
            .mark_failed(REPO, ENGRAM_TARGET, "a", MAX_ATTEMPTS, None, "HTTP 500"))
        .unwrap();
        let status = run(f.publisher.status(REPO)).unwrap();
        assert_eq!(status.failed, 1);
        assert_eq!(status.last_error.as_deref(), Some("HTTP 500"));
        f.sink.fail(None);
        run(f.publisher.publish_existing(REPO, true)).unwrap();
        assert_eq!(run(f.publisher.drain(REPO, &Ctx::default())).unwrap(), 1);
    }

    #[test]
    fn f_21_34_publicar_existentes_encola_solo_lo_que_falta() {
        let f = fixture(FakeSink::available());
        run(async {
            for sha in ["a", "b"] {
                f.store.save_insight(REPO, &insight(sha)).await.unwrap();
            }
            let mut empty = insight("vacio");
            empty.model.clear();
            f.store.save_insight(REPO, &empty).await.unwrap();

            // Sin activar no se publica nada.
            assert_eq!(
                f.publisher
                    .publish_existing(REPO, false)
                    .await
                    .unwrap_err()
                    .code,
                "memory.engram.disabled"
            );
            f.publisher.set_enabled(REPO, true).await.unwrap();
            assert_eq!(f.publisher.status(REPO).await.unwrap().unpublished, 2);
            assert_eq!(f.publisher.publish_existing(REPO, false).await.unwrap(), 2);
            assert_eq!(f.publisher.publish_existing(REPO, false).await.unwrap(), 0);
            assert_eq!(f.publisher.status(REPO).await.unwrap().unpublished, 0);
        });
    }

    #[test]
    fn f_21_34_handlers_encolan_el_envio_en_segundo_plano() {
        let f = fixture(FakeSink::available());
        let worker = Arc::new(ManualReviewer::default());
        let status_handler = EngramPublishStatusHandler::new(f.publisher.clone(), worker.clone());
        let set_handler = SetEngramPublishHandler::new(f.publisher.clone());
        let publish_handler = PublishCommitNotesHandler::new(f.publisher.clone(), worker.clone());
        let ctx = Ctx::default();
        run(async {
            set_handler
                .handle(
                    MemorySetEngramPublish {
                        repo: REPO.into(),
                        enabled: true,
                    },
                    &ctx,
                )
                .await
                .unwrap();
            f.store.save_insight(REPO, &insight("a")).await.unwrap();
            publish_handler
                .handle(
                    MemoryPublishCommitNotes {
                        repo: REPO.into(),
                        retry_failed: false,
                    },
                    &ctx,
                )
                .await
                .unwrap();
            let status = status_handler
                .handle(MemoryEngramPublishStatus { repo: REPO.into() }, &ctx)
                .await
                .unwrap();
            assert_eq!(status.pending, 1);
        });
        let jobs = worker.jobs.lock().unwrap().clone();
        assert_eq!(
            jobs,
            vec![
                (REPO.to_string(), ReviewJob::Publish),
                (REPO.to_string(), ReviewJob::Publish)
            ]
        );
    }
}
