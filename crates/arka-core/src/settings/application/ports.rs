//! Puertos de `settings`.
//!
//! - Ajustes de la app: solo un `DocumentStore<AppSettingsDto>` (shared); ver
//!   [`super::handlers::SettingsStore`].
//! - F-39: configuración de git y herramientas externas ([`GitConfigGateway`]).

use async_trait::async_trait;

use crate::settings::domain::git_config::{ConfigKey, ConfigLevel, ToolKind};
use crate::shared::AppResult;

/// F-39: `git config` y `git difftool|mergetool` a través del binario de git (nunca se editan
/// los archivos `.gitconfig` directamente).
#[async_trait]
pub trait GitConfigGateway: Send + Sync {
    /// Salida cruda de `git config <nivel> --list --show-origin -z` (vacía si no hay archivo).
    async fn list(&self, level: ConfigLevel, repo: Option<&str>) -> AppResult<String>;
    /// `git config <nivel> <clave> <valor>`.
    async fn set(
        &self,
        level: ConfigLevel,
        repo: Option<&str>,
        key: &ConfigKey,
        value: &str,
    ) -> AppResult<()>;
    /// `git config <nivel> --unset-all <clave>`.
    async fn unset(&self, level: ConfigLevel, repo: Option<&str>, key: &ConfigKey)
    -> AppResult<()>;
    /// Valor efectivo (`git config --get <clave>`); `None` si no está definida.
    async fn get(&self, repo: Option<&str>, key: &str) -> AppResult<Option<String>>;
    /// Salida de `git difftool|mergetool --tool-help`.
    async fn tool_help(&self, kind: ToolKind, repo: Option<&str>) -> AppResult<String>;
    /// Primer padre del commit o el árbol vacío si es un commit raíz.
    async fn parent_of(&self, repo: &str, commit: &str) -> AppResult<String>;
    /// Lanza `git <args>` en `repo` como proceso aparte, sin esperar a que termine.
    async fn launch(&self, repo: &str, args: &[String]) -> AppResult<()>;
}

/// F-42.8: registro de «arrancar con el sistema» en el SO (LaunchAgent, registro de Windows,
/// `.desktop` de autostart en Linux).
#[async_trait]
pub trait AutostartPort: Send + Sync {
    async fn set_enabled(&self, enabled: bool) -> AppResult<()>;
}
