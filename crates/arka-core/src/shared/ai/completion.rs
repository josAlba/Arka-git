//! Puerto de completado de IA y tipos de petición/respuesta compartidos entre contextos.

use arka_contract::{AiModelDto, AiProviderKind};
use async_trait::async_trait;

use super::PromptMessages;
use crate::shared::{AppResult, Ctx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRequest {
    pub model: String,
    pub system: String,
    pub messages: PromptMessages,
    pub max_tokens: u32,
    /// Cuánto puede razonar el modelo antes de responder (los no razonadores lo ignoran).
    pub effort: ReasoningEffort,
}

/// Esfuerzo de razonamiento pedido al proveedor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReasoningEffort {
    /// Según el tamaño de la respuesta: bajo para respuestas cortas, medio para el resto.
    #[default]
    Auto,
    /// Bajo siempre: tareas largas donde importa más que el modelo empiece a responder pronto.
    Low,
}

impl ReasoningEffort {
    /// Nivel para la API (`low` | `medium`) según el límite de tokens de la respuesta.
    pub fn level(self, max_tokens: u32) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Auto if max_tokens <= 1024 => "low",
            Self::Auto => "medium",
        }
    }
}

/// Texto generado y el modelo que lo generó según el proveedor (p. ej. el modelo concreto al que enruta
/// `openrouter/free`), si lo informa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completed {
    pub text: String,
    pub model: Option<String>,
    /// El proveedor cortó la respuesta por el límite de tokens: al texto le falta el final.
    pub truncated: bool,
}

/// Puerto único para todos los proveedores. Sin estado: la clave llega en cada llamada.
#[async_trait]
pub trait AiCompletionPort: Send + Sync {
    fn kind(&self) -> AiProviderKind;
    /// Emite los fragmentos por `ctx` (streaming) y devuelve el texto completo. Respeta `ctx.is_cancelled()`.
    async fn complete(&self, req: CompletionRequest, api_key: &str, ctx: &Ctx)
    -> AppResult<String>;
    /// #222: como `complete`, informando además del modelo que respondió (si el proveedor lo dice).
    async fn complete_reporting(
        &self,
        req: CompletionRequest,
        api_key: &str,
        ctx: &Ctx,
    ) -> AppResult<Completed> {
        self.complete(req, api_key, ctx)
            .await
            .map(|text| Completed {
                text,
                model: None,
                truncated: false,
            })
    }
    async fn list_models(&self, api_key: &str) -> AppResult<Vec<AiModelDto>>;
}
