//! Contract test compartido de `AiCompletionPort` (constitución V-L) contra un servidor HTTP falso local
//! que habla el dialecto de cada proveedor (Chat Completions SSE o Messages API SSE).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arka_contract::{AiProviderKind, ChatRole};
use arka_core::assistant::application::ports::{
    AiCompletionPort, CompletionRequest, PromptMessage,
};
use arka_core::shared::Ctx;
use arka_infra::ai::{ANTHROPIC_BASE_URL, FALLBACK_BETA, OPENAI_BASE_URL, OPENROUTER_BASE_URL};
use arka_infra::{AnthropicProvider, OpenAiCompatibleProvider};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

// ───────────────────────────── Servidor HTTP falso ─────────────────────────────

#[derive(Debug, Clone)]
struct Recorded {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Recorded {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).expect("cuerpo JSON")
    }
}

struct Reply {
    status: u16,
    content_type: &'static str,
    body: String,
    /// Tras enviar `body`, mantiene la conexión abierta sin terminar (para probar la cancelación).
    hang: bool,
}

type Handler = Arc<dyn Fn(&Recorded) -> Reply + Send + Sync>;

struct FakeServer {
    base: String,
    seen: Arc<Mutex<Vec<Recorded>>>,
}

impl FakeServer {
    async fn start(handler: Handler) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let (h, s) = (handler.clone(), s.clone());
                tokio::spawn(async move { serve_one(socket, h, s).await });
            }
        });
        Self { base, seen }
    }

    fn requests(&self) -> Vec<Recorded> {
        self.seen.lock().unwrap().clone()
    }
}

