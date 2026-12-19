//! Puertos de `assistant` (F-12, ADR-0004).

use arka_contract::AiProviderKind;
use async_trait::async_trait;

pub use crate::assistant::domain::AiSettingsState;
use crate::shared::AppResult;
pub use crate::shared::ai::{
    AiCompletionPort, Completed, CompletionRequest, Prompt, PromptMessage, PromptMessages,
    ReasoningEffort,
};

/// Claves cifradas en el llavero del sistema (nunca en disco en claro ni hacia la UI).
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, key: &str) -> AppResult<Option<String>>;
    async fn set(&self, key: &str, value: &str) -> AppResult<()>;
    async fn delete(&self, key: &str) -> AppResult<()>;
}

/// Mensaje y metadatos de un commit (F-12.3). El contexto `assistant` no conoce git.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitContext {
    pub summary: String,
    pub body: String,
    pub author: String,
    pub date: String,
    /// Archivos afectados con su estado (`M src/a.ts`), si están disponibles.
    pub files: Vec<String>,
}

/// Texto del repositorio para dar contexto a la IA (lo adapta el composition root desde git).
#[async_trait]
pub trait RepoTextSource: Send + Sync {
    async fn staged_diff(&self, repo: &str) -> AppResult<String>;
    async fn unstaged_diff(&self, repo: &str) -> AppResult<String>;
    /// F-12.7: `git status` porcelana (rama + archivos staged, sin preparar y sin seguimiento).
    async fn working_tree_status(&self, repo: &str) -> AppResult<String>;
    async fn commit_patch(&self, repo: &str, hash: &str) -> AppResult<String>;
    /// F-12.3: mensaje, autor, fecha y archivos del commit.
    async fn commit_context(&self, repo: &str, hash: &str) -> AppResult<CommitContext>;
    /// F-12.4: asuntos de los commits del rango `base..head`.
    async fn commits_between(&self, repo: &str, base: &str, head: &str) -> AppResult<Vec<String>>;
    async fn file_content(&self, repo: &str, path: &str) -> AppResult<String>;
    /// `git diff base...head` para comparar dos ramas.
    async fn branch_diff(&self, repo: &str, base: &str, head: &str) -> AppResult<String>;
    async fn current_branch(&self, repo: &str) -> AppResult<String>;
    /// Asuntos de los commits recientes (`{{commits}}`).
    async fn recent_commits(&self, repo: &str) -> AppResult<String>;
    /// Rutas con conflicto abierto.
    async fn conflicted_files(&self, repo: &str) -> AppResult<Vec<String>>;
    /// Texto de una PR (por número o la de la rama actual) vía `gh`, si está disponible.
    async fn pull_request_text(&self, repo: &str, number: Option<u32>) -> AppResult<String>;
}

/// Ids opacos para prompts e historial (inyectados para tests deterministas).
pub trait ChatIdGenerator: Send + Sync {
    fn next_id(&self) -> String;
}

/// Contexto textual de un conflicto (F-07.3). El contexto `assistant` no conoce git: recibe texto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConflictContext {
    pub path: String,
    pub ours: String,
    pub theirs: String,
    pub base: Option<String>,
    pub ours_label: String,
    pub theirs_label: String,
    pub commit_messages: Vec<String>,
}

/// Fuente de contexto para resolver conflictos; `block = None` pide el archivo completo.
#[async_trait]
pub trait ConflictContextSource: Send + Sync {
    async fn context(
        &self,
        repo: &str,
        path: &str,
        block: Option<u32>,
    ) -> AppResult<ConflictContext>;
    async fn conflicted_files(&self, repo: &str) -> AppResult<Vec<String>>;
}

pub fn secret_key(kind: AiProviderKind) -> String {
    let k = match kind {
        AiProviderKind::Openrouter => "openrouter",
        AiProviderKind::Anthropic => "anthropic",
        AiProviderKind::Openai => "openai",
    };
    format!("ai.{k}.apiKey")
}
