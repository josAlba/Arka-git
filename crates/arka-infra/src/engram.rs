//! F-21.25: enriquecedor opcional de contexto (Engram) por HTTP.
//!
//! Es una mejora, nunca un requisito: si no hay endpoint, tarda demasiado o responde algo
//! inesperado, devuelve una lista vacía y el compilador de contexto sigue sin bloquearse.

use std::time::Duration;

use arka_contract::ContextEnrichmentDto;
use arka_core::memory::application::ports::ContextEnricher;
use arka_core::memory::domain::external_note::is_arka_key;
use arka_core::shared::AppResult;
use async_trait::async_trait;
use serde_json::Value;

/// Tiempo máximo de una consulta a Engram.
const DEFAULT_TIMEOUT: Duration = Duration::from_millis(1500);
/// Campos aceptados para el texto de cada resultado, por orden de preferencia.
const TEXT_FIELDS: &[&str] = &["text", "content", "summary"];
/// Campos aceptados como referencia estable.
const REFERENCE_FIELDS: &[&str] = &["reference", "id", "source"];
/// Campos aceptados para la fecha.
const DATE_FIELDS: &[&str] = &["date", "created_at"];

/// Cliente opcional de Engram. La configuración llega del entorno, no de la UI.
#[derive(Debug, Clone)]
pub struct EngramEnricher {
    endpoint: Option<String>,
    token: Option<String>,
    timeout: Duration,
}

impl EngramEnricher {
    /// Lee `ENGRAM_HTTP_URL` o, en su defecto, `ENGRAM_PORT` en localhost.
    ///
    /// Si no hay endpoint devuelve un enriquecedor nulo: la consulta no falla.
    pub fn from_env() -> Self {
        let endpoint = non_empty(std::env::var("ENGRAM_HTTP_URL").ok()).or_else(|| {
            non_empty(std::env::var("ENGRAM_PORT").ok())
                .map(|port| format!("http://127.0.0.1:{port}"))
        });
        let token = non_empty(std::env::var("ENGRAM_HTTP_TOKEN").ok());
        Self::new(endpoint, token, DEFAULT_TIMEOUT)
    }

    pub fn new(endpoint: Option<String>, token: Option<String>, timeout: Duration) -> Self {
        Self {
            endpoint: endpoint
                .map(|endpoint| endpoint.trim().trim_end_matches('/').to_string())
                .filter(|endpoint| !endpoint.is_empty()),
            token: token
                .map(|token| token.trim().to_string())
                .filter(|token| !token.is_empty()),
            timeout,
        }
    }

    /// Enriquecedor explícitamente desactivado (mismo comportamiento que sin endpoint).
    pub fn disabled() -> Self {
        Self::new(None, None, DEFAULT_TIMEOUT)
    }

    pub fn endpoint(&self) -> Option<&str> {
        self.endpoint.as_deref()
    }

    fn client(&self) -> Option<reqwest::Client> {
        // Engram suele ser local: un proxy del entorno recibiría la consulta y el token.
        reqwest::Client::builder()
            .no_proxy()
            .timeout(self.timeout)
            .connect_timeout(self.timeout)
            .user_agent(concat!("ArkaGit/", env!("CARGO_PKG_VERSION")))
            .build()
            .ok()
    }

    /// Una petición GET. `None` significa «ruta no encontrada» para probar `/api/search`;
    /// cualquier otro fallo se degrada a una lista vacía.
    async fn fetch(
        &self,
        client: &reqwest::Client,
        url: &str,
        repo: &str,
        task: &str,
        limit: usize,
    ) -> Option<Vec<ContextEnrichmentDto>> {
        let mut target = reqwest::Url::parse(url).ok()?;
        let loopback = matches!(
            target.host_str(),
            Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
        );
        {
            let mut pairs = target.query_pairs_mut();
            // F-21.34: Engram exige `q` (sin él responde 400); `query` se mantiene para servidores
            // compatibles antiguos.
            pairs.append_pair("q", task);
            pairs.append_pair("query", task);
            pairs.append_pair("limit", &limit.to_string());
            if loopback && !repo.trim().is_empty() {
                // Engram resuelve el proyecto del repositorio igual que para sus agentes.
                pairs.append_pair("cwd", repo);
            }
        }
        let mut request = client.get(target);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(_) => return Some(Vec::new()),
        };
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return None;
        }
        if !response.status().is_success() {
            return Some(Vec::new());
        }
        match response.text().await {
            Ok(body) => Some(parse_results(&body, limit)),
            Err(_) => Some(Vec::new()),
        }
    }
}

