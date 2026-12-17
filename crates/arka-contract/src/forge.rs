//! Integraciones con forjas (F-23).

use crate::RemoteRepositoryDto;
use serde::{Deserialize, Serialize};

/// F-23: forja con API soportada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForgeKind {
    Github,
    Gitlab,
    Bitbucket,
}

/// F-23.1: cuenta conectada. Nunca incluye el token (vive en el llavero).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAccountDto {
    /// `forja:host:login`.
    pub id: String,
    pub kind: ForgeKind,
    pub host: String,
    pub login: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    /// Usuario de la API (email de Atlassian en Bitbucket).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_user: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ForgeAccounts;
message!(ForgeAccounts, "forge.accounts", Query, Vec<ForgeAccountDto>);

/// F-23.1: verifica el token y conecta la cuenta.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectForge {
    pub kind: ForgeKind,
    /// Host propio (GitHub Enterprise, GitLab autogestionado). Vacío = el público.
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub auth_user: Option<String>,
    pub token: String,
}
message!(ConnectForge, "forge.connect", Command, ForgeAccountDto);

impl std::fmt::Debug for ConnectForge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectForge")
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("auth_user", &self.auth_user)
            .field("token", &"***")
            .finish()
    }
}

/// F-23.1: desconecta la cuenta y borra su token del llavero.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectForge {
    pub id: String,
}
message!(DisconnectForge, "forge.disconnect", Command, ());

/// F-23.3: repositorios de la cuenta que coinciden con la búsqueda (y públicos si `query` ≥ 3).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeRepositories {
    pub account_id: String,
    #[serde(default)]
    pub query: String,
}
message!(
    ForgeRepositories,
    "forge.repositories",
    Query,
    Vec<RemoteRepositoryDto>
);
