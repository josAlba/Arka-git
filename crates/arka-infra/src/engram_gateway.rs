//! F-44: Engram como memoria de agentes.
//!
//! - [`EngramHttp`] implementa [`EngramGateway`] con la API HTTP local de Engram
//!   (`engram serve`/`engram run`), nunca con su SQLite.
//! - [`EngramMcpBridge`] reenvía las herramientas `mem_*` del MCP de Arka a `engram mcp` por stdio:
//!   un proceso por petición con el lote `initialize` + llamada en stdin, sin shell.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use arka_contract::EngramObservationDto;
use arka_core::agent_memory::application::ports::{EngramGateway, EngramInstall};
use arka_core::memory::domain::external_note::canonical_project;
use arka_core::shared::{AppResult, DomainError};
use arka_core::system::domain::third_party::parse_version;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::binary::locate_program;
use crate::process::{self, RunOptions};

/// Puerto por defecto de `engram serve`.
pub const DEFAULT_PORT: u16 = 7437;
/// Consultas de la vista: el servicio es local, si tarda más algo va mal.
const HTTP_TIMEOUT: Duration = Duration::from_secs(4);
/// `/health` se consulta a menudo: corto.
const HEALTH_TIMEOUT: Duration = Duration::from_millis(800);
/// Tiempo para que el servicio responda tras `engram run -d`.
const START_WAIT: Duration = Duration::from_secs(6);
/// Una herramienta `mem_*` (incluye arrancar el proceso).
const MCP_TIMEOUT: Duration = Duration::from_secs(30);
/// Protocolo MCP que Arka anuncia a Engram.
const MCP_PROTOCOL: &str = "2025-06-18";

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Base del servicio: `ENGRAM_HTTP_URL`, `ENGRAM_PORT` o `127.0.0.1:7437`.
pub fn endpoint_from_env() -> String {
    non_empty(std::env::var("ENGRAM_HTTP_URL").ok())
        .map(|url| url.trim_end_matches('/').to_string())
        .unwrap_or_else(|| {
            let port = non_empty(std::env::var("ENGRAM_PORT").ok())
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(DEFAULT_PORT);
            format!("http://127.0.0.1:{port}")
        })
}

/// Observación tal como la devuelve la API HTTP de Engram.
#[derive(Debug, Deserialize)]
struct RawObservation {
    id: i64,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    topic_key: Option<String>,
    #[serde(default)]
    revision_count: Option<u32>,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: Option<String>,
}

impl From<RawObservation> for EngramObservationDto {
    fn from(raw: RawObservation) -> Self {
        Self {
            id: raw.id,
            kind: raw.kind,
            title: raw.title,
            content: raw.content,
            project: non_empty(raw.project),
            scope: non_empty(raw.scope),
            topic_key: non_empty(raw.topic_key),
            revision_count: raw.revision_count.unwrap_or(1).max(1),
            created_at: raw.created_at,
            updated_at: non_empty(raw.updated_at),
        }
    }
}

/// Acepta un array o `{ "results": [...] }`; descarta elementos que no encajan.
fn parse_observations(body: &str) -> AppResult<Vec<EngramObservationDto>> {
    let value: Value = serde_json::from_str(body).map_err(|e| {
        DomainError::new("engram.bad-response", format!("Respuesta no válida: {e}"))
    })?;
    let items = match value {
        Value::Array(items) => items,
        Value::Object(mut map) => match map.remove("results") {
            Some(Value::Array(items)) => items,
            _ => Vec::new(),
        },
        Value::Null => Vec::new(),
        _ => {
            return Err(DomainError::new(
                "engram.bad-response",
                "Respuesta inesperada de Engram",
            ));
        }
    };
    Ok(items
        .into_iter()
        .filter_map(|item| serde_json::from_value::<RawObservation>(item).ok())
        .map(EngramObservationDto::from)
        .collect())
}

