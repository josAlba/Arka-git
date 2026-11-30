//! Puertos de `identity` (F-20).

use arka_contract::IdentityProfileDto;
use async_trait::async_trait;

use crate::shared::AppResult;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitIdentity {
    pub user_name: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityConfig {
    pub local: GitIdentity,
    pub global: GitIdentity,
}

#[async_trait]
pub trait IdentityConfigGateway: Send + Sync {
    async fn read(&self, repo: &str) -> AppResult<IdentityConfig>;
    /// Escribe `user.name`, `user.email` y la firma en la configuración **local** del repo.
    async fn write_local(&self, repo: &str, profile: &IdentityProfileDto) -> AppResult<()>;
    async fn remote_urls(&self, repo: &str) -> AppResult<Vec<String>>;
}

pub trait IdGenerator: Send + Sync {
    fn next_id(&self) -> String;
}
