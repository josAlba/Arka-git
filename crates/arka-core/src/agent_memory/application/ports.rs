//! Puerto hacia Engram (lo implementa `arka-infra` con su API HTTP local y su CLI).

use arka_contract::EngramObservationDto;
use async_trait::async_trait;

use crate::shared::AppResult;

/// Binario de Engram localizado en el equipo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngramInstall {
    pub path: String,
    pub version: Option<String>,
}

#[async_trait]
pub trait EngramGateway: Send + Sync {
    /// Base del servicio HTTP (`http://127.0.0.1:7437`).
    fn endpoint(&self) -> String;
    /// Binario instalado, si lo hay.
    async fn install(&self) -> Option<EngramInstall>;
    /// Versión que anuncia el servicio si responde a `/health`.
    async fn health(&self) -> Option<String>;
    /// Proyecto que Engram resuelve para la carpeta `dir`.
    async fn project_for(&self, dir: &str) -> AppResult<Option<String>>;
    /// Observaciones más recientes (`project = None` = todos los proyectos).
    async fn recent(
        &self,
        project: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<EngramObservationDto>>;
    /// Búsqueda de texto completo.
    async fn search(
        &self,
        query: &str,
        project: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<EngramObservationDto>>;
    /// Arranca el servicio en segundo plano y espera a que responda.
    async fn start(&self) -> AppResult<()>;
}