async fn serve_one(mut socket: TcpStream, handler: Handler, seen: Arc<Mutex<Vec<Recorded>>>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = socket.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (
        first.next().unwrap_or_default().to_string(),
        first.next().unwrap_or_default().to_string(),
    );
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let len: usize = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[header_end..].to_vec();
    while body.len() < len {
        let n = socket.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    let req = Recorded {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    seen.lock().unwrap().push(req.clone());
    let reply = handler(&req);
    let mut head = format!(
        "HTTP/1.1 {} X\r\ncontent-type: {}\r\nconnection: close\r\n",
        reply.status, reply.content_type
    );
    if !reply.hang {
        head.push_str(&format!("content-length: {}\r\n", reply.body.len()));
    }
    head.push_str("\r\n");
    let _ = socket.write_all(head.as_bytes()).await;
    let _ = socket.write_all(reply.body.as_bytes()).await;
    let _ = socket.flush().await;
    if reply.hang {
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
    let _ = socket.shutdown().await;
}

// ───────────────────────────── Dialectos de cada proveedor ─────────────────────────────

#[derive(Debug, Clone, Copy)]
enum Dialect {
    OpenAi,
    Anthropic,
}

#[derive(Debug, Clone, Copy)]
enum Mode {
    Ok,
    Status(u16),
    Empty,
    Truncated,
    /// Texto a medias y límite de tokens.
    Cut,
    Refusal,
    Hang,
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

/// Modelo que el proveedor dice haber usado (p. ej. el concreto tras `openrouter/free`).
const SERVED_MODEL: &str = "served/model-1";

impl Dialect {
    fn text_stream(self, parts: &[&str], end: &str) -> String {
        match self {
            Dialect::OpenAi => {
                // razonamiento previo (OpenRouter): nunca forma parte del texto
                let mut ev: Vec<Value> = Vec::new();
                if !parts.is_empty() {
                    ev.push(json!({"model": SERVED_MODEL, "choices": [{"delta": {"content": "", "reasoning": "pienso…"}, "finish_reason": null}]}));
                }
                ev.extend(parts
                    .iter()
                    .map(|p| json!({"model": SERVED_MODEL, "choices": [{"delta": {"content": p}, "finish_reason": null}]})));
                ev.push(json!({"choices": [{"delta": {}, "finish_reason": end}]}));
                // comentario de keep-alive de OpenRouter: debe ignorarse
                format!(": OPENROUTER PROCESSING\n\n{}data: [DONE]\n\n", sse(&ev))
            }
            Dialect::Anthropic => {
                let mut ev = vec![
                    json!({"type": "message_start", "message": {"id": "msg_1", "model": SERVED_MODEL, "content": []}}),
                    json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}}),
                    json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "pienso…"}}),
                    json!({"type": "content_block_stop", "index": 0}),
                    json!({"type": "ping"}),
                ];
                ev.extend(parts.iter().map(|p| json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": p}})));
                ev.push(json!({"type": "message_delta", "delta": {"stop_reason": end}}));
                ev.push(json!({"type": "message_stop"}));
                // con líneas `event:` como la API real
                ev.iter()
                    .map(|e| {
                        format!(
                            "event: {}\ndata: {e}\n\n",
                            e["type"].as_str().unwrap_or_default()
                        )
                    })
                    .collect()
            }
        }
    }

    fn reply(self, mode: Mode, req: &Recorded) -> Reply {
        let ok = |content_type, body| Reply {
            status: 200,
            content_type,
            body,
            hang: false,
        };
        if req.path.contains("/models") {
            let body = match self {
                Dialect::OpenAi => {
                    json!({"data": [{"id": "z/otro", "context_length": 8000}, {"id": "a/model", "name": "A", "context_length": 128000}]})
                }
                Dialect::Anthropic => {
                    json!({"data": [{"id": "a/model", "display_name": "A", "max_input_tokens": 200000}], "has_more": false})
                }
            };
            return match mode {
                Mode::Status(s) => Reply {
                    status: s,
                    content_type: "application/json",
                    body: "{}".into(),
                    hang: false,
                },
                _ => ok("application/json", body.to_string()),
            };
        }
        let (stop, refusal, limit) = match self {
            Dialect::OpenAi => ("stop", "content_filter", "length"),
            Dialect::Anthropic => ("end_turn", "refusal", "max_tokens"),
        };
        match mode {
            Mode::Ok => ok(
                "text/event-stream",
                self.text_stream(&["Hola", " mundo"], stop),
            ),
            Mode::Empty => ok("text/event-stream", self.text_stream(&[], stop)),
            Mode::Truncated => ok("text/event-stream", self.text_stream(&[], limit)),
            Mode::Cut => ok("text/event-stream", self.text_stream(&["Hola"], limit)),
            Mode::Refusal => ok(
                "text/event-stream",
                self.text_stream(&["Lo siento"], refusal),
            ),
            Mode::Hang => {
                let full = self.text_stream(&["Hola"], stop);
                // solo hasta el primer fragmento de texto; luego el servidor se queda callado
                let cut = full
                    .find("Hola")
                    .and_then(|i| full[i..].find("\n\n").map(|j| i + j + 2))
                    .unwrap_or(full.len());
                Reply {
                    status: 200,
                    content_type: "text/event-stream",
                    body: full[..cut].to_string(),
                    hang: true,
                }
            }
            Mode::Status(s) => Reply {
                status: s,
                content_type: "application/json",
                body: json!({"error": {"message": "fallo simulado"}}).to_string(),
                hang: false,
            },
        }
    }
}

// ───────────────────────────── Contrato ─────────────────────────────

type Factory = Arc<dyn Fn(&str) -> Box<dyn AiCompletionPort> + Send + Sync>;

fn request(model: &str, max_tokens: u32) -> CompletionRequest {
    CompletionRequest {
        model: model.into(),
        system: "sys".into(),
        messages: vec![
            PromptMessage {
                role: ChatRole::User,
                content: "hola".into(),
            },
            PromptMessage {
                role: ChatRole::Assistant,
                content: "¿sí?".into(),
            },
            PromptMessage {
                role: ChatRole::User,
                content: "resume".into(),
            },
        ]
        .into(),
        max_tokens,
        effort: Default::default(),
    }
}