/// Error de [`EngramHttp::get`] cuando Engram no tiene nada guardado del proyecto.
const UNKNOWN_PROJECT: &str = "engram.unknown-project";

/// ¿El cuerpo de un 404 dice que el proyecto no existe (y no que falta la ruta)?
fn is_unknown_project(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .is_ok_and(|v| v.get("code").and_then(Value::as_str) == Some("unknown_project"))
}

/// Adaptador HTTP del puerto [`EngramGateway`].
#[derive(Clone)]
pub struct EngramHttp {
    endpoint: String,
    binary: String,
    env: Vec<(String, String)>,
    /// `ENGRAM_HTTP_TOKEN`, si lo hay. Nunca se muestra ni se registra.
    token: Option<String>,
    /// El endpoint viene de `ENGRAM_HTTP_URL`/`ENGRAM_PORT` (y no del puerto por defecto).
    configured: bool,
}

/// Sin el token: nunca debe acabar en un log.
impl std::fmt::Debug for EngramHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngramHttp")
            .field("endpoint", &self.endpoint)
            .field("binary", &self.binary)
            .field("token", &self.token.as_ref().map(|_| "***"))
            .field("configured", &self.configured)
            .finish()
    }
}

impl EngramHttp {
    pub fn from_env() -> Self {
        let configured = non_empty(std::env::var("ENGRAM_HTTP_URL").ok()).is_some()
            || non_empty(std::env::var("ENGRAM_PORT").ok()).is_some();
        let mut http = Self::new(endpoint_from_env());
        http.token = non_empty(std::env::var("ENGRAM_HTTP_TOKEN").ok());
        http.configured = configured;
        http
    }

    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into().trim_end_matches('/').to_string(),
            binary: "engram".into(),
            env: Vec::new(),
            token: None,
            configured: false,
        }
    }

    /// F-21.34: token y si el endpoint es configuración explícita (pruebas).
    pub fn with_auth(mut self, token: Option<String>, configured: bool) -> Self {
        self.token = non_empty(token);
        self.configured = configured;
        self
    }

    /// ¿El endpoint lo fijó el usuario? Si no responde, es «no disponible» y no «no detectado».
    pub fn configured(&self) -> bool {
        self.configured
    }

    /// Host y puerto, sin credenciales ni ruta.
    pub fn host(&self) -> Option<String> {
        let url = reqwest::Url::parse(&self.endpoint).ok()?;
        let host = url.host_str()?;
        Some(match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        })
    }

    /// Solo en local se envía la ruta de un repositorio a Engram.
    pub fn is_loopback(&self) -> bool {
        reqwest::Url::parse(&self.endpoint)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .is_some_and(|h| matches!(h.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1"))
    }

    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }

    /// F-21.34: POST JSON. Devuelve el cuerpo de la respuesta; el error es legible y sin token.
    pub async fn post(&self, path: &str, body: &Value) -> AppResult<Value> {
        let response = self
            .authorize(Self::client(HTTP_TIMEOUT)?.post(format!("{}{path}", self.endpoint)))
            .json(body)
            .send()
            .await
            .map_err(|e| {
                let reason = if e.is_timeout() {
                    "no responde a tiempo"
                } else {
                    "no responde"
                };
                DomainError::new("engram.not-running", format!("Engram {reason}"))
            })?;
        let status = response.status();
        let reply: Value = response.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(reply);
        }
        let detail: String = reply
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(160)
            .collect();
        let message = if detail.is_empty() {
            format!("Engram respondió HTTP {}", status.as_u16())
        } else {
            format!("Engram respondió HTTP {}: {detail}", status.as_u16())
        };
        let code = if status == reqwest::StatusCode::NOT_FOUND {
            "engram.not-found"
        } else {
            "engram.http"
        };
        Err(DomainError::new(code, message))
    }

    /// Binario y entorno propios (pruebas con un almacén aislado).
    pub fn with_binary(mut self, binary: impl Into<String>, env: Vec<(String, String)>) -> Self {
        self.binary = binary.into();
        self.env = env;
        self
    }

    fn client(timeout: Duration) -> AppResult<reqwest::Client> {
        // Engram suele ser local: un proxy del entorno recibiría la consulta y el token.
        reqwest::Client::builder()
            .no_proxy()
            .timeout(timeout)
            .connect_timeout(timeout)
            .user_agent(concat!("ArkaGit/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| DomainError::new("engram.http", e.to_string()))
    }

    async fn get(&self, path: &str, query: &[(&str, String)]) -> AppResult<String> {
        let mut url = reqwest::Url::parse(&format!("{}{path}", self.endpoint))
            .map_err(|e| DomainError::new("engram.http", e.to_string()))?;
        url.query_pairs_mut()
            .extend_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
        let response = self
            .authorize(Self::client(HTTP_TIMEOUT)?.get(url))
            .send()
            .await
            .map_err(|e| {
                DomainError::new(
                    "engram.not-running",
                    format!("No se pudo contactar con Engram: {e}"),
                )
            })?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| DomainError::new("engram.http", e.to_string()))?;
        if !status.is_success() {
            let code = if status == reqwest::StatusCode::NOT_FOUND && is_unknown_project(&body) {
                UNKNOWN_PROJECT
            } else {
                "engram.http"
            };
            return Err(DomainError::new(
                code,
                format!("Engram respondió {status}: {}", body.trim()),
            ));
        }
        Ok(body)
    }

    /// Observaciones de `path`. Engram responde 404 si nadie ha guardado nada en el proyecto:
    /// para la vista es una memoria vacía, no un fallo.
    async fn observations(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> AppResult<Vec<EngramObservationDto>> {
        match self.get(path, query).await {
            Ok(body) => parse_observations(&body),
            Err(e) if e.code == UNKNOWN_PROJECT => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    fn scope(project: Option<&str>) -> (&'static str, String) {
        match project {
            Some(project) => ("project", project.to_string()),
            None => ("all_projects", "true".into()),
        }
    }

    fn binary_path(&self) -> Option<String> {
        locate_program(&self.binary)
    }
}

#[async_trait]
impl EngramGateway for EngramHttp {
    fn endpoint(&self) -> String {
        self.endpoint.clone()
    }

    async fn install(&self) -> Option<EngramInstall> {
        let binary = self.binary.clone();
        let path = tokio::task::spawn_blocking(move || locate_program(&binary))
            .await
            .ok()
            .flatten()?;
        let out = process::run(
            &path,
            &["version".to_string()],
            RunOptions {
                timeout: Some(Duration::from_secs(5)),
                env: self.env.clone(),
                ..Default::default()
            },
        )
        .await;
        let version = (out.code == 0)
            .then(|| parse_version(&out.stdout))
            .flatten();
        Some(EngramInstall { path, version })
    }

    async fn health(&self) -> Option<String> {
        let response = self
            .authorize(
                Self::client(HEALTH_TIMEOUT)
                    .ok()?
                    .get(format!("{}/health", self.endpoint)),
            )
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let value: Value = response.json().await.ok()?;
        if value.get("service").and_then(Value::as_str) != Some("engram") {
            return None;
        }
        Some(
            value
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        )
    }

    async fn project_for(&self, dir: &str) -> AppResult<Option<String>> {
        // La ruta no sale de la máquina: con un Engram remoto vale el nombre de la carpeta.
        if !self.is_loopback() {
            return Ok(std::path::Path::new(dir)
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(canonical_project));
        }
        let body = self
            .get("/project/current", &[("cwd", dir.to_string())])
            .await?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|e| DomainError::new("engram.bad-response", e.to_string()))?;
        Ok(non_empty(
            value
                .get("project")
                .and_then(Value::as_str)
                .map(str::to_string),
        ))
    }

    async fn recent(
        &self,
        project: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<EngramObservationDto>> {
        self.observations(
            "/observations/recent",
            &[Self::scope(project), ("limit", limit.to_string())],
        )
        .await
    }

    async fn search(
        &self,
        query: &str,
        project: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<EngramObservationDto>> {
        self.observations(
            "/search",
            &[
                ("q", query.to_string()),
                Self::scope(project),
                ("limit", limit.to_string()),
            ],
        )
        .await
    }

    async fn start(&self) -> AppResult<()> {
        let path = self.binary_path().ok_or_else(|| {
            DomainError::new(
                "engram.not-installed",
                "No se encuentra el binario de Engram",
            )
        })?;
        let out = process::run(
            &path,
            &["run".to_string(), "-d".to_string()],
            RunOptions {
                timeout: Some(Duration::from_secs(15)),
                env: self.env.clone(),
                ..Default::default()
            },
        )
        .await;
        if out.code != 0 {
            return Err(DomainError::new(
                "engram.start-failed",
                format!(
                    "No se pudo iniciar Engram: {}",
                    format!("{}\n{}", out.stdout, out.stderr).trim()
                ),
            ));
        }
        let deadline = Instant::now() + START_WAIT;
        while Instant::now() < deadline {
            if self.health().await.is_some() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        Err(DomainError::new(
            "engram.start-failed",
            "Engram se lanzó pero su servicio no responde todavía",
        ))
    }
}

// ───────────────────────── Puente MCP ─────────────────────────

/// Herramientas e instrucciones que anuncia `engram mcp`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BridgeCatalog {
    pub tools: Vec<Value>,
    pub instructions: Option<String>,
}

/// Cuánto vale el catálogo cacheado: si Engram se instala o actualiza se nota sin reiniciar.
const CATALOG_TTL: Duration = Duration::from_secs(300);
/// Tras un fallo se reintenta antes.
const CATALOG_RETRY: Duration = Duration::from_secs(30);
/// Perfil de herramientas de Engram para agentes.
const ENGRAM_PROFILE: &str = "--tools=agent";

/// Reenvía herramientas `mem_*` a `engram mcp`.
pub struct EngramMcpBridge {
    binary: String,
    env: Vec<(String, String)>,
    cache: Mutex<Option<(Instant, Option<BridgeCatalog>)>>,
}

impl Default for EngramMcpBridge {
    fn default() -> Self {
        Self::new("engram", Vec::new())
    }
}

impl EngramMcpBridge {
    pub fn new(binary: impl Into<String>, env: Vec<(String, String)>) -> Self {
        Self {
            binary: binary.into(),
            env,
            cache: Mutex::new(None),
        }
    }

    /// ¿Es una herramienta de Engram?
    pub fn handles(name: &str) -> bool {
        name.starts_with("mem_")
    }

    /// Catálogo de `engram mcp` (cacheado). `None` si Engram no está instalado o falla.
    pub async fn catalog(&self) -> Option<BridgeCatalog> {
        if let Some((at, cached)) = self.cache.lock().ok().and_then(|c| c.clone()) {
            let ttl = if cached.is_some() {
                CATALOG_TTL
            } else {
                CATALOG_RETRY
            };
            if at.elapsed() < ttl {
                return cached;
            }
        }
        let fresh = self.fetch_catalog().await;
        if let Ok(mut cache) = self.cache.lock() {
            *cache = Some((Instant::now(), fresh.clone()));
        }
        fresh
    }

    async fn fetch_catalog(&self) -> Option<BridgeCatalog> {
        let responses = self
            .session(None, &[json!({"method": "tools/list", "params": {}})])
            .await
            .ok()?;
        let instructions = responses
            .first()
            .and_then(|r| r.pointer("/result/instructions"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let tools = responses
            .get(1)?
            .pointer("/result/tools")?
            .as_array()?
            .iter()
            .filter(|t| {
                t.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(Self::handles)
            })
            .cloned()
            .map(with_repo_argument)
            .collect();
        Some(BridgeCatalog {
            tools,
            instructions,
        })
    }

    /// Llama a la herramienta `name` y devuelve el resultado MCP (`content`, `isError`) tal cual.
    ///
    /// `repo` es el directorio de trabajo con el que Engram resuelve el proyecto; el argumento
    /// `repo` de la llamada, si viene, tiene prioridad y no se reenvía.
    pub async fn call(&self, name: &str, args: &Value, repo: Option<&str>) -> AppResult<Value> {
        let mut args = args.clone();
        let explicit = args
            .as_object_mut()
            .and_then(|map| map.remove("repo"))
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|v| !v.trim().is_empty());
        let cwd = explicit.as_deref().or(repo);
        let responses = self
            .session(
                cwd,
                &[json!({"method": "tools/call", "params": {"name": name, "arguments": args}})],
            )
            .await?;
        let response = responses
            .get(1)
            .ok_or_else(|| DomainError::new("engram.mcp", "Engram no respondió a la llamada"))?;
        if let Some(result) = response.get("result") {
            return Ok(result.clone());
        }
        let message = response
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("error desconocido");
        Err(DomainError::new("engram.mcp", message.to_string()))
    }

    /// Lanza `engram mcp`, envía `initialize` y `requests` (ids 2…) y devuelve las respuestas
    /// en orden de id (la primera es la de `initialize`).
    async fn session(&self, cwd: Option<&str>, requests: &[Value]) -> AppResult<Vec<Value>> {
        let path = locate_program(&self.binary).ok_or_else(|| {
            DomainError::new(
                "engram.not-installed",
                "Engram no está instalado. Instálalo desde Ajustes → Software de terceros.",
            )
        })?;
        let mut lines = vec![
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {
                    "protocolVersion": MCP_PROTOCOL,
                    "capabilities": {},
                    "clientInfo": {"name": "arka-git", "version": env!("CARGO_PKG_VERSION")}
                }
            }),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        ];
        for (i, request) in requests.iter().enumerate() {
            let mut request = request.clone();
            request["jsonrpc"] = json!("2.0");
            request["id"] = json!(i + 2);
            lines.push(request);
        }
        let input = lines
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let out = process::run(
            &path,
            &["mcp".to_string(), ENGRAM_PROFILE.to_string()],
            RunOptions {
                cwd: cwd.map(PathBuf::from).filter(|p| p.is_dir()),
                input: Some(input),
                env: self.env.clone(),
                timeout: Some(MCP_TIMEOUT),
                ..Default::default()
            },
        )
        .await;
        if out.interrupted.is_some() {
            return Err(DomainError::new(
                "engram.mcp",
                "Engram tardó demasiado en responder",
            ));
        }
        let mut responses: Vec<(i64, Value)> = out
            .stdout
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
            .filter_map(|v| v.get("id").and_then(Value::as_i64).map(|id| (id, v)))
            .collect();
        if responses.is_empty() {
            return Err(DomainError::new(
                "engram.mcp",
                format!("Engram no respondió: {}", out.stderr.trim()),
            ));
        }
        responses.sort_by_key(|(id, _)| *id);
        Ok(responses.into_iter().map(|(_, v)| v).collect())
    }
}

/// Añade el argumento opcional `repo` (carpeta del repositorio) al esquema de una herramienta.
fn with_repo_argument(mut tool: Value) -> Value {
    if let Some(properties) = tool
        .pointer_mut("/inputSchema/properties")
        .and_then(Value::as_object_mut)
    {
        properties.entry("repo").or_insert_with(|| {
            json!({
                "type": "string",
                "description": "Ruta absoluta del repositorio (Arka). Por defecto, el último configurado; Engram resuelve el proyecto a partir de ella."
            })
        });
    }
    tool
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_44_parsea_observaciones_reales_de_engram() {
        let body = r#"[{"id":1,"sync_id":"obs-1","session_id":"s1","type":"decision","title":"Usar worktrees","content":"**What**: x","project":"demo","scope":"project","topic_key":"arch/worktrees","revision_count":2,"duplicate_count":1,"created_at":"2026-12-16 16:17:55","updated_at":"2026-12-16 16:17:55","rank":-0.1},{"id":"roto"}]"#;
        let list = parse_observations(body).unwrap();
        assert_eq!(list.len(), 1);
        let obs = &list[0];
        assert_eq!(obs.id, 1);
        assert_eq!(obs.kind, "decision");
        assert_eq!(obs.topic_key.as_deref(), Some("arch/worktrees"));
        assert_eq!(obs.revision_count, 2);
        assert_eq!(obs.created_at, "2026-12-16 16:17:55");
        assert!(parse_observations("null").unwrap().is_empty());
        assert!(parse_observations(r#"{"results":[]}"#).unwrap().is_empty());
        assert!(parse_observations("no json").is_err());
    }

    #[test]
    fn f_44_anade_repo_al_esquema_sin_pisar_uno_existente() {
        let tool = json!({"name": "mem_save", "inputSchema": {"type": "object", "properties": {"title": {"type": "string"}}}});
        let tool = with_repo_argument(tool);
        assert_eq!(
            tool.pointer("/inputSchema/properties/repo/type"),
            Some(&json!("string"))
        );
        assert!(tool.pointer("/inputSchema/properties/title").is_some());
        let sin_esquema = with_repo_argument(json!({"name": "mem_x"}));
        assert!(sin_esquema.get("inputSchema").is_none());
    }

    #[test]
    fn f_44_solo_reenvia_herramientas_mem() {
        assert!(EngramMcpBridge::handles("mem_save"));
        assert!(!EngramMcpBridge::handles("search"));
        assert!(!EngramMcpBridge::handles("memory_save"));
    }

    #[tokio::test]
    async fn f_44_sin_binario_no_hay_catalogo_y_la_llamada_falla_claro() {
        let bridge = EngramMcpBridge::new("arka-engram-inexistente-123", Vec::new());
        assert!(bridge.catalog().await.is_none());
        let err = bridge.call("mem_save", &json!({}), None).await.unwrap_err();
        assert_eq!(err.code, "engram.not-installed");
    }

    #[tokio::test]
    async fn f_44_sin_servicio_health_es_none() {
        // Puerto 9 (discard): nadie escucha en loopback.
        let gateway = EngramHttp::new("http://127.0.0.1:9");
        assert!(gateway.health().await.is_none());
        assert_eq!(
            gateway.recent(None, 5).await.unwrap_err().code,
            "engram.not-running"
        );
    }

    #[tokio::test]
    async fn f_44_health_lee_la_version_de_un_engram_local() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 2048]).await;
            let body = r#"{"service":"engram","version":"1.2.3"}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        });
        let health = EngramHttp::new(base).health().await;
        assert_eq!(health.as_deref(), Some("1.2.3"));
    }

    /// Engram falso que responde siempre lo mismo.
    async fn engram_replying(status: &'static str, body: &'static str) -> EngramHttp {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let _ = socket.read(&mut [0; 2048]).await;
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        EngramHttp::new(base)
    }

    #[tokio::test]
    async fn f_44_un_proyecto_sin_memoria_es_una_lista_vacia() {
        let gateway = engram_replying(
            "404 Not Found",
            r#"{"available_projects":["otro"],"code":"unknown_project","error":"project \"arka\" not found"}"#,
        )
        .await;
        assert!(gateway.recent(Some("arka"), 5).await.unwrap().is_empty());
        assert!(
            gateway
                .search("x", Some("arka"), 5)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn f_44_otros_fallos_de_engram_siguen_siendo_errores() {
        for (status, body) in [
            ("404 Not Found", "404 page not found"),
            ("404 Not Found", r#"{"error":"not found"}"#),
            ("500 Internal Server Error", r#"{"code":"unknown_project"}"#),
        ] {
            let gateway = engram_replying(status, body).await;
            let err = gateway.recent(Some("arka"), 5).await.unwrap_err();
            assert_eq!(err.code, "engram.http", "{status} {body}");
            assert!(err.message.contains(body), "{}", err.message);
        }
    }

    /// Repite en otro proceso las pruebas contra un Engram local, con un proxy que no existe.
    #[tokio::test]
    async fn f_44_engram_no_pasa_por_el_proxy_del_entorno() {
        for test in [
            "engram_gateway::tests::f_44_health_lee_la_version_de_un_engram_local",
            "engram::tests::f_21_25_un_servidor_tcp_local_devuelve_resultados",
        ] {
            let out = tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", test])
                .env("http_proxy", "http://127.0.0.1:9")
                .env_remove("no_proxy")
                .env_remove("NO_PROXY")
                .output()
                .await
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success(), "{text}");
            assert!(text.contains("1 passed"), "{text}");
        }
    }

    #[tokio::test]
    async fn f_44_a_un_engram_remoto_no_se_le_envia_la_ruta_del_repositorio() {
        // `.invalid` nunca resuelve: cualquier petición de red fallaría.
        let gateway = EngramHttp::new("http://engram.invalid:7437");
        let project = gateway.project_for("/home/ana/code/Arka--Git").await;
        assert_eq!(project.unwrap().as_deref(), Some("arka-git"));
        assert_eq!(gateway.project_for("/").await.unwrap(), None);
    }

    /// Extremo a extremo con el Engram real, si está instalado: guarda por el puente MCP y lo lee
    /// por la API HTTP, con un almacén aislado en un directorio temporal y un puerto libre.
    #[tokio::test]
    async fn f_44_extremo_a_extremo_con_engram_real() {
        let Some(binary) = locate_program("engram") else {
            return;
        };
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir(repo.path().join(".git")).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let env = vec![
            (
                "ENGRAM_DATA_DIR".to_string(),
                data.path().to_string_lossy().into_owned(),
            ),
            ("ENGRAM_PORT".to_string(), port.to_string()),
        ];
        let mut server = tokio::process::Command::new(&binary)
            .args(["serve", &port.to_string()])
            .envs(env.iter().cloned())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();

        let bridge = EngramMcpBridge::new(binary.clone(), env.clone());
        let catalog = bridge.catalog().await.expect("catálogo de engram mcp");
        assert!(catalog.tools.iter().any(
            |t| t["name"] == "mem_save" && t.pointer("/inputSchema/properties/repo").is_some()
        ));
        let repo_path = repo.path().to_string_lossy().into_owned();
        let result = bridge
            .call(
                "mem_save",
                &json!({"title": "Puente Arka", "type": "discovery", "content": "**What**: puente\n**Why**: e2e", "repo": repo_path}),
                None,
            )
            .await
            .unwrap();
        // Engram omite `isError` cuando todo va bien.
        assert_ne!(result.get("isError"), Some(&json!(true)), "{result}");

        let gateway = EngramHttp::new(format!("http://127.0.0.1:{port}")).with_binary(binary, env);
        let deadline = Instant::now() + Duration::from_secs(10);
        while gateway.health().await.is_none() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(gateway.install().await.unwrap().version.is_some());
        let project = gateway.project_for(&repo_path).await.unwrap().unwrap();
        let recent = gateway.recent(Some(&project), 10).await.unwrap();
        assert_eq!(recent.len(), 1, "{recent:?}");
        assert_eq!(recent[0].title, "Puente Arka");
        assert_eq!(recent[0].kind, "discovery");
        let found = gateway.search("puente", None, 10).await.unwrap();
        assert_eq!(found.len(), 1);
        // Un proyecto en el que nadie ha guardado nada no es un fallo.
        assert!(
            gateway
                .recent(Some("sin-memoria"), 10)
                .await
                .unwrap()
                .is_empty()
        );
        let _ = server.kill().await;
    }
}
