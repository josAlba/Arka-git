//! F-21 · Servidor MCP.

use serde::{Deserialize, Serialize};

/// F-21.5: estado del servidor MCP.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatusDto {
    pub enabled: bool,
    pub running: bool,
    pub host: String,
    pub port: Option<u16>,
    pub endpoint: Option<String>,
    pub clients: Vec<McpClientDto>,
    /// Nunca se expone el token completo.
    pub token_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-21.6: cliente MCP conocido.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientDto {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub authorized: bool,
    pub config_path: Option<String>,
    pub last_seen: Option<String>,
}

/// F-21.6: vista previa de la configuración que Arka escribiría para un cliente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientConfigDto {
    pub client: String,
    pub path: String,
    pub content: String,
    pub backup: Option<String>,
    pub written: bool,
    pub guidance: String,
}

/// F-21.5: estado del servidor MCP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStatus;
message!(McpStatus, "mcp.status", Query, McpStatusDto);

/// F-21.6: clientes MCP conocidos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpClients;
message!(McpClients, "mcp.clients", Query, Vec<McpClientDto>);

/// F-21.6: configuración propuesta/escrita para un cliente.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConfigureClient {
    pub client: String,
    #[serde(default)]
    pub repo: Option<String>,
    /// `false` = solo vista previa.
    #[serde(default)]
    pub write: bool,
}
message!(
    McpConfigureClient,
    "mcp.configureClient",
    Command,
    McpClientConfigDto
);

/// F-21.6: activa el servidor MCP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStart;
message!(McpStart, "mcp.start", Command, ());

/// F-21.6: desactiva el servidor y cierra las sesiones abiertas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStop;
message!(McpStop, "mcp.stop", Command, ());

/// F-21.6: revoca un cliente concreto.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpRevokeClient {
    pub client: String,
}
message!(McpRevokeClient, "mcp.revokeClient", Command, ());
