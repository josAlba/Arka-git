//! Proveedores con API compatible con OpenAI (Chat Completions): OpenRouter y OpenAI.

use arka_contract::{AiModelDto, AiProviderKind, ChatRole};
use arka_core::assistant::application::ports::{AiCompletionPort, CompletionRequest};
use arka_core::shared::{AppResult, Ctx, DomainError};
use async_trait::async_trait;
use serde_json::{Value, json};

use super::{
    cancellable, error_message, for_each_sse, http_client, http_error, send, transport_error,
};

pub const OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";
pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

#[derive(Clone)]
pub struct OpenAiCompatibleProvider {
    kind: AiProviderKind,
    label: &'static str,
    base_url: String,
    headers: Vec<(&'static str, &'static str)>,
    client: reqwest::Client,
}

pub(crate) fn role(r: ChatRole) -> &'static str {
    match r {
        ChatRole::User => "user",
        ChatRole::Assistant => "assistant",
    }
}

impl OpenAiCompatibleProvider {
    /// OpenRouter (ADR-0004) con cabeceras de atribución.
    pub fn openrouter() -> Self {
        Self {
            kind: AiProviderKind::Openrouter,
            label: "OpenRouter",
            base_url: OPENROUTER_BASE_URL.into(),
            headers: vec![
                ("HTTP-Referer", "https://github.com/josAlba/Arka-git"),
                ("X-Title", "Arka Git"),
            ],
            client: http_client(),
        }
    }

    pub fn openai() -> Self {
        Self {
            kind: AiProviderKind::Openai,
            label: "OpenAI",
            base_url: OPENAI_BASE_URL.into(),
            headers: Vec::new(),
            client: http_client(),
        }
    }

    /// Cambia la URL base (tests con servidor local, proxies compatibles).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        api_key: &str,
    ) -> reqwest::RequestBuilder {
        let mut r = self
            .client
            .request(method, format!("{}{path}", self.base_url))
            .bearer_auth(api_key);
        for (k, v) in &self.headers {
            r = r.header(*k, *v);
        }
        r
    }

    /// Cuerpo de Chat Completions con streaming.
    pub fn body(req: &CompletionRequest) -> Value {
        let mut messages = vec![json!({"role": "system", "content": req.system})];
        messages.extend(
            req.messages
                .iter()
                .map(|m| json!({"role": role(m.role), "content": m.content})),
        );
        json!({
            "model": req.model,
            "stream": true,
            "max_completion_tokens": req.max_tokens,
            "messages": messages,
        })
    }
}

#[async_trait]
impl AiCompletionPort for OpenAiCompatibleProvider {
    fn kind(&self) -> AiProviderKind {
        self.kind
    }

    async fn complete(
        &self,
        req: CompletionRequest,
        api_key: &str,
        ctx: &Ctx,
    ) -> AppResult<String> {
        let http = self
            .request(reqwest::Method::POST, "/chat/completions", api_key)
            .header("accept", "text/event-stream")
            .json(&Self::body(&req));
        let resp = send(ctx, http, self.label).await?;
        let mut text = String::new();
        let mut finish: Option<String> = None;
        for_each_sse(ctx, resp, self.label, |data| {
            if data.trim() == "[DONE]" {
                return Ok(true);
            }
            let Ok(chunk) = serde_json::from_str::<Value>(data) else {
                return Ok(false);
            };
            if chunk.get("error").is_some() {
                // error a mitad del stream (OpenRouter): `{"error": {"code": 429, "message": …}}`
                let status = chunk
                    .pointer("/error/code")
                    .and_then(Value::as_u64)
                    .and_then(|c| u16::try_from(c).ok());
                let detail = error_message(&chunk);
                return Err(http_error(
                    status.unwrap_or(0),
                    self.label,
                    detail.as_deref(),
                ));
            }
            let choice = chunk.pointer("/choices/0");
            if let Some(delta) = choice
                .and_then(|c| c.pointer("/delta/content"))
                .and_then(Value::as_str)
                && !delta.is_empty()
            {
                text.push_str(delta);
                ctx.emit(delta);
            }
            if let Some(f) = choice
                .and_then(|c| c.get("finish_reason"))
                .and_then(Value::as_str)
            {
                finish = Some(f.to_string());
            }
            Ok(false)
        })
        .await?;
        if finish.as_deref() == Some("content_filter") {
            return Err(DomainError::new(
                "ai.refused",
                "El modelo rechazó la petición (filtro de contenido)",
            ));
        }
        if text.trim().is_empty() {
            return Err(DomainError::new(
                "ai.empty-response",
                "El modelo no devolvió texto",
            ));
        }
        Ok(text)
    }

    async fn list_models(&self, api_key: &str) -> AppResult<Vec<AiModelDto>> {
        let ctx = Ctx::default();
        let resp = send(
            &ctx,
            self.request(reqwest::Method::GET, "/models", api_key),
            self.label,
        )
        .await?;
        let body: Value = cancellable(&ctx, resp.json())
            .await?
            .map_err(|e| transport_error(&e, self.label))?;
        let mut models: Vec<AiModelDto> = body
            .get("data")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|m| {
                        let id = m.get("id")?.as_str()?.to_string();
                        let name = m
                            .get("name")
                            .and_then(Value::as_str)
                            .map_or_else(|| id.clone(), str::to_string);
                        Some(AiModelDto {
                            id,
                            name,
                            context_length: m.get("context_length").and_then(Value::as_u64),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        models.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(models)
    }
}
