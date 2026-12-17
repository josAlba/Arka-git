//! Proveedores de IA por HTTP directo (ADR-0004, ADR-0008): no hay SDK oficial de Rust.
//!
//! Comparten: traducción de errores HTTP a códigos estables, decodificador SSE y cancelación cooperativa.

mod anthropic;
mod openai;

use std::future::Future;
use std::time::Duration;

use arka_core::shared::{AppResult, Ctx, DomainError};
use futures::StreamExt;
use serde_json::Value;

pub use anthropic::{ANTHROPIC_BASE_URL, AnthropicProvider, FALLBACK_BETA, FALLBACK_MODELS};
pub use openai::{OPENAI_BASE_URL, OPENROUTER_BASE_URL, OpenAiCompatibleProvider};

/// Cada cuánto se consulta `ctx.is_cancelled()` mientras se espera a la red.
const CANCEL_POLL: Duration = Duration::from_millis(50);

/// A4: sin redirecciones a otro origen (`x-api-key` las sobreviviría) y siempre con límites.
pub(crate) fn http_client() -> AppResult<reqwest::Client> {
    crate::http::build_client(
        |b| {
            b.connect_timeout(Duration::from_secs(15))
                // entre fragmentos del stream; la respuesta completa puede tardar más
                .read_timeout(Duration::from_secs(120))
        },
        Duration::from_secs(600),
    )
}

pub(crate) fn cancelled() -> DomainError {
    DomainError::new("ai.cancelled", "Generación cancelada")
}

/// Traduce un estado HTTP de error a un código de dominio estable.
pub(crate) fn http_error(status: u16, provider: &str, detail: Option<&str>) -> DomainError {
    match status {
        401 | 403 => DomainError::new(
            "ai.invalid-key",
            format!("{provider}: la clave API no es válida o no tiene permisos"),
        ),
        402 => DomainError::new(
            "ai.no-credits",
            format!("{provider}: sin crédito disponible en la cuenta"),
        ),
        404 => DomainError::new(
            "ai.model-not-found",
            format!("{provider}: el modelo no existe o no está disponible"),
        ),
        // el detalle distingue p. ej. el límite por minuto del diario de los modelos gratuitos de OpenRouter
        429 => DomainError::new(
            "ai.rate-limited",
            match detail {
                Some(d) => format!("{provider}: límite de uso alcanzado, espera un momento ({d})"),
                None => format!("{provider}: límite de uso alcanzado, espera un momento"),
            },
        ),
        s if s >= 500 => DomainError::new(
            "ai.provider-down",
            format!("{provider} no responde ahora mismo ({s}). Prueba más tarde."),
        ),
        s => DomainError::new(
            "ai.failed",
            format!(
                "{provider}: {}",
                detail.unwrap_or(&format!("error HTTP {s}"))
            ),
        ),
    }
}

/// Errores de transporte (conexión, timeout, cuerpo ilegible).
pub(crate) fn transport_error(e: &reqwest::Error, provider: &str) -> DomainError {
    if e.is_connect() || e.is_timeout() || e.is_request() {
        DomainError::new(
            "ai.network",
            format!("No se puede conectar con {provider}. Revisa tu conexión."),
        )
    } else {
        DomainError::new("ai.failed", format!("{provider}: {e}"))
    }
}

/// Mensaje de error de un cuerpo JSON típico (`{"error": {"message": "…"}}`).
pub(crate) fn error_message(body: &Value) -> Option<String> {
    let e = body.get("error")?;
    e.get("message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| e.as_str().map(str::to_string))
}

/// Espera `fut` consultando periódicamente la cancelación del contexto.
pub(crate) async fn cancellable<F: Future>(ctx: &Ctx, fut: F) -> AppResult<F::Output> {
    tokio::pin!(fut);
    loop {
        if ctx.is_cancelled() {
            return Err(cancelled());
        }
        tokio::select! {
            out = &mut fut => return Ok(out),
            () = tokio::time::sleep(CANCEL_POLL) => {}
        }
    }
}

/// Envía la petición y valida el estado HTTP.
pub(crate) async fn send(
    ctx: &Ctx,
    req: reqwest::RequestBuilder,
    provider: &str,
) -> AppResult<reqwest::Response> {
    let resp = cancellable(ctx, req.send())
        .await?
        .map_err(|e| transport_error(&e, provider))?;
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = cancellable(ctx, resp.text()).await?.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| error_message(&v));
    Err(http_error(status.as_u16(), provider, detail.as_deref()))
}

