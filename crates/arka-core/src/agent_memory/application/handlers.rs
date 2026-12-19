//! Handlers de la memoria de agentes (F-44.1).

use std::sync::Arc;

use arka_contract::{
    EngramObservationDto, EngramObservations, EngramStart, EngramStatus, EngramStatusDto,
};
use async_trait::async_trait;

use crate::agent_memory::application::ports::EngramGateway;
use crate::agent_memory::domain::{effective_limit, newest_first, normalized_query};
use crate::shared::{AppResult, Ctx, DomainError, Handler};

fn not_running() -> DomainError {
    DomainError::new(
        "engram.not-running",
        "El servicio de Engram no responde. Inícialo desde la vista Engram o con «engram run -d».",
    )
}

fn not_installed() -> DomainError {
    DomainError::new(
        "engram.not-installed",
        "Engram no está instalado. Instálalo desde Ajustes → Software de terceros.",
    )
}

/// `engram.status`: instalación, servicio y proyecto del repositorio. Nunca falla por Engram.
pub struct EngramStatusHandler {
    gateway: Arc<dyn EngramGateway>,
}

impl EngramStatusHandler {
    pub fn new(gateway: Arc<dyn EngramGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<EngramStatus> for EngramStatusHandler {
    async fn handle(&self, q: EngramStatus, _ctx: &Ctx) -> AppResult<EngramStatusDto> {
        let install = self.gateway.install().await;
        let health = self.gateway.health().await;
        let running = health.is_some();
        let project = match (running, q.repo.as_deref()) {
            (true, Some(repo)) => self.gateway.project_for(repo).await.ok().flatten(),
            _ => None,
        };
        Ok(EngramStatusDto {
            // Un servicio que responde cuenta como instalado aunque el binario no esté a la vista.
            installed: install.is_some() || running,
            running,
            version: health
                .filter(|v| !v.is_empty())
                .or_else(|| install.and_then(|i| i.version)),
            endpoint: Some(self.gateway.endpoint()),
            project,
        })
    }
}

/// `engram.observations`: recientes o búsqueda, del proyecto del repositorio o de todos.
pub struct EngramObservationsHandler {
    gateway: Arc<dyn EngramGateway>,
}

impl EngramObservationsHandler {
    pub fn new(gateway: Arc<dyn EngramGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<EngramObservations> for EngramObservationsHandler {
    async fn handle(
        &self,
        q: EngramObservations,
        _ctx: &Ctx,
    ) -> AppResult<Vec<EngramObservationDto>> {
        if self.gateway.health().await.is_none() {
            return Err(not_running());
        }
        let limit = effective_limit(q.limit);
        let project = match (q.all_projects, q.repo.as_deref()) {
            (false, Some(repo)) => {
                Some(self.gateway.project_for(repo).await?.ok_or_else(|| {
                    DomainError::new(
                        "engram.no-project",
                        "Engram no reconoce un proyecto para este repositorio",
                    )
                })?)
            }
            _ => None,
        };
        match normalized_query(q.query.as_deref()) {
            // La búsqueda conserva el orden por relevancia de Engram.
            Some(query) => self.gateway.search(&query, project.as_deref(), limit).await,
            None => {
                let mut list = self.gateway.recent(project.as_deref(), limit).await?;
                newest_first(&mut list);
                Ok(list)
            }
        }
    }
}

/// `engram.start`: arranca el servicio si está instalado y aún no responde.
pub struct EngramStartHandler {
    gateway: Arc<dyn EngramGateway>,
}

impl EngramStartHandler {
    pub fn new(gateway: Arc<dyn EngramGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<EngramStart> for EngramStartHandler {
    async fn handle(&self, _c: EngramStart, _ctx: &Ctx) -> AppResult<()> {
        if self.gateway.health().await.is_some() {
            return Ok(());
        }
        if self.gateway.install().await.is_none() {
            return Err(not_installed());
        }
        self.gateway.start().await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::agent_memory::application::fakes::FakeEngram;
    use crate::shared::testing::run;

    fn obs(id: i64, project: &str, title: &str, created_at: &str) -> EngramObservationDto {
        EngramObservationDto {
            id,
            kind: "decision".into(),
            title: title.into(),
            content: format!("**What**: {title}"),
            project: Some(project.into()),
            created_at: created_at.into(),
            revision_count: 1,
            ..Default::default()
        }
    }

    fn engram() -> FakeEngram {
        FakeEngram {
            projects: vec![("/repos/arka".into(), "arka-git".into())],
            observations: vec![
                obs(1, "arka-git", "Usar worktrees", "2026-05-11 06:13:00"),
                obs(2, "otro", "Fix flash", "2026-05-11 12:15:00"),
                obs(3, "arka-git", "Restart wave", "2026-12-15 15:19:00"),
            ],
            ..FakeEngram::installed("3.7.2").running("3.7.2")
        }
    }

    #[test]
    fn f_44_sin_engram_el_estado_es_no_instalado_sin_error() {
        let status = run(
            &EngramStatusHandler::new(Arc::new(FakeEngram::default())),
            EngramStatus {
                repo: Some("/repos/arka".into()),
            },
        )
        .unwrap();
        assert!(!status.installed);
        assert!(!status.running);
        assert!(status.project.is_none());
        assert_eq!(status.endpoint.as_deref(), Some("http://127.0.0.1:7437"));
    }

    #[test]
    fn f_44_estado_con_servicio_y_proyecto_del_repositorio() {
        let status = run(
            &EngramStatusHandler::new(Arc::new(engram())),
            EngramStatus {
                repo: Some("/repos/arka".into()),
            },
        )
        .unwrap();
        assert!(status.installed && status.running);
        assert_eq!(status.version.as_deref(), Some("3.7.2"));
        assert_eq!(status.project.as_deref(), Some("arka-git"));
    }

    #[test]
    fn f_44_instalado_pero_parado_usa_la_version_del_binario() {
        let status = run(
            &EngramStatusHandler::new(Arc::new(FakeEngram::installed("3.1.0"))),
            EngramStatus::default(),
        )
        .unwrap();
        assert!(status.installed);
        assert!(!status.running);
        assert_eq!(status.version.as_deref(), Some("3.1.0"));
    }

    #[test]
    fn f_44_recientes_del_proyecto_del_repositorio_mas_nuevas_primero() {
        let gateway = Arc::new(engram());
        let list = run(
            &EngramObservationsHandler::new(gateway.clone()),
            EngramObservations {
                repo: Some("/repos/arka".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let ids: Vec<_> = list.iter().map(|o| o.id).collect();
        assert_eq!(ids, [3, 1]);
        assert_eq!(gateway.calls.lock().unwrap()[0], "recent:arka-git:50");
    }

    #[test]
    fn f_44_todos_los_proyectos_y_busqueda() {
        let gateway = Arc::new(engram());
        let handler = EngramObservationsHandler::new(gateway.clone());
        let all = run(
            &handler,
            EngramObservations {
                repo: Some("/repos/arka".into()),
                all_projects: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(all.len(), 3);
        let found = run(
            &handler,
            EngramObservations {
                repo: Some("/repos/arka".into()),
                query: Some("  worktrees ".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, 1);
        assert_eq!(
            gateway.calls.lock().unwrap().last().unwrap(),
            "search:worktrees:arka-git"
        );
    }

    #[test]
    fn f_44_errores_claros_sin_servicio_o_sin_proyecto() {
        let stopped = run(
            &EngramObservationsHandler::new(Arc::new(FakeEngram::installed("3"))),
            EngramObservations::default(),
        )
        .unwrap_err();
        assert_eq!(stopped.code, "engram.not-running");
        let unknown = run(
            &EngramObservationsHandler::new(Arc::new(engram())),
            EngramObservations {
                repo: Some("/otra".into()),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(unknown.code, "engram.no-project");
    }

    #[test]
    fn f_44_iniciar_solo_si_esta_instalado_y_parado() {
        let parado = Arc::new(FakeEngram::installed("3"));
        run(&EngramStartHandler::new(parado.clone()), EngramStart).unwrap();
        assert_eq!(*parado.calls.lock().unwrap(), ["start"]);

        let en_marcha = Arc::new(engram());
        run(&EngramStartHandler::new(en_marcha.clone()), EngramStart).unwrap();
        assert!(en_marcha.calls.lock().unwrap().is_empty());

        let err = run(
            &EngramStartHandler::new(Arc::new(FakeEngram::default())),
            EngramStart,
        )
        .unwrap_err();
        assert_eq!(err.code, "engram.not-installed");
    }
}
