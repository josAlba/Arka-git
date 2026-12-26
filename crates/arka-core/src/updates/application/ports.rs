//! Puerto del updater (lo implementa `src-tauri` con `tauri-plugin-updater`).

use async_trait::async_trait;

use crate::shared::AppResult;
use crate::updates::domain::UpdaterSetup;

/// Release anunciada por el manifiesto (`latest.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRelease {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// Callback de progreso: bytes del trozo recibido y tamaño total si se conoce.
pub type ProgressFn<'a> = &'a (dyn Fn(u64, Option<u64>) + Send + Sync);

#[async_trait]
pub trait UpdaterGateway: Send + Sync {
    /// Versión actual, clave pública compilada y tipo de instalación. Sin red.
    fn setup(&self) -> UpdaterSetup;

    /// Consulta el endpoint. `None` si no anuncia nada más nuevo para esta plataforma.
    async fn latest(&self) -> AppResult<Option<RemoteRelease>>;

    /// Descarga `version`, verifica su firma con la clave pública y la instala. No reinicia: donde
    /// instalar cierra la app (Windows), la deja preparada y la instala [`Self::restart`].
    ///
    /// Errores: `updates.network`, `updates.signature`, `updates.stale`, `updates.install`.
    async fn download_and_install(&self, version: &str, on_chunk: ProgressFn<'_>) -> AppResult<()>;

    /// Operaciones en curso que un reinicio interrumpiría. Sin red.
    fn operations_running(&self) -> usize;

    /// Reinicia la app para aplicar la actualización.
    fn restart(&self) -> AppResult<()>;
}
