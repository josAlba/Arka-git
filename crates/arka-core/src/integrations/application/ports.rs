//! Puerto `ForgeApi`: API HTTP de GitHub, GitLab y Bitbucket (F-23).

use async_trait::async_trait;

use crate::github::domain::repository::RemoteRepository;
use crate::integrations::domain::{Forge, ForgeAccount, ForgeUser};
use crate::shared::{AppResult, DocumentStore};

/// Petición autenticada contra una forja: el token nunca sale de este valor.
#[derive(Clone)]
pub struct ForgeAuth<'a> {
    pub forge: Forge,
    pub host: &'a str,
    /// Usuario de la API (email de Atlassian en Bitbucket).
    pub auth_user: Option<&'a str>,
    pub token: &'a str,
}

#[async_trait]
pub trait ForgeApi: Send + Sync {
    /// F-23.1: valida el token y devuelve el usuario autenticado.
    async fn verify(&self, auth: ForgeAuth<'_>) -> AppResult<ForgeUser>;
    /// F-23.3: repositorios accesibles por la cuenta (más recientes primero).
    async fn own_repositories(
        &self,
        auth: ForgeAuth<'_>,
        query: &str,
    ) -> AppResult<Vec<RemoteRepository>>;
    /// F-23.3: búsqueda de repositorios públicos (lista vacía si la forja no la ofrece).
    async fn search_public(
        &self,
        auth: ForgeAuth<'_>,
        query: &str,
    ) -> AppResult<Vec<RemoteRepository>>;
}

/// Cuentas conectadas (JSON sin secretos).
pub type ForgeAccountsStore = dyn DocumentStore<Vec<ForgeAccount>>;

impl<'a> ForgeAuth<'a> {
    pub fn for_account(account: &'a ForgeAccount, token: &'a str) -> Self {
        Self {
            forge: account.forge,
            host: &account.host,
            auth_user: account.auth_user.as_deref(),
            token,
        }
    }
}
