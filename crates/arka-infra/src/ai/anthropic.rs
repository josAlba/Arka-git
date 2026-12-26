//! Claude por HTTP directo (Messages API con streaming SSE y thinking adaptativo).

use arka_contract::{AiModelDto, AiProviderKind};
use arka_core::assistant::application::ports::{AiCompletionPort, Completed, CompletionRequest};
use arka_core::shared::{AppResult, Ctx, DomainError};
use async_trait::async_trait;
use serde_json::{Value, json};

use super::openai::role;
use super::{
    cancellable, error_message, for_each_sse, http_client, http_error, send, transport_error,
};

pub const ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const LABEL: &str = "Anthropic";

/// Modelos que admiten el fallback de servidor ante rechazos (refusal).
pub const FALLBACK_MODELS: &[&str] = &[
    "claude-fable-5-2",
    "claude-fable-5-1",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
];
/// Beta necesaria para `fallbacks`.
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

#[derive(Clone)]
pub struct AnthropicProvider {
    base_url: String,
    client: AppResult<reqwest::Client>,
}

impl Default for AnthropicProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl AnthropicProvider {
    pub fn new() -> Self {
        Self {
            base_url: ANTHROPIC_BASE_URL.into(),
            client: http_client(),
        }
    }

    /// Cambia la URL base (tests con servidor local).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        api_key: &str,
    ) -> AppResult<reqwest::RequestBuilder> {
        Ok(crate::http::require(&self.client)?
            .request(method, format!("{}{path}", self.base_url))
            .header("x-api-key", api_key)
            .header("anthropic-version", ANTHROPIC_VERSION))
    }

    pub fn uses_fallback(model: &str) -> bool {
        FALLBACK_MODELS.contains(&model)
    }

    /// Cuerpo de la petición: el thinking adaptativo consume parte de `max_tokens`, así que se deja margen.
    pub fn body(req: &CompletionRequest) -> Value {
        let mut body = json!({
            "model": req.model,
            "max_tokens": req.max_tokens.saturating_mul(4).max(8000),
            "system": req.system,
            "messages": req.messages.iter().map(|m| json!({"role": role(m.role), "content": m.content})).collect::<Vec<_>>(),
            "stream": true,
            "thinking": {"type": "adaptive"},
            "output_config": {"effort": req.effort.level(req.max_tokens)},
        });
        if Self::uses_fallback(&req.model) {
            body["fallbacks"] = json!("default");
        }
        body
    }
}

/// Error enviado dentro del stream (`event: error`).
fn stream_error(event: &Value) -> DomainError {
    let kind = event
        .pointer("/error/type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let status = match kind {
        "authentication_error" | "permission_error" => 401,
        "not_found_error" => 404,
        "rate_limit_error" => 429,
        "overloaded_error" | "api_error" => 529,
        _ => 0,
    };
    http_error(status, LABEL, error_message(event).as_deref())
}

