//! Proveedores con API compatible con OpenAI (Chat Completions): OpenRouter y OpenAI.

use arka_contract::{AiModelDto, AiProviderKind, ChatRole};
use arka_core::assistant::application::ports::{AiCompletionPort, Completed, CompletionRequest};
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
    client: AppResult<reqwest::Client>,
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
    ) -> AppResult<reqwest::RequestBuilder> {
        let mut r = crate::http::require(&self.client)?
            .request(method, format!("{}{path}", self.base_url))
            .bearer_auth(api_key);
        for (k, v) in &self.headers {
            r = r.header(*k, *v);
        }
        Ok(r)
    }

    /// Cuerpo de Chat Completions con streaming. OpenRouter documenta `max_tokens`; OpenAI lo sustituyó por
    /// `max_completion_tokens` (obligatorio en sus modelos razonadores).
    pub fn body(&self, req: &CompletionRequest) -> Value {
        let mut messages = vec![json!({"role": "system", "content": req.system})];
        messages.extend(
            req.messages
                .iter()
                .map(|m| json!({"role": role(m.role), "content": m.content})),
        );
        let limit = match self.kind {
            AiProviderKind::Openrouter => "max_tokens",
            _ => "max_completion_tokens",
        };
        let mut body = json!({
            "model": req.model,
            "stream": true,
            "messages": messages,
        });
        // Los modelos razonadores (p. ej. `openrouter/free`, `o4-mini`) gastan parte del límite
        // pensando: se deja el mismo margen que en Anthropic para que siempre quede respuesta. Los no
        // razonadores de OpenAI rechazan (400) un límite por encima de su tope de salida (gpt-4o 16384,
        // gpt-4-turbo 4096), así que reciben el valor pedido tal cual.
        body[limit] =
            if self.kind == AiProviderKind::Openai && !is_openai_reasoning_model(&req.model) {
                json!(req.max_tokens)
            } else {
                json!(req.max_tokens.saturating_mul(4).max(8000))
            };
        if self.kind == AiProviderKind::Openrouter {
            // Parámetro unificado de OpenRouter; los modelos sin razonamiento lo ignoran.
            body["reasoning"] = json!({"effort": req.effort.level(req.max_tokens)});
        }
        body
    }
}

/// ¿Modelo razonador de OpenAI (`o1*`, `o3*`, `o4*`, `gpt-5*`)? Solo ellos gastan el límite pensando.
fn is_openai_reasoning_model(model: &str) -> bool {
    let m = model.trim().to_ascii_lowercase();
    ["o1", "o3", "o4", "gpt-5"].iter().any(|p| m.starts_with(p))
}

