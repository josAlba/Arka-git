//! Casos de uso de auditoría (F-15): consultar y vaciar el registro.

use std::sync::Arc;

use arka_contract::{AuditEntryDto, AuditLogEntries, AuditOriginDto, ClearAuditLog};
use async_trait::async_trait;
use chrono::SecondsFormat;

use super::ports::AuditTrail;
use crate::audit::domain::{AuditEntry, AuditFilter, AuditOrigin};
use crate::shared::{AppResult, Ctx, Handler};

fn origin_from_dto(origin: AuditOriginDto) -> AuditOrigin {
    match origin {
        AuditOriginDto::Git => AuditOrigin::Git,
        AuditOriginDto::Gh => AuditOrigin::Gh,
    }
}

impl From<AuditEntry> for AuditEntryDto {
    fn from(entry: AuditEntry) -> Self {
        Self {
            id: entry.id,
            at: entry.at.to_rfc3339_opts(SecondsFormat::Millis, true),
            origin: match entry.origin {
                AuditOrigin::Git => AuditOriginDto::Git,
                AuditOrigin::Gh => AuditOriginDto::Gh,
            },
            command: entry.command,
            args: entry.args,
            cwd: entry.cwd,
            duration_ms: entry.duration.as_millis() as u64,
            code: entry.code,
            summary: entry.summary,
            output: entry.output,
            output_truncated: entry.output_truncated,
        }
    }
}

/// `audit.entries`: lista las ejecuciones más recientes primero.
pub struct AuditLogQueryHandler {
    trail: Arc<dyn AuditTrail>,
}

impl AuditLogQueryHandler {
    pub fn new(trail: Arc<dyn AuditTrail>) -> Self {
        Self { trail }
    }
}

#[async_trait]
impl Handler<AuditLogEntries> for AuditLogQueryHandler {
    async fn handle(&self, msg: AuditLogEntries, _ctx: &Ctx) -> AppResult<Vec<AuditEntryDto>> {
        let filter = AuditFilter {
            origin: msg.origin.map(origin_from_dto),
            repo: msg.repo.filter(|r| !r.trim().is_empty()),
            text: msg.text.filter(|t| !t.trim().is_empty()),
        };
        Ok(self
            .trail
            .list(&filter)
            .into_iter()
            .map(AuditEntryDto::from)
            .collect())
    }
}

/// `audit.clear`: vacía el registro en memoria.
pub struct ClearAuditLogHandler {
    trail: Arc<dyn AuditTrail>,
}

impl ClearAuditLogHandler {
    pub fn new(trail: Arc<dyn AuditTrail>) -> Self {
        Self { trail }
    }
}

#[async_trait]
impl Handler<ClearAuditLog> for ClearAuditLogHandler {
    async fn handle(&self, _msg: ClearAuditLog, _ctx: &Ctx) -> AppResult<()> {
        self.trail.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::DateTime;
    use futures::executor::block_on;

    use super::*;
    use crate::audit::application::fakes::FakeAuditTrail;
    use crate::audit::domain::CommandAuditEvent;

    fn entry(id: u64, origin: AuditOrigin, cwd: &str, args: &[&str], output: &str) -> AuditEntry {
        AuditEntry {
            id,
            at: DateTime::parse_from_rfc3339("2026-12-05T10:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            origin,
            command: origin.as_str().into(),
            args: args.iter().map(|a| (*a).into()).collect(),
            cwd: Some(cwd.into()),
            code: 0,
            duration: Duration::from_millis(1234),
            summary: output.into(),
            output: output.into(),
            output_truncated: false,
        }
    }

    #[test]
    fn f_15_la_query_filtra_y_mapea_al_contrato() {
        let trail = Arc::new(FakeAuditTrail::with_entries(vec![
            entry(
                1,
                AuditOrigin::Git,
                "/repos/arka",
                &["status", "--porcelain"],
                " M src/app.rs",
            ),
            entry(
                2,
                AuditOrigin::Gh,
                "/repos/arka",
                &["pr", "list", "--state", "open"],
                "42 feat: login",
            ),
            entry(3, AuditOrigin::Git, "/repos/otro", &["fetch"], "nada nuevo"),
        ]));
        let bus = crate::shared::Bus::new()
            .register::<AuditLogEntries, _>(AuditLogQueryHandler::new(trail));
        let out = block_on(bus.dispatch(
            AuditLogEntries {
                origin: Some(AuditOriginDto::Gh),
                repo: Some("/repos/arka".into()),
                text: Some("PR".into()),
            },
            &Ctx::default(),
        ))
        .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, 2);
        assert_eq!(out[0].origin, AuditOriginDto::Gh);
        assert_eq!(out[0].args, ["pr", "list", "--state", "open"]);
        assert_eq!(out[0].duration_ms, 1234);
        assert_eq!(out[0].at, "2026-12-05T10:00:00.000Z");
    }

    #[test]
    fn f_15_la_query_sin_filtros_devuelve_todo_y_limpiar_vacia() {
        let trail = Arc::new(FakeAuditTrail::with_entries(vec![
            entry(1, AuditOrigin::Git, "/r", &["status"], "a"),
            entry(2, AuditOrigin::Gh, "/r", &["auth"], "b"),
        ]));
        let bus = crate::shared::Bus::new()
            .register::<AuditLogEntries, _>(AuditLogQueryHandler::new(trail.clone()))
            .register::<ClearAuditLog, _>(ClearAuditLogHandler::new(trail.clone()));
        let ctx = Ctx::default();
        let all = block_on(bus.dispatch(AuditLogEntries::default(), &ctx)).unwrap();
        assert_eq!(all.len(), 2);
        block_on(bus.dispatch(ClearAuditLog, &ctx)).unwrap();
        let empty = block_on(bus.dispatch(AuditLogEntries::default(), &ctx)).unwrap();
        assert!(empty.is_empty());
        assert_eq!(trail.clear_count(), 1);
    }

    #[test]
    fn f_15_el_fake_tambien_registra_eventos() {
        let trail = FakeAuditTrail::default();
        trail.record(CommandAuditEvent {
            origin: AuditOrigin::Gh,
            command: "gh".into(),
            args: vec!["--version".into()],
            cwd: None,
            code: 0,
            duration: Duration::from_millis(5),
            stdout: "gh version 2.60.1".into(),
            stderr: String::new(),
        });
        assert_eq!(trail.recorded().len(), 1);
    }
}