#[async_trait]
impl ContextEnricher for EngramEnricher {
    async fn enrich(
        &self,
        repo: &str,
        task: &str,
        limit: usize,
    ) -> AppResult<Vec<ContextEnrichmentDto>> {
        let Some(endpoint) = &self.endpoint else {
            return Ok(Vec::new());
        };
        let Some(client) = self.client() else {
            return Ok(Vec::new());
        };
        let limit = limit.max(1);
        let endpoint = endpoint.trim_end_matches('/');

        if endpoint.ends_with("/search") || endpoint.ends_with("/api/search") {
            return Ok(self
                .fetch(&client, endpoint, repo, task, limit)
                .await
                .unwrap_or_default());
        }

        match self
            .fetch(&client, &format!("{endpoint}/search"), repo, task, limit)
            .await
        {
            Some(results) => Ok(results),
            None => Ok(self
                .fetch(
                    &client,
                    &format!("{endpoint}/api/search"),
                    repo,
                    task,
                    limit,
                )
                .await
                .unwrap_or_default()),
        }
    }
}

/// Enriquecedor nulo: valor por defecto cuando Engram no está configurado.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullEnricher;

#[async_trait]
impl ContextEnricher for NullEnricher {
    async fn enrich(
        &self,
        _repo: &str,
        _task: &str,
        _limit: usize,
    ) -> AppResult<Vec<ContextEnrichmentDto>> {
        Ok(Vec::new())
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Acepta `[ … ]` o `{ "results": [ … ] }` (también `items`/`data`) con campos tolerantes.
fn parse_results(body: &str, limit: usize) -> Vec<ContextEnrichmentDto> {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let items = value
        .as_array()
        .or_else(|| value.get("results").and_then(Value::as_array))
        .or_else(|| value.get("items").and_then(Value::as_array))
        .or_else(|| value.get("data").and_then(Value::as_array));
    let Some(items) = items else {
        return Vec::new();
    };
    items
        .iter()
        // F-21.34: las notas que publicó Arka ya están en la memoria local.
        .filter(|item| {
            !item
                .get("topic_key")
                .and_then(Value::as_str)
                .is_some_and(is_arka_key)
        })
        .filter_map(|item| {
            let text = item
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .or_else(|| field(item, TEXT_FIELDS))?;
            Some(ContextEnrichmentDto {
                source: "engram".into(),
                text,
                reference: field(item, REFERENCE_FIELDS),
                date: field(item, DATE_FIELDS),
            })
        })
        .take(limit)
        .collect()
}

fn field(value: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        let Some(field) = value.get(*key) else {
            continue;
        };
        let text = match field {
            Value::String(text) => text.trim().to_string(),
            Value::Number(number) => number.to_string(),
            Value::Bool(boolean) => boolean.to_string(),
            _ => continue,
        };
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    async fn serve_once(body: &'static str) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut buffer = [0u8; 2048];
            let _ = socket.read(&mut buffer).await;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(response.as_bytes()).await;
        });
        (format!("http://{address}"), handle)
    }