/// Recorre los eventos SSE de `resp` llamando a `on_data` con el campo `data` de cada uno.
/// `on_data` devuelve `true` para terminar antes (p. ej. `[DONE]`).
pub(crate) async fn for_each_sse(
    ctx: &Ctx,
    resp: reqwest::Response,
    provider: &str,
    mut on_data: impl FnMut(&str) -> AppResult<bool>,
) -> AppResult<()> {
    let mut stream = resp.bytes_stream();
    let mut decoder = SseDecoder::default();
    loop {
        let Some(chunk) = cancellable(ctx, stream.next()).await? else {
            break;
        };
        let chunk = chunk.map_err(|e| transport_error(&e, provider))?;
        for data in decoder.push(&chunk) {
            if on_data(&data)? {
                return Ok(());
            }
        }
    }
    for data in decoder.finish() {
        if on_data(&data)? {
            break;
        }
    }
    Ok(())
}

/// Decodificador incremental de Server-Sent Events: devuelve el `data` de cada evento completo.
#[derive(Default)]
pub struct SseDecoder {
    pending: Vec<u8>,
    data: Vec<String>,
}

impl SseDecoder {
    /// Añade bytes (pueden cortar caracteres UTF-8 o líneas) y devuelve los eventos completados.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(pos) = self.pending.iter().position(|b| *b == b'\n') {
            let raw: Vec<u8> = self.pending.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&raw);
            self.line(line.trim_end_matches(['\n', '\r']), &mut events);
        }
        events
    }

    /// Cierra el stream: un último evento sin línea en blanco final también cuenta.
    pub fn finish(&mut self) -> Vec<String> {
        let mut events = Vec::new();
        if !self.pending.is_empty() {
            let rest = std::mem::take(&mut self.pending);
            let line = String::from_utf8_lossy(&rest).into_owned();
            self.line(line.trim_end_matches('\r'), &mut events);
        }
        if !self.data.is_empty() {
            events.push(self.data.join("\n"));
            self.data.clear();
        }
        events
    }

    fn line(&mut self, line: &str, events: &mut Vec<String>) {
        if line.is_empty() {
            if !self.data.is_empty() {
                events.push(self.data.join("\n"));
                self.data.clear();
            }
        } else if let Some(d) = line.strip_prefix("data:") {
            self.data.push(d.strip_prefix(' ').unwrap_or(d).to_string());
        }
        // `event:`, `id:`, `retry:` y comentarios (`: …`) se ignoran: el tipo viaja también en el JSON.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_eventos_partidos_entre_fragmentos_y_utf8_cortado() {
        let mut d = SseDecoder::default();
        let text = "event: x\r\ndata: {\"t\":\"añ\"}\r\n\r\n: comentario\n\ndata: [DONE]\n\n";
        let bytes = text.as_bytes();
        let mut events = Vec::new();
        // trocea byte a byte para cortar también el carácter «ñ»
        for b in bytes {
            events.extend(d.push(std::slice::from_ref(b)));
        }
        events.extend(d.finish());
        assert_eq!(events, vec!["{\"t\":\"añ\"}", "[DONE]"]);
    }

    #[test]
    fn sse_ultimo_evento_sin_linea_en_blanco() {
        let mut d = SseDecoder::default();
        assert!(d.push(b"data: a\ndata: b").is_empty());
        assert_eq!(d.finish(), vec!["a\nb"]);
    }

    #[test]
    fn errores_http_a_codigos_estables() {
        let codes: Vec<_> = [401, 403, 402, 404, 429, 500, 503, 400]
            .iter()
            .map(|s| http_error(*s, "X", None).code)
            .collect();
        assert_eq!(
            codes,
            vec![
                "ai.invalid-key",
                "ai.invalid-key",
                "ai.no-credits",
                "ai.model-not-found",
                "ai.rate-limited",
                "ai.provider-down",
                "ai.provider-down",
                "ai.failed"
            ]
        );
        assert_eq!(http_error(400, "X", Some("bad")).message, "X: bad");
    }

    #[tokio::test]
    async fn cancellable_corta_si_el_contexto_se_cancela() {
        let ctx = Ctx::default();
        let c = ctx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            c.cancel();
        });
        let r = cancellable(&ctx, tokio::time::sleep(Duration::from_secs(30))).await;
        assert_eq!(r.unwrap_err().code, "ai.cancelled");
    }
}
