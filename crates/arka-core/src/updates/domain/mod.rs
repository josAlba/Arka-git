//! Dominio de `updates`: versiones, configuración del updater y progreso de la descarga.

pub mod progress;
pub mod setup;
pub mod version;

pub use progress::DownloadProgress;
pub use setup::{InstallKind, UpdateAvailability, UpdaterSetup, is_configured_pubkey};
pub use version::AppVersion;