    #[tokio::test]
    async fn f_21_25_sin_endpoint_devuelve_vacio_sin_error() {
        let enricher = EngramEnricher::new(None, None, Duration::from_millis(100));
        let result = enricher.enrich("/repo", "tarea", 5).await.unwrap();
        assert!(result.is_empty());
        assert!(EngramEnricher::disabled().endpoint().is_none());
        assert!(
            NullEnricher
                .enrich("/repo", "tarea", 5)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn f_21_25_parsea_array_y_objeto_con_campos_tolerantes() {
        let array = r#"[{"content":"recuerdo uno","id":42,"created_at":"2026-12-05"}]"#;
        let parsed = parse_results(array, 5);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].source, "engram");
        assert_eq!(parsed[0].text, "recuerdo uno");
        assert_eq!(parsed[0].reference.as_deref(), Some("42"));
        assert_eq!(parsed[0].date.as_deref(), Some("2026-12-05"));

        let object =
            r#"{"results":[{"summary":"resumen"},{"text":""},{"text":"otro","source":"ref"}]}"#;
        let parsed = parse_results(object, 5);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].text, "resumen");
        assert_eq!(parsed[1].text, "otro");
        assert_eq!(parsed[1].reference.as_deref(), Some("ref"));

        assert!(parse_results("{}", 5).is_empty());
        assert!(parse_results("no es json", 5).is_empty());
    }

    #[tokio::test]
    async fn f_21_25_un_servidor_tcp_local_devuelve_resultados() {
        let body = r#"{"results":[{"content":"el parser usa Pratt","reference":"mem-1","created_at":"2026-12-01"}]}"#;
        let (endpoint, server) = serve_once(body).await;
        let enricher = EngramEnricher::new(Some(endpoint), None, Duration::from_secs(1));

        let result = enricher.enrich("/repo", "parser", 3).await.unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "el parser usa Pratt");
        assert_eq!(result[0].reference.as_deref(), Some("mem-1"));
        assert_eq!(result[0].date.as_deref(), Some("2026-12-01"));
        server.await.unwrap();
    }

    #[test]
    fn f_21_34_no_relee_las_notas_que_publico_arka() {
        let body = r#"[{"content":"nota de arka","topic_key":"arka/commit/abc"},{"content":"decisión del equipo","topic_key":"architecture/auth"}]"#;
        let parsed = parse_results(body, 5);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].text, "decisión del equipo");
    }

    #[tokio::test]
    async fn f_21_25_busca_con_q_y_el_repositorio_como_cwd() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 2048];
            let n = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..n]).to_string();
            let body = r#"[{"content":"recuerdo"}]"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(response.as_bytes()).await;
            request
        });
        let enricher = EngramEnricher::new(
            Some(format!("http://{address}")),
            None,
            Duration::from_secs(1),
        );
        let result = enricher.enrich("/srv/arka", "parser", 3).await.unwrap();
        assert_eq!(result.len(), 1);
        let request = server.await.unwrap();
        let target = request.split_whitespace().nth(1).unwrap().to_string();
        assert!(target.starts_with("/search?q=parser"), "{target}");
        assert!(target.contains("cwd=%2Fsrv%2Farka"), "{target}");
    }

    #[tokio::test]
    async fn f_21_25_reintenta_api_search_tras_404() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let body = r#"[{"text":"desde api"}]"#;
        let server = tokio::spawn(async move {
            for attempt in 0..2 {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let mut buffer = [0u8; 2048];
                let _ = socket.read(&mut buffer).await;
                let response = if attempt == 0 {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    )
                };
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        let enricher = EngramEnricher::new(
            Some(format!("http://{address}")),
            None,
            Duration::from_secs(1),
        );

        let result = enricher.enrich("/repo", "algo", 5).await.unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "desde api");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn f_21_25_el_timeout_degrada_a_vacio() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut buffer = [0u8; 2048];
            let _ = socket.read(&mut buffer).await;
            // Más lento que el timeout del cliente.
            tokio::time::sleep(Duration::from_secs(3)).await;
            let _ = socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]")
                .await;
        });
        let enricher = EngramEnricher::new(
            Some(format!("http://{address}")),
            None,
            Duration::from_millis(150),
        );

        let started = Instant::now();
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            enricher.enrich("/repo", "tarea lenta", 5),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(result.is_empty());
        assert!(started.elapsed() < Duration::from_secs(1));
        server.abort();
    }
}
