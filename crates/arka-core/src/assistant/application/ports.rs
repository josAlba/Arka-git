//! Puertos de `assistant` (F-12, ADR-0004).

use arka_contract::{AiModelDto, AiProviderKind, ChatRole};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptMessage {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<PromptMessage>,
    pub max_tokens: u32,
}

/// Puerto único para todos los proveedores. Sin estado: la clave llega en cada llamada.
#[async_trait]
pub trait AiCompletionPort: Send + Sync {
    fn kind(&self) -> AiProviderKind;
    /// Emite los fragmentos por `ctx` (streaming) y devuelve el texto completo. Respeta `ctx.is_cancelled()`.
    async fn complete(&self, req: CompletionRequest, api_key: &str, ctx: &Ctx) -> AppResult<String>;
    async fn list_models(&self, api_key: &str) -> AppResult<Vec<AiModelDto>>;
}

/// Claves cifradas en el llavero del sistema (nunca en disco en claro ni hacia la UI).
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, key: &str) -> AppResult<Option<String>>;
    async fn set(&self, key: &str, value: &str) -> AppResult<()>;
    async fn delete(&self, key: &str) -> AppResult<()>;
}

/// Texto del repositorio para dar contexto a la IA (lo adapta el composition root desde git).
#[async_trait]
pub trait RepoTextSource: Send + Sync {
    async fn staged_diff(&self, repo: &str) -> AppResult<String>;
    async fn unstaged_diff(&self, repo: &str) -> AppResult<String>;
    async fn commit_patch(&self, repo: &str, hash: &str) -> AppResult<String>;
    async fn file_content(&self, repo: &str, path: &str) -> AppResult<String>;
}

pub fn secret_key(kind: AiProviderKind) -> String {
    let k = match kind {
        AiProviderKind::Openrouter => "openrouter",
        AiProviderKind::Anthropic => "anthropic",
        AiProviderKind::Openai => "openai",
    };
    format!("ai.{k}.apiKey")
}