async fn server(dialect: Dialect, mode: Mode) -> FakeServer {
    FakeServer::start(Arc::new(move |r| dialect.reply(mode, r))).await
}

fn collecting_ctx() -> (Ctx, Arc<Mutex<Vec<String>>>) {
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let c = chunks.clone();
    (
        Ctx::with_sink(Arc::new(move |x| c.lock().unwrap().push(x))),
        chunks,
    )
}

/// Todo proveedor cumple el puerto: misma semántica de texto, streaming, errores, modelos y cancelación.
async fn ai_completion_contract(name: &str, kind: AiProviderKind, dialect: Dialect, make: Factory) {
    // devuelve el texto completo y emite los fragmentos
    let srv = server(dialect, Mode::Ok).await;
    let provider = make(&srv.base);
    assert_eq!(provider.kind(), kind, "{name}");
    let (ctx, chunks) = collecting_ctx();
    let text = provider
        .complete(request("m", 100), "key", &ctx)
        .await
        .expect(name);
    assert_eq!(text, "Hola mundo", "{name}");
    assert_eq!(
        *chunks.lock().unwrap(),
        vec!["Hola", " mundo"],
        "{name}: no emite thinking ni metadatos"
    );

    // F-41: el razonamiento va por su propio canal (para mostrar progreso), nunca como texto
    let srv = server(dialect, Mode::Ok).await;
    let thinking = Arc::new(Mutex::new(Vec::<String>::new()));
    let (ctx, chunks) = collecting_ctx();
    let th = thinking.clone();
    let ctx = ctx.with_thinking(Arc::new(move |c| th.lock().unwrap().push(c)));
    make(&srv.base)
        .complete(request("m", 100), "key", &ctx)
        .await
        .expect(name);
    assert_eq!(*thinking.lock().unwrap(), vec!["pienso…"], "{name}");
    assert_eq!(*chunks.lock().unwrap(), vec!["Hola", " mundo"], "{name}");

    // #222: informa del modelo que respondió
    let srv = server(dialect, Mode::Ok).await;
    let done = make(&srv.base)
        .complete_reporting(request("m", 100), "key", &Ctx::default())
        .await
        .expect(name);
    assert_eq!(
        (done.text.as_str(), done.model.as_deref()),
        ("Hola mundo", Some(SERVED_MODEL)),
        "{name}"
    );
    assert!(!done.truncated, "{name}");

    // una respuesta a medias se entrega marcada como cortada
    let srv = server(dialect, Mode::Cut).await;
    let done = make(&srv.base)
        .complete_reporting(request("m", 100), "key", &Ctx::default())
        .await
        .expect(name);
    assert_eq!(
        (done.text.as_str(), done.truncated),
        ("Hola", true),
        "{name}"
    );

    // errores HTTP → códigos estables
    for (status, code) in [
        (401, "ai.invalid-key"),
        (403, "ai.invalid-key"),
        (402, "ai.no-credits"),
        (404, "ai.model-not-found"),
        (429, "ai.rate-limited"),
        (500, "ai.provider-down"),
        (400, "ai.failed"),
    ] {
        let srv = server(dialect, Mode::Status(status)).await;
        let e = make(&srv.base)
            .complete(request("m", 100), "key", &Ctx::default())
            .await
            .unwrap_err();
        assert_eq!(e.code, code, "{name}: HTTP {status}");
    }

    // respuesta vacía
    let srv = server(dialect, Mode::Empty).await;
    let e = make(&srv.base)
        .complete(request("m", 100), "key", &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.empty-response", "{name}");

    // sin texto porque se agotó el límite de tokens (p. ej. razonando): error propio, no «vacía»
    let srv = server(dialect, Mode::Truncated).await;
    let e = make(&srv.base)
        .complete(request("m", 100), "key", &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.truncated", "{name}");

    // rechazo del modelo: error, sin devolver texto
    let srv = server(dialect, Mode::Refusal).await;
    let e = make(&srv.base)
        .complete(request("m", 100), "key", &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.refused", "{name}");

    // lista de modelos
    let srv = server(dialect, Mode::Ok).await;
    let models = make(&srv.base).list_models("key").await.expect(name);
    let a = models.iter().find(|m| m.id == "a/model").expect("a/model");
    assert_eq!(a.name, "A", "{name}");
    assert!(a.context_length.is_some(), "{name}");
    let srv = server(dialect, Mode::Status(401)).await;
    assert_eq!(
        make(&srv.base).list_models("key").await.unwrap_err().code,
        "ai.invalid-key",
        "{name}"
    );

    // cancelación a mitad del stream: el servidor se queda callado tras el primer fragmento
    let srv = server(dialect, Mode::Hang).await;
    let ctx = Ctx::default();
    let c = ctx.clone();
    let ctx = Ctx {
        sink: Some(Arc::new(move |_| c.cancel())),
        ..ctx
    };
    let started = Instant::now();
    let e = make(&srv.base)
        .complete(request("m", 100), "key", &ctx)
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.cancelled", "{name}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{name}: la cancelación corta el stream"
    );

    // sin conexión
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let e = make(&base)
        .complete(request("m", 100), "key", &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.network", "{name}");
}

#[tokio::test]
async fn contrato_openrouter() {
    let make: Factory =
        Arc::new(|base| Box::new(OpenAiCompatibleProvider::openrouter().with_base_url(base)));
    ai_completion_contract(
        "OpenRouter",
        AiProviderKind::Openrouter,
        Dialect::OpenAi,
        make,
    )
    .await;
}

#[tokio::test]
async fn contrato_openai() {
    let make: Factory =
        Arc::new(|base| Box::new(OpenAiCompatibleProvider::openai().with_base_url(base)));
    ai_completion_contract("OpenAI", AiProviderKind::Openai, Dialect::OpenAi, make).await;
}

#[tokio::test]
async fn contrato_anthropic() {
    let make: Factory = Arc::new(|base| Box::new(AnthropicProvider::new().with_base_url(base)));
    ai_completion_contract(
        "Anthropic",
        AiProviderKind::Anthropic,
        Dialect::Anthropic,
        make,
    )
    .await;
}

// ───────────────────────────── Detalles por proveedor ─────────────────────────────

#[test]
fn urls_base_por_defecto() {
    assert_eq!(
        OpenAiCompatibleProvider::openrouter().base_url(),
        OPENROUTER_BASE_URL
    );
    assert_eq!(OPENROUTER_BASE_URL, "https://openrouter.ai/api/v1");
    assert_eq!(
        OpenAiCompatibleProvider::openai().base_url(),
        OPENAI_BASE_URL
    );
    assert_eq!(OPENAI_BASE_URL, "https://api.openai.com/v1");
    assert_eq!(ANTHROPIC_BASE_URL, "https://api.anthropic.com");
}

#[tokio::test]
async fn openrouter_envia_chat_completions_con_cabeceras_de_atribucion() {
    let srv = server(Dialect::OpenAi, Mode::Ok).await;
    let p = OpenAiCompatibleProvider::openrouter().with_base_url(format!("{}/", srv.base));
    p.complete(request("anthropic/claude", 100), "sk-or", &Ctx::default())
        .await
        .unwrap();
    let models = p.list_models("sk-or").await.unwrap();
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        vec!["a/model", "z/otro"],
        "ordenados por id"
    );
    assert_eq!(models[1].name, "z/otro", "sin nombre usa el id");

    let reqs = srv.requests();
    let chat = &reqs[0];
    assert_eq!(
        (chat.method.as_str(), chat.path.as_str()),
        ("POST", "/chat/completions")
    );
    assert_eq!(chat.header("authorization"), Some("Bearer sk-or"));
    assert_eq!(chat.header("x-title"), Some("Arka Git"));
    assert_eq!(
        chat.header("http-referer"),
        Some("https://github.com/josAlba/Arka-git")
    );
    assert_eq!(
        chat.json(),
        json!({
            "model": "anthropic/claude",
            "stream": true,
            // F-12.2: margen para el razonamiento (×4, mínimo 8000) y esfuerzo acotado.
            "max_tokens": 8000,
            "reasoning": {"effort": "low"},
            "messages": [
                {"role": "system", "content": "sys"},
                {"role": "user", "content": "hola"},
                {"role": "assistant", "content": "¿sí?"},
                {"role": "user", "content": "resume"},
            ],
        })
    );
    assert_eq!(
        (reqs[1].method.as_str(), reqs[1].path.as_str()),
        ("GET", "/models")
    );
    assert_eq!(reqs[1].header("authorization"), Some("Bearer sk-or"));
}

#[tokio::test]
async fn openai_no_envia_cabeceras_de_openrouter() {
    let srv = server(Dialect::OpenAi, Mode::Ok).await;
    OpenAiCompatibleProvider::openai()
        .with_base_url(&srv.base)
        .complete(request("gpt", 100), "sk", &Ctx::default())
        .await
        .unwrap();
    let chat = &srv.requests()[0];
    assert_eq!(chat.header("x-title"), None);
    assert_eq!(chat.header("authorization"), Some("Bearer sk"));
    // Modelo no razonador: el límite tal cual (gpt-4o admite 16384 de salida; el ping usa 16).
    assert_eq!(chat.json()["max_completion_tokens"], 100);
    assert!(chat.json().get("max_tokens").is_none());
}

#[tokio::test]
async fn openai_modelo_razonador_recibe_margen_para_pensar() {
    let srv = server(Dialect::OpenAi, Mode::Ok).await;
    OpenAiCompatibleProvider::openai()
        .with_base_url(&srv.base)
        .complete(request("o4-mini", 100), "sk", &Ctx::default())
        .await
        .unwrap();
    assert_eq!(srv.requests()[0].json()["max_completion_tokens"], 8000);
}

#[tokio::test]
async fn openrouter_traduce_errores_dentro_del_stream() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\ndata: {\"error\":{\"code\":429,\"message\":\"limit\"}}\n\n";
    let srv = FakeServer::start(Arc::new(move |_| Reply {
        status: 200,
        content_type: "text/event-stream",
        body: body.to_string(),
        hang: false,
    }))
    .await;
    let e = OpenAiCompatibleProvider::openrouter()
        .with_base_url(&srv.base)
        .complete(request("m", 100), "k", &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.rate-limited");
}

#[tokio::test]
async fn openrouter_modelo_razonador_gratuito_sin_texto_por_limite_de_tokens() {
    // forma real de `openrouter/free` con un modelo razonador y `max_tokens` mínimo
    let events = [
        json!({"choices": [{"index": 0, "delta": {"role": "assistant", "content": "", "reasoning": "The user",
            "reasoning_details": [{"type": "reasoning.text", "text": "The user"}]}, "finish_reason": null}]}),
        json!({"choices": [{"index": 0, "delta": {"content": "", "reasoning": " wants pong"},
            "finish_reason": "length", "native_finish_reason": "MAX_TOKENS"}]}),
        json!({"choices": [], "usage": {"completion_tokens": 16}}),
    ];
    let body = format!(
        ": OPENROUTER PROCESSING\n\n{}data: [DONE]\n\n",
        sse(&events)
    );
    let srv = FakeServer::start(Arc::new(move |_| Reply {
        status: 200,
        content_type: "text/event-stream",
        body: body.clone(),
        hang: false,
    }))
    .await;
    let (ctx, chunks) = collecting_ctx();
    let e = OpenAiCompatibleProvider::openrouter()
        .with_base_url(&srv.base)
        .complete(request("openrouter/free", 16), "k", &ctx)
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.truncated");
    assert!(
        chunks.lock().unwrap().is_empty(),
        "el razonamiento no se emite"
    );
}

#[tokio::test]
async fn anthropic_usa_messages_api_con_thinking_adaptativo_y_fallback_de_servidor() {
    let srv = server(Dialect::Anthropic, Mode::Ok).await;
    let p = AnthropicProvider::new().with_base_url(&srv.base);
    p.complete(request("claude-opus-5-5", 100), "sk-ant", &Ctx::default())
        .await
        .unwrap();
    p.complete(request("claude-haiku-4-5", 2000), "sk-ant", &Ctx::default())
        .await
        .unwrap();
    p.list_models("sk-ant").await.unwrap();

    let reqs = srv.requests();
    let with_fallback = &reqs[0];
    assert_eq!(
        (with_fallback.method.as_str(), with_fallback.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(with_fallback.header("x-api-key"), Some("sk-ant"));
    assert_eq!(
        with_fallback.header("anthropic-version"),
        Some("2023-06-01")
    );
    assert_eq!(
        with_fallback.header("content-type"),
        Some("application/json")
    );
    assert_eq!(with_fallback.header("anthropic-beta"), Some(FALLBACK_BETA));
    assert_eq!(FALLBACK_BETA, "server-side-fallback-2026-07-01");
    assert_eq!(
        with_fallback.json(),
        json!({
            "model": "claude-opus-5-5",
            "max_tokens": 8000,
            "system": "sys",
            "messages": [
                {"role": "user", "content": "hola"},
                {"role": "assistant", "content": "¿sí?"},
                {"role": "user", "content": "resume"},
            ],
            "stream": true,
            "thinking": {"type": "adaptive"},
            "output_config": {"effort": "low"},
            "fallbacks": "default",
        })
    );

    let plain = &reqs[1];
    assert_eq!(plain.header("anthropic-beta"), None);
    let body = plain.json();
    assert_eq!(body["max_tokens"], 8000);
    assert_eq!(body["output_config"], json!({"effort": "medium"}));
    assert!(body.get("fallbacks").is_none());

    assert_eq!(
        (reqs[2].method.as_str(), reqs[2].path.as_str()),
        ("GET", "/v1/models?limit=1000")
    );
    assert_eq!(reqs[2].header("x-api-key"), Some("sk-ant"));
}

#[tokio::test]
async fn anthropic_pagina_la_lista_de_modelos() {
    let srv = FakeServer::start(Arc::new(|r: &Recorded| {
        let body = if r.path.contains("after_id=m1") {
            json!({"data": [{"id": "m2", "display_name": "Dos"}], "has_more": false, "last_id": "m2"})
        } else {
            json!({"data": [{"id": "m1", "display_name": "Uno", "max_input_tokens": 1000}], "has_more": true, "last_id": "m1"})
        };
        Reply { status: 200, content_type: "application/json", body: body.to_string(), hang: false }
    }))
    .await;
    let models = AnthropicProvider::new()
        .with_base_url(&srv.base)
        .list_models("k")
        .await
        .unwrap();
    let m: Vec<_> = models
        .iter()
        .map(|m| (m.id.as_str(), m.name.as_str(), m.context_length))
        .collect();
    assert_eq!(m, vec![("m1", "Uno", Some(1000)), ("m2", "Dos", None)]);
}

#[tokio::test]
async fn anthropic_traduce_errores_dentro_del_stream() {
    let body = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
    let srv = FakeServer::start(Arc::new(move |_| Reply {
        status: 200,
        content_type: "text/event-stream",
        body: body.to_string(),
        hang: false,
    }))
    .await;
    let e = AnthropicProvider::new()
        .with_base_url(&srv.base)
        .complete(request("m", 100), "k", &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.provider-down");
}

#[tokio::test]
async fn cancelar_antes_de_empezar_no_envia_la_peticion() {
    let srv = server(Dialect::OpenAi, Mode::Ok).await;
    let ctx = Ctx::default();
    ctx.cancel();
    let e = OpenAiCompatibleProvider::openai()
        .with_base_url(&srv.base)
        .complete(request("m", 1), "k", &ctx)
        .await
        .unwrap_err();
    assert_eq!(e.code, "ai.cancelled");
    assert!(srv.requests().is_empty());
}