#[async_trait]
impl AiCompletionPort for AnthropicProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Anthropic
    }

    async fn complete(
        &self,
        req: CompletionRequest,
        api_key: &str,
        ctx: &Ctx,
    ) -> AppResult<String> {
        self.complete_reporting(req, api_key, ctx)
            .await
            .map(|c| c.text)
    }

    async fn complete_reporting(
        &self,
        req: CompletionRequest,
        api_key: &str,
        ctx: &Ctx,
    ) -> AppResult<Completed> {
        let mut http = self
            .request(reqwest::Method::POST, "/v1/messages", api_key)?
            .header("content-type", "application/json")
            .header("accept", "text/event-stream");
        if Self::uses_fallback(&req.model) {
            http = http.header("anthropic-beta", FALLBACK_BETA);
        }
        let http = http.body(Self::body(&req).to_string());
        let resp = send(ctx, http, LABEL).await?;
        let mut text = String::new();
        let mut stop_reason: Option<String> = None;
        let mut model: Option<String> = None;
        for_each_sse(ctx, resp, LABEL, |data| {
            let Ok(event) = serde_json::from_str::<Value>(data) else {
                return Ok(false);
            };
            match event.get("type").and_then(Value::as_str) {
                Some("content_block_delta") => {
                    // solo texto como respuesta; el `thinking_delta` va por su canal (progreso)
                    match event.pointer("/delta/type").and_then(Value::as_str) {
                        Some("text_delta") => {
                            if let Some(t) = event.pointer("/delta/text").and_then(Value::as_str)
                                && !t.is_empty()
                            {
                                text.push_str(t);
                                ctx.emit(t);
                            }
                        }
                        Some("thinking_delta") => {
                            if let Some(t) =
                                event.pointer("/delta/thinking").and_then(Value::as_str)
                                && !t.is_empty()
                            {
                                ctx.emit_thinking(t);
                            }
                        }
                        _ => {}
                    }
                }
                Some("message_start") => {
                    // modelo que responde de verdad (con fallback de servidor puede no ser el pedido)
                    model = event
                        .pointer("/message/model")
                        .and_then(Value::as_str)
                        .filter(|m| !m.is_empty())
                        .map(str::to_string);
                }
                Some("message_delta") => {
                    if let Some(r) = event.pointer("/delta/stop_reason").and_then(Value::as_str) {
                        stop_reason = Some(r.to_string());
                    }
                }
                Some("message_stop") => return Ok(true),
                Some("error") => return Err(stream_error(&event)),
                _ => {}
            }
            Ok(false)
        })
        .await?;
        if stop_reason.as_deref() == Some("refusal") {
            return Err(DomainError::new(
                "ai.refused",
                "Claude ha rechazado esta petición",
            ));
        }
        if text.trim().is_empty() && stop_reason.as_deref() == Some("max_tokens") {
            return Err(DomainError::new(
                "ai.truncated",
                "Claude agotó el límite de tokens antes de responder",
            ));
        }
        if text.trim().is_empty() {
            return Err(DomainError::new(
                "ai.empty-response",
                "Claude no devolvió texto",
            ));
        }
        Ok(Completed {
            text,
            model,
            truncated: matches!(
                stop_reason.as_deref(),
                Some("max_tokens" | "model_context_window_exceeded")
            ),
        })
    }

    async fn list_models(&self, api_key: &str) -> AppResult<Vec<AiModelDto>> {
        let ctx = Ctx::default();
        let mut models = Vec::new();
        let mut after: Option<String> = None;
        // paginado: `has_more` + `last_id`; tope de páginas por seguridad
        for _ in 0..20 {
            let path = match &after {
                Some(id) => format!("/v1/models?limit=1000&after_id={id}"),
                None => "/v1/models?limit=1000".to_string(),
            };
            let resp = send(
                &ctx,
                self.request(reqwest::Method::GET, &path, api_key)?,
                LABEL,
            )
            .await?;
            let body: Value = cancellable(&ctx, resp.json())
                .await?
                .map_err(|e| transport_error(&e, LABEL))?;
            for m in body
                .get("data")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(id) = m.get("id").and_then(Value::as_str) else {
                    continue;
                };
                models.push(AiModelDto {
                    id: id.to_string(),
                    name: m
                        .get("display_name")
                        .and_then(Value::as_str)
                        .unwrap_or(id)
                        .to_string(),
                    context_length: m.get("max_input_tokens").and_then(Value::as_u64),
                });
            }
            let more = body
                .get("has_more")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match body.get("last_id").and_then(Value::as_str) {
                Some(last) if more => after = Some(last.to_string()),
                _ => break,
            }
        }
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::ChatRole;
    use arka_core::assistant::application::ports::PromptMessage;
    use arka_core::assistant::application::ports::ReasoningEffort;

    fn req(model: &str, max_tokens: u32) -> CompletionRequest {
        CompletionRequest {
            model: model.into(),
            system: "sys".into(),
            messages: vec![PromptMessage {
                role: ChatRole::User,
                content: "hola".into(),
            }]
            .into(),
            max_tokens,
            effort: Default::default(),
        }
    }

    #[test]
    fn cuerpo_con_thinking_adaptativo_y_esfuerzo_segun_max_tokens() {
        let b = AnthropicProvider::body(&req("claude-x", 100));
        assert_eq!(b["max_tokens"], 8000);
        assert_eq!(b["thinking"], json!({"type": "adaptive"}));
        assert_eq!(b["output_config"], json!({"effort": "low"}));
        assert_eq!(b["messages"], json!([{"role": "user", "content": "hola"}]));
        assert!(b.get("fallbacks").is_none());
        let b = AnthropicProvider::body(&req("claude-opus-5-5", 4096));
        assert_eq!(b["max_tokens"], 16384);
        assert_eq!(b["output_config"], json!({"effort": "medium"}));
        assert_eq!(b["fallbacks"], "default");
    }

    #[test]
    fn f_41_esfuerzo_bajo_aunque_la_respuesta_sea_larga() {
        let mut r = req("claude-opus-4-8", 6000);
        r.effort = ReasoningEffort::Low;
        assert_eq!(
            AnthropicProvider::body(&r)["output_config"],
            json!({"effort": "low"})
        );
    }
}
