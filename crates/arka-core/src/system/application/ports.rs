//! Puertos de `system` (los implementa `arka-infra`).

use async_trait::async_trait;

use crate::shared::AppResult;
use crate::system::domain::{Os, Volume};

#[async_trait]
pub trait VolumeProbe: Send + Sync {
    /// Unidades y puntos de montaje visibles. Una lista vacía es válida (sistemas sin unidades).
    async fn volumes(&self) -> AppResult<Vec<Volume>>;
}

/// F-43: detección de ejecutables del sistema (solo lectura).
#[async_trait]
pub trait ToolProbe: Send + Sync {
    /// Sistema operativo actual.
    fn os(&self) -> Os;
    /// Ruta del ejecutable `binary` si existe (en `PATH` o ubicaciones habituales).
    async fn locate(&self, binary: &str) -> Option<String>;
    /// Primera salida de `path args…` (stdout o stderr), o `None` si no se pudo ejecutar.
    async fn output(&self, path: &str, args: &[&str]) -> Option<String>;
}

/// F-43: ejecuta un instalador como programa con argumentos (nunca a través de un shell).
#[async_trait]
pub trait ToolInstaller: Send + Sync {
    /// Ejecuta `program args…`. Un código de salida distinto de 0 es un error con la salida.
    async fn install(&self, program: &str, args: &[String]) -> AppResult<()>;
}
