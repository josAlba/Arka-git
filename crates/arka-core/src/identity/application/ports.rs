//! Puertos de `identity` (F-20).

use arka_contract::{IdentityProfileDto, SigningFormat};
use async_trait::async_trait;

use crate::shared::AppResult;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitIdentity {
    pub user_name: Option<String>,
    pub email: Option<String>,
    pub signing_key: Option<String>,
    pub signing_format: Option<SigningFormat>,
    pub sign_by_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityConfig {
    pub local: GitIdentity,
    pub global: GitIdentity,
}

#[async_trait]
pub trait IdentityConfigGateway: Send + Sync {
    async fn read(&self, repo: &str) -> AppResult<IdentityConfig>;
    /// Identidad global del sistema, sin depender de un repositorio abierto (F-20.6).
    async fn read_global(&self) -> AppResult<GitIdentity> {
        Ok(self.read(".").await?.global)
    }
    /// Escribe `user.name`, `user.email` y la firma en la configuración **local** del repo.
    async fn write_local(&self, repo: &str, profile: &IdentityProfileDto) -> AppResult<()>;
    /// Escribe la identidad en `git config --global` (F-20.1).
    async fn write_global(&self, profile: &IdentityProfileDto) -> AppResult<()>;
    async fn remote_urls(&self, repo: &str) -> AppResult<Vec<String>>;
    /// Home del usuario para expandir `~` en las reglas de ruta (F-20.3).
    fn home_dir(&self) -> Option<String> {
        None
    }
}

pub trait IdGenerator: Send + Sync {
    fn next_id(&self) -> String;
}