/// Texto de un `content` de Chat Completions:cadena o array de partes (`{"type": "text", "text": …}`).
fn content_text(content: &Value) -> Option<String> {
    match content {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => Some(
            parts
                .iter()
                .filter_map(|p| match p {
                    Value::String(s) => Some(s.as_str()),
                    _ if p.get("type").and_then(Value::as_str) == Some("text") => {
                        p.get("text").and_then(Value::as_str)
                    }
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    }
    .filter(|t: &String| !t.is_empty())
}

/// ¿El delta trae razonamiento? (`reasoning` de OpenRouter, `reasoning_content` de otros, `reasoning_details`).
fn has_reasoning(delta: &Value) -> bool {
    ["reasoning", "reasoning_content"].iter().any(|k| {
        delta
            .get(*k)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
    }) || delta
        .get("reasoning_details")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
}

/// Error del proveedor dentro de una respuesta 200 (`{"error": {"code": 429 | "429", "message": …}}`).
fn embedded_error(holder: &Value, provider: &str) -> DomainError {
    let status = holder.pointer("/error/code").and_then(|c| match c {
        Value::Number(n) => n.as_u64().and_then(|n| u16::try_from(n).ok()),
        Value::String(s) => s.parse().ok(),
        _ => None,
    });
    http_error(
        status.unwrap_or(0),
        provider,
        error_message(holder).as_deref(),
    )
}

/// Acumulador puro del stream de Chat Completions: separa texto visible, razonamiento y motivo de fin.
#[derive(Default)]
pub(crate) struct ChatStream {
    text: String,
    reasoning: bool,
    /// Razonamiento del último evento, pendiente de emitir por su canal.
    reasoning_piece: Option<String>,
    finish: Option<String>,
    /// Modelo que informa cada fragmento (`model`): el concreto si el modelo pedido es un router.
    model: Option<String>,
}

impl ChatStream {
    /// Procesa un evento; devuelve el fragmento de texto visible a emitir (el razonamiento nunca se emite).
    pub(crate) fn push(&mut self, chunk: &Value, provider: &str) -> AppResult<Option<String>> {
        if chunk.get("error").is_some() {
            // error a mitad del stream (OpenRouter): `{"error": {"code": 429, "message": …}}`
            return Err(embedded_error(chunk, provider));
        }
        if let Some(m) = chunk.get("model").and_then(Value::as_str)
            && !m.is_empty()
        {
            self.model = Some(m.to_string());
        }
        let Some(choice) = chunk.pointer("/choices/0") else {
            return Ok(None);
        };
        if choice.get("error").is_some() {
            return Err(embedded_error(choice, provider));
        }
        let delta = choice.get("delta").unwrap_or(&Value::Null);
        self.reasoning |= has_reasoning(delta);
        self.reasoning_piece = ["reasoning", "reasoning_content"]
            .iter()
            .filter_map(|k| delta.get(*k).and_then(Value::as_str))
            .find(|s| !s.is_empty())
            .map(str::to_string);
        let piece = delta.get("content").and_then(content_text);
        if let Some(p) = &piece {
            self.text.push_str(p);
        }
        if let Some(f) = choice.get("finish_reason").and_then(Value::as_str) {
            if f == "error" {
                return Err(http_error(0, provider, Some("el modelo falló al generar")));
            }
            self.finish = Some(f.to_string());
        }
        Ok(piece)
    }

    /// Razonamiento del último evento (una sola vez).
    pub(crate) fn take_reasoning(&mut self) -> Option<String> {
        self.reasoning_piece.take()
    }

    pub(crate) fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    /// El modelo paró por el límite de tokens.
    pub(crate) fn truncated(&self) -> bool {
        self.finish.as_deref() == Some("length")
    }

    /// Texto final o un error con código estable que explica por qué no hay texto.
    pub(crate) fn finish(self, provider: &str) -> AppResult<String> {
        if self.finish.as_deref() == Some("content_filter") {
            return Err(DomainError::new(
                "ai.refused",
                "El modelo rechazó la petición (filtro de contenido)",
            ));
        }
        if !self.text.trim().is_empty() {
            return Ok(self.text);
        }
        if self.finish.as_deref() == Some("length") {
            let while_ = if self.reasoning { " razonando" } else { "" };
            return Err(DomainError::new(
                "ai.truncated",
                format!(
                    "{provider}: el modelo agotó el límite de tokens{while_} antes de responder. \
                     Prueba con otro modelo o una petición más corta."
                ),
            ));
        }
        if self.reasoning {
            return Err(DomainError::new(
                "ai.reasoning-only",
                format!("{provider}: el modelo solo devolvió razonamiento, sin respuesta"),
            ));
        }
        Err(DomainError::new(
            "ai.empty-response",
            "El modelo no devolvió texto",
        ))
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
        let http = self
            .request(reqwest::Method::POST, "/chat/completions", api_key)?
            .header("accept", "text/event-stream")
            .json(&self.body(&req));
        let resp = send(ctx, http, self.label).await?;
        let mut stream = ChatStream::default();
        for_each_sse(ctx, resp, self.label, |data| {
            if data.trim() == "[DONE]" {
                return Ok(true);
            }
            let Ok(chunk) = serde_json::from_str::<Value>(data) else {
                return Ok(false);
            };
            if let Some(piece) = stream.push(&chunk, self.label)? {
                ctx.emit(&piece);
            }
            if let Some(thinking) = stream.take_reasoning() {
                ctx.emit_thinking(thinking);
            }
            Ok(false)
        })
        .await?;
        let model = stream.model().map(str::to_string);
        let truncated = stream.truncated();
        Ok(Completed {
            truncated,
            text: stream.finish(self.label)?,
            model,
        })
    }

    async fn list_models(&self, api_key: &str) -> AppResult<Vec<AiModelDto>> {
        let ctx = Ctx::default();
        let resp = send(
            &ctx,
            self.request(reqwest::Method::GET, "/models", api_key)?,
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

#[cfg(test)]
mod tests {
    use arka_core::assistant::application::ports::ReasoningEffort;
    use serde_json::json;

    use super::*;

    /// Procesa una secuencia de eventos SSE (ya decodificados) como lo hace `complete`.
    fn run(events: &[Value]) -> (Vec<String>, AppResult<String>) {
        let mut s = ChatStream::default();
        let mut emitted = Vec::new();
        for e in events {
            match s.push(e, "OpenRouter") {
                Ok(Some(t)) => emitted.push(t),
                Ok(None) => {}
                Err(err) => return (emitted, Err(err)),
            }
        }
        (emitted, s.finish("OpenRouter"))
    }

    fn delta(d: Value) -> Value {
        json!({"choices": [{"index": 0, "delta": d, "finish_reason": null}]})
    }

    fn end(reason: &str) -> Value {
        json!({"choices": [{"index": 0, "delta": {}, "finish_reason": reason}]})
    }

    #[test]
    fn texto_en_cadena_se_acumula_y_se_emite() {
        let (emitted, r) = run(&[
            delta(json!({"role": "assistant", "content": ""})),
            delta(json!({"content": "po"})),
            delta(json!({"content": "ng"})),
            end("stop"),
        ]);
        assert_eq!(emitted, vec!["po", "ng"]);
        assert_eq!(r.unwrap(), "pong");
    }

    #[test]
    fn recuerda_el_modelo_concreto_que_informa_el_router() {
        let mut s = ChatStream::default();
        s.push(
            &json!({"model": "google/gemma-3-27b-it:free", "choices": [{"delta": {"content": "hola"}}]}),
            "OpenRouter",
        )
        .unwrap();
        s.push(&end("stop"), "OpenRouter").unwrap();
        assert_eq!(s.model(), Some("google/gemma-3-27b-it:free"));
        assert_eq!(s.finish("OpenRouter").unwrap(), "hola");
        assert_eq!(ChatStream::default().model(), None);
    }

    #[test]
    fn contenido_como_array_de_partes() {
        let (emitted, r) = run(&[
            delta(
                json!({"content": [{"type": "text", "text": "po"}, {"type": "image_url", "image_url": {"url": "x"}}]}),
            ),
            delta(json!({"content": [{"type": "text", "text": "ng"}]})),
            end("stop"),
        ]);
        assert_eq!(emitted, vec!["po", "ng"]);
        assert_eq!(r.unwrap(), "pong");
    }

    #[test]
    fn el_razonamiento_no_se_emite_ni_forma_parte_del_texto() {
        let (emitted, r) = run(&[
            delta(
                json!({"content": null, "reasoning": "Pienso…", "reasoning_details": [{"type": "reasoning.text", "text": "Pienso…"}]}),
            ),
            delta(json!({"content": "", "reasoning_content": "más"})),
            delta(json!({"content": "pong"})),
            end("stop"),
        ]);
        assert_eq!(emitted, vec!["pong"]);
        assert_eq!(r.unwrap(), "pong");
    }

    #[test]
    fn modelo_razonador_que_agota_los_tokens_es_truncated_y_no_empty() {
        // openrouter/free → modelo razonador: todo el presupuesto se va en `reasoning`
        let (emitted, r) = run(&[
            delta(json!({"content": "", "reasoning": "The user wants"})),
            delta(json!({"content": "", "reasoning": " pong"})),
            json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "length", "native_finish_reason": "MAX_TOKENS"}]}),
            json!({"choices": [], "usage": {"completion_tokens": 16, "completion_tokens_details": {"reasoning_tokens": 16}}}),
        ]);
        assert!(emitted.is_empty());
        let e = r.unwrap_err();
        assert_eq!(e.code, "ai.truncated");
        assert!(e.message.contains("razonando"), "{}", e.message);
    }

    #[test]
    fn length_sin_razonamiento_tambien_es_truncated() {
        let (_, r) = run(&[end("length")]);
        assert_eq!(r.unwrap_err().code, "ai.truncated");
    }

    #[test]
    fn solo_razonamiento_sin_texto_es_reasoning_only() {
        let (_, r) = run(&[delta(json!({"reasoning": "hmm"})), end("stop")]);
        assert_eq!(r.unwrap_err().code, "ai.reasoning-only");
    }

    #[test]
    fn sin_texto_ni_razonamiento_es_empty_response() {
        let (_, r) = run(&[delta(json!({"content": ""})), end("stop")]);
        assert_eq!(r.unwrap_err().code, "ai.empty-response");
    }

    #[test]
    fn filtro_de_contenido_es_refused() {
        let (_, r) = run(&[delta(json!({"content": "Lo"})), end("content_filter")]);
        assert_eq!(r.unwrap_err().code, "ai.refused");
    }

    #[test]
    fn error_de_nivel_superior_con_codigo_numerico_o_texto() {
        let (_, r) = run(&[
            json!({"error": {"code": 429, "message": "Rate limit exceeded: free-models-per-min."}}),
        ]);
        let e = r.unwrap_err();
        assert_eq!(e.code, "ai.rate-limited");
        assert!(e.message.contains("free-models-per-min"), "{}", e.message);
        let (_, r) = run(&[json!({"error": {"code": "502", "message": "upstream"}})]);
        assert_eq!(r.unwrap_err().code, "ai.provider-down");
    }

    #[test]
    fn error_dentro_de_la_eleccion_con_finish_reason_error() {
        let (_, r) = run(&[
            delta(json!({"content": "a"})),
            json!({"choices": [{"index": 0, "delta": {"content": ""}, "finish_reason": "error",
                "error": {"code": 429, "message": "Provider returned error"}}]}),
        ]);
        assert_eq!(r.unwrap_err().code, "ai.rate-limited");
        // `finish_reason: "error"` sin objeto de error
        let (_, r) = run(&[delta(json!({"content": "a"})), end("error")]);
        let e = r.unwrap_err();
        assert_eq!(e.code, "ai.failed");
        assert!(e.message.starts_with("OpenRouter"), "{}", e.message);
    }

    #[test]
    fn openrouter_usa_max_tokens_y_openai_max_completion_tokens() {
        let req = CompletionRequest {
            model: "m".into(),
            system: "s".into(),
            messages: Vec::new().into(),
            max_tokens: 16,
            effort: Default::default(),
        };
        let or = OpenAiCompatibleProvider::openrouter().body(&req);
        assert_eq!(or["max_tokens"], 8000);
        assert!(or.get("max_completion_tokens").is_none());
        // Modelo no razonador de OpenAI: el límite tal cual (gpt-4o tope 16384, gpt-4-turbo 4096).
        let oa = OpenAiCompatibleProvider::openai().body(&req);
        assert_eq!(oa["max_completion_tokens"], 16);
        assert!(oa.get("max_tokens").is_none());
        assert!(oa.get("reasoning").is_none());
    }

    #[test]
    fn openai_solo_da_margen_de_razonamiento_a_modelos_razonadores() {
        let body = |model: &str, max_tokens| {
            OpenAiCompatibleProvider::openai().body(&CompletionRequest {
                model: model.into(),
                system: "s".into(),
                messages: Vec::new().into(),
                max_tokens,
                effort: Default::default(),
            })["max_completion_tokens"]
                .clone()
        };
        for model in [
            "gpt-4o",
            "gpt-4o-mini",
            "gpt-4-turbo",
            "gpt-3.5-turbo",
            "chatgpt-4o-latest",
        ] {
            assert_eq!(body(model, 16), 16, "{model}");
            assert_eq!(body(model, 8192), 8192, "{model}");
        }
        for model in [
            "o1",
            "o1-mini",
            "o3-mini",
            "o4-mini",
            "gpt-5",
            "gpt-5-mini",
            "GPT-5.1",
        ] {
            assert_eq!(body(model, 16), 8000, "{model}");
            assert_eq!(body(model, 8192), 32768, "{model}");
        }
    }

    #[test]
    fn f_12_2_deja_margen_al_razonamiento_y_lo_acota_en_openrouter() {
        let req = |max_tokens| CompletionRequest {
            model: "openrouter/free".into(),
            system: "s".into(),
            messages: Vec::new().into(),
            max_tokens,
            effort: Default::default(),
        };
        // Mensaje de commit (1024): el razonador no puede agotar el presupuesto pensando.
        let short = OpenAiCompatibleProvider::openrouter().body(&req(1024));
        assert_eq!(short["max_tokens"], 8000);
        assert_eq!(short["reasoning"]["effort"], "low");
        let chat = OpenAiCompatibleProvider::openrouter().body(&req(8192));
        assert_eq!(chat["max_tokens"], 32768);
        assert_eq!(chat["reasoning"]["effort"], "medium");
    }

    #[test]
    fn f_41_esfuerzo_bajo_aunque_la_respuesta_sea_larga() {
        let req = CompletionRequest {
            model: "openrouter/free".into(),
            system: "s".into(),
            messages: Vec::new().into(),
            max_tokens: 6000,
            effort: ReasoningEffort::Low,
        };
        let body = OpenAiCompatibleProvider::openrouter().body(&req);
        assert_eq!(body["reasoning"]["effort"], "low");
    }

    #[test]
    fn f_41_el_razonamiento_se_puede_leer_aparte_del_texto() {
        let mut s = ChatStream::default();
        let piece = s
            .push(&delta(json!({"content": "", "reasoning": "Pienso"})), "X")
            .unwrap();
        assert_eq!(piece, None);
        assert_eq!(s.take_reasoning().as_deref(), Some("Pienso"));
        assert_eq!(s.take_reasoning(), None);
        s.push(&delta(json!({"reasoning_content": "más"})), "X")
            .unwrap();
        assert_eq!(s.take_reasoning().as_deref(), Some("más"));
        s.push(&delta(json!({"content": "ok"})), "X").unwrap();
        assert_eq!(s.take_reasoning(), None);
    }
}
