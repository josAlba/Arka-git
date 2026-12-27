//! F-21.5/F-21.6: servidor MCP loopback y configuración de clientes.
//!
//! El servidor escucha **solo** en `127.0.0.1`, exige un token efímero por proceso y es de
//! solo lectura. Habla un subconjunto de MCP Streamable HTTP con JSON-RPC 2.0 por
//! `POST /mcp`; `/health` es público y no revela datos.
//!
//! Decisiones:
//! - Claude Code se configura en `~/.claude.json` (ámbito de usuario del CLI, no el
//!   `claude_desktop_config.json` de Claude Desktop).
//! - Codex en `~/.codex/config.toml`, OpenCode en `~/.config/opencode/opencode.json`.
//! - El token vive en `mcp-session.json` (0600) y nunca se expone en `status`.
//! - `stop` invalida el token y cierra el listener: las conexiones nuevas se rechazan.
//!
//! Además del puerto `ContextFacade`, se define [`ContextOps`] para poder servir las
//! consultas de grafo del servicio concreto (`MemoryService`) sin que el núcleo dependa
//! de este crate. Cuando solo se dispone de `Arc<dyn ContextFacade>` se usa una
//! degradación explícita y de solo lectura.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use arka_contract::{
    ContextBundleDto, ContextIntentDto, ContextScopeDto, DecisionExplanationDto,
    McpClientConfigDto, McpClientDto, McpStatusDto, MemoryConsumerDto, MemoryGraphStatsDto,
    MemoryRepoMap, MemorySearchDto, MemoryStatusDto, RepoMapDto, RepoMapSymbolDto,
    SymbolEvolutionDto,
};
use arka_core::memory::application::{ContextFacade, MemoryService};
use arka_core::memory::domain::context::ContextRequest;
use arka_core::shared::{AppResult, Ctx, DomainError};
use async_trait::async_trait;
use chrono::Utc;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use crate::engram_gateway::EngramMcpBridge;
use uuid::Uuid;

const HOST: &str = "127.0.0.1";
const SESSION_FILE: &str = "mcp-session.json";
const PROTOCOL_VERSION: &str = "2025-06-18";
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_REPO_MAP_BUDGET: u64 = 24_000;
const TOML_START: &str = "# >>> arka-git MCP";
/// F-44.2: cómo debe usar el agente la memoria de Engram expuesta por Arka.
const ENGRAM_GUIDANCE: &str = "\n\nMemoria persistente (Engram) incluida: las herramientas mem_* son las de Engram y no \
hace falta configurar Engram aparte. Al empezar, consulta mem_context o mem_search. Cuando descubras algo que merezca \
recordarse (una decisión y su porqué, un bug corregido y su causa, un patrón, una configuración no obvia), guárdalo en \
el momento con mem_save (título corto, tipo y contenido con **What**, **Why**, **Where** y **Learned**). Al cerrar \
una tarea importante, usa mem_session_summary. Engram resuelve el proyecto a partir del repositorio: pasa «repo» si \
trabajas en uno distinto del último configurado.";
const TOML_END: &str = "# <<< arka-git MCP";

const KNOWN_CLIENTS: [(&str, &str); 3] = [
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("opencode", "OpenCode"),
];

// ───────────────────────── Operaciones de contexto ─────────────────────────

/// Consultas de solo lectura que consume el servidor MCP.
///
/// `MemoryService` la implementa delegando en su API pública. `Arc<dyn ContextFacade>`
/// también la implementa con una degradación honesta para las operaciones de grafo que
/// ese puerto no expone (repo map sin módulos, vecinos a partir del bundle, etc.).
#[async_trait]
pub trait ContextOps: Send + Sync {
    async fn repo_map(&self, request: &MemoryRepoMap) -> AppResult<RepoMapDto>;
    async fn search(&self, repo: &str, query: &str, limit: u32) -> AppResult<MemorySearchDto>;
    async fn get_context(&self, request: ContextRequest) -> AppResult<ContextBundleDto>;
    async fn explain(&self, repo: &str, topic: &str) -> AppResult<DecisionExplanationDto>;
    async fn symbol_evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<SymbolEvolutionDto>;
    async fn neighbors(
        &self,
        repo: &str,
        id: &str,
        direction: &str,
    ) -> AppResult<Vec<MemoryConsumerDto>>;
    async fn shortest_path(&self, repo: &str, from: &str, to: &str) -> AppResult<Vec<String>>;
    async fn god_nodes(&self, repo: &str, limit: u32) -> AppResult<Vec<RepoMapSymbolDto>>;
    async fn graph_stats(&self, repo: &str) -> AppResult<MemoryGraphStatsDto>;
}

#[async_trait]
impl ContextOps for MemoryService {
    async fn repo_map(&self, request: &MemoryRepoMap) -> AppResult<RepoMapDto> {
        MemoryService::repo_map(self, request).await
    }

    async fn search(&self, repo: &str, query: &str, limit: u32) -> AppResult<MemorySearchDto> {
        MemoryService::search(self, repo, query, limit).await
    }

    async fn get_context(&self, request: ContextRequest) -> AppResult<ContextBundleDto> {
        MemoryService::get_context(self, request).await
    }

    async fn explain(&self, repo: &str, topic: &str) -> AppResult<DecisionExplanationDto> {
        MemoryService::explain(self, repo, topic).await
    }

    async fn symbol_evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<SymbolEvolutionDto> {
        MemoryService::evolution(self, repo, path, symbol, limit).await
    }

    async fn neighbors(
        &self,
        repo: &str,
        id: &str,
        direction: &str,
    ) -> AppResult<Vec<MemoryConsumerDto>> {
        MemoryService::neighbors(self, repo, id, direction).await
    }

    async fn shortest_path(&self, repo: &str, from: &str, to: &str) -> AppResult<Vec<String>> {
        MemoryService::shortest_path(self, repo, from, to).await
    }

    async fn god_nodes(&self, repo: &str, limit: u32) -> AppResult<Vec<RepoMapSymbolDto>> {
        MemoryService::god_nodes(self, repo, limit).await
    }

    async fn graph_stats(&self, repo: &str) -> AppResult<MemoryGraphStatsDto> {
        MemoryService::graph_stats(self, repo).await
    }
}

/// Degradación cuando el llamador solo entrega el puerto [`ContextFacade`].
///
/// No inventa aristas: el repo map se deriva del bundle (fragmentos como símbolos
/// centrales), los vecinos del propio bundle y las estadísticas del estado del índice.
#[async_trait]
impl ContextOps for dyn ContextFacade {
    async fn repo_map(&self, request: &MemoryRepoMap) -> AppResult<RepoMapDto> {
        let bundle = ContextFacade::get_context(
            self,
            ContextRequest {
                repo: request.repo.clone(),
                task: String::new(),
                intent: ContextIntentDto::Implement,
                scope: ContextScopeDto::Repo,
                budget_bytes: request.budget_bytes,
                client: request.client.clone(),
                symbol: None,
            },
        )
        .await?;
        Ok(repo_map_from_bundle(bundle, request))
    }

    async fn search(&self, repo: &str, query: &str, limit: u32) -> AppResult<MemorySearchDto> {
        ContextFacade::search(self, repo, query, limit).await
    }

    async fn get_context(&self, request: ContextRequest) -> AppResult<ContextBundleDto> {
        ContextFacade::get_context(self, request).await
    }

    async fn explain(&self, repo: &str, topic: &str) -> AppResult<DecisionExplanationDto> {
        ContextFacade::explain(self, repo, topic).await
    }

    async fn symbol_evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<SymbolEvolutionDto> {
        ContextFacade::symbol_evolution(self, repo, path, symbol, limit).await
    }

    async fn neighbors(
        &self,
        repo: &str,
        id: &str,
        _direction: &str,
    ) -> AppResult<Vec<MemoryConsumerDto>> {
        let bundle = ContextFacade::get_context(
            self,
            ContextRequest {
                repo: repo.to_string(),
                task: String::new(),
                intent: ContextIntentDto::Explain,
                scope: ContextScopeDto::Symbol,
                budget_bytes: 12_000,
                client: None,
                symbol: Some(id.to_string()),
            },
        )
        .await?;
        Ok(bundle
            .fragments
            .into_iter()
            .filter(|f| f.symbol_id != id)
            .map(|f| MemoryConsumerDto {
                symbol_id: f.symbol_id,
                name: f.name,
                path: f.path,
                line: f.start_line,
                confidence: f.confidence,
            })
            .collect())
    }

    async fn shortest_path(&self, _repo: &str, _from: &str, _to: &str) -> AppResult<Vec<String>> {
        Ok(Vec::new())
    }

    async fn god_nodes(&self, repo: &str, limit: u32) -> AppResult<Vec<RepoMapSymbolDto>> {
        let map = self
            .repo_map(&MemoryRepoMap {
                repo: repo.to_string(),
                budget_bytes: DEFAULT_REPO_MAP_BUDGET,
                cursor: None,
                client: None,
            })
            .await?;
        Ok(map
            .central_symbols
            .into_iter()
            .take(limit.clamp(1, 200) as usize)
            .collect())
    }

    async fn graph_stats(&self, repo: &str) -> AppResult<MemoryGraphStatsDto> {
        let status: MemoryStatusDto = ContextFacade::status(self, repo, &Ctx::default()).await?;
        Ok(MemoryGraphStatsDto {
            nodes: status.symbols,
            edges: status.edges,
            ambiguous_edges: 0,
            modules: 0,
            tests: status.tests,
            gaps: 0,
        })
    }
}

/// Adaptador que permite aceptar `Arc<F>` para cualquier `F: ContextOps` (incluido
/// `dyn ContextFacade`) sin exigir `F: Sized` en la firma de [`McpServer::new`].
struct OpsAdapter<F: ?Sized>(Arc<F>);

#[async_trait]
impl<F> ContextOps for OpsAdapter<F>
where
    F: ContextOps + 'static + ?Sized,
{
    async fn repo_map(&self, request: &MemoryRepoMap) -> AppResult<RepoMapDto> {
        self.0.repo_map(request).await
    }

    async fn search(&self, repo: &str, query: &str, limit: u32) -> AppResult<MemorySearchDto> {
        self.0.search(repo, query, limit).await
    }

    async fn get_context(&self, request: ContextRequest) -> AppResult<ContextBundleDto> {
        self.0.get_context(request).await
    }

    async fn explain(&self, repo: &str, topic: &str) -> AppResult<DecisionExplanationDto> {
        self.0.explain(repo, topic).await
    }

    async fn symbol_evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<SymbolEvolutionDto> {
        self.0.symbol_evolution(repo, path, symbol, limit).await
    }

    async fn neighbors(
        &self,
        repo: &str,
        id: &str,
        direction: &str,
    ) -> AppResult<Vec<MemoryConsumerDto>> {
        self.0.neighbors(repo, id, direction).await
    }

    async fn shortest_path(&self, repo: &str, from: &str, to: &str) -> AppResult<Vec<String>> {
        self.0.shortest_path(repo, from, to).await
    }

    async fn god_nodes(&self, repo: &str, limit: u32) -> AppResult<Vec<RepoMapSymbolDto>> {
        self.0.god_nodes(repo, limit).await
    }

    async fn graph_stats(&self, repo: &str) -> AppResult<MemoryGraphStatsDto> {
        self.0.graph_stats(repo).await
    }
}

fn repo_map_from_bundle(bundle: ContextBundleDto, request: &MemoryRepoMap) -> RepoMapDto {
    let central_symbols: Vec<RepoMapSymbolDto> = bundle
        .fragments
        .iter()
        .map(|f| RepoMapSymbolDto {
            id: f.symbol_id.clone(),
            name: f.name.clone(),
            kind: f.kind.clone(),
            path: f.path.clone(),
            line: f.start_line,
            score: f.token_estimate,
            tests: 0,
        })
        .collect();
    RepoMapDto {
        repo: if bundle.repo.is_empty() {
            request.repo.clone()
        } else {
            bundle.repo.clone()
        },
        indexed_rev: bundle.indexed_rev,
        head_rev: bundle.head_rev,
        stale: bundle.stale,
        dirty: bundle.dirty,
        budget_bytes: bundle.budget_bytes.max(512),
        used_bytes: bundle.used_bytes,
        truncated: bundle.truncated,
        next_cursor: bundle.next_cursor,
        modules: Vec::new(),
        central_symbols,
        entry_points: Vec::new(),
        tests: Vec::new(),
        negative_facts: bundle.negative_facts,
    }
}

// ───────────────────────── Servidor ─────────────────────────

/// Servidor MCP loopback del proceso.
pub struct McpServer {
    inner: Arc<Inner>,
}

impl McpServer {
    /// Crea el servidor exponiendo el puerto [`ContextFacade`].
    ///
    /// Las consultas de grafo que ese puerto no expone se degradan de forma explícita;
    /// para el soporte completo usa [`McpServer::new_with_ops`] con un `MemoryService`.
    pub fn new(facade: Arc<dyn ContextFacade>, data_dir: PathBuf) -> Self {
        Self::from_ops(Arc::new(OpsAdapter(facade)), data_dir)
    }

    /// Crea el servidor con una implementación completa de [`ContextOps`].
    pub fn new_with_ops(ops: Arc<dyn ContextOps>, data_dir: PathBuf) -> Self {
        Self::from_ops(ops, data_dir)
    }

    fn from_ops(ops: Arc<dyn ContextOps>, data_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(Inner::new(ops, data_dir)),
        }
    }

    /// Sustituye el directorio base de configuración de clientes (útil en pruebas).
    pub fn with_home(self, home: impl Into<PathBuf>) -> Self {
        *lock(&self.inner.home) = home.into();
        self
    }

    /// F-44.2: expone las herramientas `mem_*` de Engram (si está instalado) en este servidor.
    pub fn with_engram(self, bridge: Arc<EngramMcpBridge>) -> Self {
        *lock(&self.inner.engram) = Some(bridge);
        self
    }
}

impl arka_core::memory::application::McpControl for McpServer {
    fn status(&self) -> McpStatusDto {
        self.inner.status()
    }

    fn start(&self) -> AppResult<()> {
        self.inner.start()
    }

    fn stop(&self) -> AppResult<()> {
        self.inner.stop()
    }

    fn configure(
        &self,
        client: &str,
        repo: Option<&str>,
        write: bool,
    ) -> AppResult<McpClientConfigDto> {
        self.inner.configure(client, repo, write)
    }

    fn revoke(&self, client: &str) -> AppResult<()> {
        self.inner.revoke(client)
    }
}

#[derive(Default, Clone)]
struct ClientState {
    authorized: bool,
    last_seen: Option<String>,
}

struct State {
    token: Option<String>,
    port: Option<u16>,
    clients: BTreeMap<String, ClientState>,
    last_repo: Option<String>,
    accept_thread: Option<JoinHandle<()>>,
}

impl State {
    fn new() -> Self {
        let mut clients = BTreeMap::new();
        for (id, _) in KNOWN_CLIENTS {
            clients.insert(id.to_string(), ClientState::default());
        }
        Self {
            token: None,
            port: None,
            clients,
            last_repo: None,
            accept_thread: None,
        }
    }
}

struct Inner {
    ops: Arc<dyn ContextOps>,
    data_dir: PathBuf,
    home: Mutex<PathBuf>,
    runtime: Option<Runtime>,
    running: AtomicBool,
    state: Mutex<State>,
    /// F-44.2: puente opcional a `engram mcp`.
    engram: Mutex<Option<Arc<EngramMcpBridge>>>,
    /// Conexiones que se están atendiendo.
    connections: Arc<AtomicUsize>,
}

/// Conexiones simultáneas como máximo. Cada una ocupa un hilo desde antes de comprobar el token, y
/// cualquier proceso local puede abrirlas.
const MAX_CONNECTIONS: usize = 32;

/// Plaza de una conexión; se libera al terminar.
struct ConnectionSlot(Arc<AtomicUsize>);

impl ConnectionSlot {
    fn take(count: &Arc<AtomicUsize>) -> Option<Self> {
        let slot = Self(Arc::clone(count));
        (count.fetch_add(1, Ordering::SeqCst) < MAX_CONNECTIONS).then_some(slot)
    }
}

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Inner {
    fn new(ops: Arc<dyn ContextOps>, data_dir: PathBuf) -> Self {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("arka-mcp-rt")
            .enable_all()
            .build()
            .ok();
        Self {
            ops,
            data_dir,
            home: Mutex::new(home_dir()),
            runtime,
            running: AtomicBool::new(false),
            state: Mutex::new(State::new()),
            engram: Mutex::new(None),
            connections: Arc::default(),
        }
    }

    fn session_path(&self) -> PathBuf {
        self.data_dir.join(SESSION_FILE)
    }

    fn status(&self) -> McpStatusDto {
        let state = lock(&self.state);
        let running = self.running.load(Ordering::SeqCst);
        let token_hint = state.token.as_deref().map(last_four);
        let clients = KNOWN_CLIENTS
            .iter()
            .map(|(id, name)| {
                let client = state.clients.get(*id).cloned().unwrap_or_default();
                McpClientDto {
                    id: (*id).to_string(),
                    name: (*name).to_string(),
                    connected: running && client.authorized,
                    authorized: client.authorized,
                    config_path: self
                        .config_path(id)
                        .ok()
                        .map(|path| path.display().to_string()),
                    last_seen: client.last_seen,
                }
            })
            .collect();
        McpStatusDto {
            enabled: state.token.is_some(),
            running,
            host: HOST.to_string(),
            port: state.port,
            endpoint: state.port.map(endpoint_for),
            clients,
            token_hint,
            message: None,
        }
    }

    fn start(self: &Arc<Self>) -> AppResult<()> {
        {
            let state = lock(&self.state);
            if self.running.load(Ordering::SeqCst) && state.port.is_some() {
                return Ok(());
            }
        }

        let listener = TcpListener::bind((HOST, 0)).map_err(|e| {
            DomainError::new("mcp.bind", format!("No se pudo abrir 127.0.0.1:0: {e}"))
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|e| DomainError::new("mcp.bind", format!("Modo no bloqueante: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| DomainError::new("mcp.bind", format!("Dirección local: {e}")))?
            .port();
        let token = Uuid::new_v4().to_string();
        let endpoint = endpoint_for(port);

        self.write_session(&token, port, &endpoint)?;

        self.running.store(true, Ordering::SeqCst);
        {
            let mut state = lock(&self.state);
            state.token = Some(token);
            state.port = Some(port);
        }

        let inner = Arc::clone(self);
        let handle = match thread::Builder::new()
            .name("arka-mcp-accept".to_string())
            .spawn(move || Inner::accept_loop(inner, listener))
        {
            Ok(handle) => handle,
            Err(e) => {
                self.running.store(false, Ordering::SeqCst);
                let mut state = lock(&self.state);
                state.token = None;
                state.port = None;
                let _ = fs::remove_file(self.session_path());
                return Err(DomainError::new(
                    "mcp.thread",
                    format!("No se pudo iniciar el hilo aceptador: {e}"),
                ));
            }
        };
        lock(&self.state).accept_thread = Some(handle);
        Ok(())
    }

    fn stop(&self) -> AppResult<()> {
        self.running.store(false, Ordering::SeqCst);
        let handle = {
            let mut state = lock(&self.state);
            state.token = None;
            state.port = None;
            state.accept_thread.take()
        };
        if let Some(handle) = handle {
            let _ = handle.join();
        }
        let _ = fs::remove_file(self.session_path());
        Ok(())
    }

    fn configure(
        &self,
        client: &str,
        repo: Option<&str>,
        write: bool,
    ) -> AppResult<McpClientConfigDto> {
        let id = normalize_client(client)?;
        let (endpoint, token) = self.active_endpoint()?;
        let path = self.config_path(id)?;
        let existing = match fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io_error("mcp.config-read", &path, e)),
        };
        let content = render_config(id, existing.as_deref(), &endpoint, &token)?;
        let guidance = guidance_for(id);

        let backup = if write {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| io_error("mcp.config-dir", parent, e))?;
            }
            let backup = if path.exists() {
                let backup = backup_path(&path);
                fs::copy(&path, &backup).map_err(|e| io_error("mcp.config-backup", &backup, e))?;
                Some(backup.display().to_string())
            } else {
                None
            };
            write_private(&path, content.as_bytes())?;
            let mut state = lock(&self.state);
            let entry = state.clients.entry(id.to_string()).or_default();
            entry.authorized = true;
            entry.last_seen = Some(Utc::now().to_rfc3339());
            if let Some(repo) = repo.filter(|repo| !repo.is_empty()) {
                state.last_repo = Some(repo.to_string());
            }
            backup
        } else {
            if let Some(repo) = repo.filter(|repo| !repo.is_empty()) {
                lock(&self.state).last_repo = Some(repo.to_string());
            }
            None
        };

        Ok(McpClientConfigDto {
            client: id.to_string(),
            path: path.display().to_string(),
            content,
            backup,
            written: write,
            guidance,
        })
    }

    fn revoke(&self, client: &str) -> AppResult<()> {
        let id = normalize_client(client)?;
        let path = self.config_path(id)?;
        match fs::read_to_string(&path) {
            Ok(existing) => {
                let (content, changed) = match id {
                    "claude" => remove_json_entry(&existing, "mcpServers")?,
                    "opencode" => remove_json_entry(&existing, "mcp")?,
                    _ => remove_toml_block(&existing),
                };
                if changed {
                    let backup = backup_path(&path);
                    fs::copy(&path, &backup)
                        .map_err(|e| io_error("mcp.config-backup", &backup, e))?;
                    write_private(&path, content.as_bytes())?;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_error("mcp.config-read", &path, e)),
        }
        if let Some(entry) = lock(&self.state).clients.get_mut(id) {
            entry.authorized = false;
            entry.last_seen = None;
        }
        Ok(())
    }

    fn active_endpoint(&self) -> AppResult<(String, String)> {
        if !self.running.load(Ordering::SeqCst) {
            return Err(DomainError::new(
                "mcp.not-running",
                "El servidor MCP no está iniciado; inícialo antes de configurar clientes.",
            ));
        }
        let state = lock(&self.state);
        match (&state.token, state.port) {
            (Some(token), Some(port)) => Ok((endpoint_for(port), token.clone())),
            _ => Err(DomainError::new(
                "mcp.not-running",
                "El servidor MCP aún no tiene endpoint ni token activos.",
            )),
        }
    }

    fn config_path(&self, client: &str) -> AppResult<PathBuf> {
        let home = lock(&self.home).clone();
        Ok(match client {
            // Claude Code guarda el ámbito de usuario en `~/.claude.json`.
            "claude" => home.join(".claude.json"),
            "codex" => home.join(".codex").join("config.toml"),
            "opencode" => home.join(".config").join("opencode").join("opencode.json"),
            other => {
                return Err(DomainError::new(
                    "mcp.unknown-client",
                    format!("Cliente MCP desconocido: {other}"),
                ));
            }
        })
    }

    fn write_session(&self, token: &str, port: u16, endpoint: &str) -> AppResult<()> {
        let body = json!({
            "host": HOST,
            "port": port,
            "endpoint": endpoint,
            "token": token,
            "createdAt": Utc::now().to_rfc3339(),
            "pid": std::process::id(),
        });
        let bytes = serde_json::to_vec_pretty(&body)
            .map_err(|e| DomainError::new("mcp.serialize", e.to_string()))?;
        write_private(&self.session_path(), &bytes)
    }

    fn accept_loop(inner: Arc<Inner>, listener: TcpListener) {
        while inner.running.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    if !inner.running.load(Ordering::SeqCst) {
                        break;
                    }
                    // Sin plaza se cierra sin más: el cliente legítimo reintenta.
                    let Some(slot) = ConnectionSlot::take(&inner.connections) else {
                        continue;
                    };
                    let inner = Arc::clone(&inner);
                    let _ = thread::Builder::new()
                        .name("arka-mcp-conn".to_string())
                        .spawn(move || {
                            let _slot = slot;
                            inner.handle_connection(stream);
                        });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(15));
                }
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        }
        close_listener(listener);
    }

    fn handle_connection(&self, mut stream: TcpStream) {
        // En macOS/BSD el socket aceptado hereda el modo no bloqueante del listener; sin esto una
        // petición que aún no ha llegado se leía como WouldBlock y se respondía 400.
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let request = match read_request(&mut stream) {
            Ok(request) => request,
            Err((status, message)) => {
                write_response(
                    &mut stream,
                    json_response(status, json!({"error": "bad_request", "message": message})),
                );
                return;
            }
        };
        let response = self.route(&request);
        write_response(&mut stream, response);
    }

    fn route(&self, request: &HttpRequest) -> HttpResponse {
        let (path, _query) = split_target(&request.target);
        // `/health` es público y no revela datos; no exige token ni cabeceras de sesión.
        if request.method == "GET" && path == "/health" {
            return json_response(200, json!({"ok": true}));
        }
        if let Err(message) = self.validate_host_and_origin(request) {
            return json_response(403, json!({"error": "forbidden", "message": message}));
        }
        match (request.method.as_str(), path) {
            ("POST", "/mcp") => self.route_mcp(request),
            ("POST", _) => json_response(
                404,
                json!({"error": "not_found", "message": "Ruta no encontrada"}),
            ),
            (_, "/mcp") => json_response(
                405,
                json!({"error": "method_not_allowed", "message": "Usa POST /mcp"}),
            ),
            _ => json_response(
                404,
                json!({"error": "not_found", "message": "Ruta no encontrada"}),
            ),
        }
    }

    /// Auditoría #413: el token solo se acepta en `Authorization: Bearer` (nunca en la URL).
    fn route_mcp(&self, request: &HttpRequest) -> HttpResponse {
        let candidate = request
            .headers
            .get("authorization")
            .and_then(|value| bearer_token(value))
            .map(str::to_string);
        if !self.token_matches(candidate.as_deref()) {
            let mut response = json_response(
                401,
                json!({"error": "unauthorized", "message": "Token MCP ausente o inválido"}),
            );
            response
                .headers
                .push(("WWW-Authenticate".to_string(), "Bearer".to_string()));
            return response;
        }

        let value: Value = match serde_json::from_slice(&request.body) {
            Ok(value) => value,
            Err(e) => {
                return json_response(
                    400,
                    json!({
                        "jsonrpc": "2.0",
                        "id": null,
                        "error": {"code": -32700, "message": format!("JSON no válido: {e}")}
                    }),
                );
            }
        };
        match self.handle_jsonrpc(value) {
            Some(response) => json_response(200, response),
            None => empty_response(202),
        }
    }

    fn validate_host_and_origin(&self, request: &HttpRequest) -> Result<(), String> {
        let port = lock(&self.state).port;
        let host = request
            .headers
            .get("host")
            .ok_or_else(|| "Falta la cabecera Host".to_string())?;
        if !host_allowed(host, port) {
            return Err(format!("Host no permitido: {host}"));
        }
        if let Some(origin) = request.headers.get("origin")
            && !origin_allowed(origin, port)
        {
            return Err(format!("Origin no permitido: {origin}"));
        }
        Ok(())
    }

    fn token_matches(&self, candidate: Option<&str>) -> bool {
        if !self.running.load(Ordering::SeqCst) {
            return false;
        }
        let Some(candidate) = candidate else {
            return false;
        };
        let state = lock(&self.state);
        let Some(expected) = state.token.as_deref() else {
            return false;
        };
        constant_time_eq(expected.as_bytes(), candidate.as_bytes())
    }

    fn handle_jsonrpc(&self, value: Value) -> Option<Value> {
        let id = value.get("id").cloned().unwrap_or(Value::Null);
        let notification = value.get("id").is_none();
        if value.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return if notification {
                None
            } else {
                Some(rpc_error(
                    id,
                    RpcError::new(-32600, "jsonrpc debe ser \"2.0\""),
                ))
            };
        }
        let method = value
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let params = value.get("params").cloned().unwrap_or(Value::Null);

        let result = match method.as_str() {
            "initialize" => Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {"listChanged": false},
                    "resources": {"subscribe": false, "listChanged": false}
                },
                "serverInfo": {
                    "name": "arka-git",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "instructions": self.instructions()
            })),
            "notifications/initialized" | "notifications/cancelled" => return None,
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": self.tools()})),
            "tools/call" => self.call_tool(&params),
            "resources/list" => Ok(json!({
                "resources": [
                    {
                        "uri": "repo://map",
                        "name": "Mapa del repositorio",
                        "description": "Mapa del último repositorio configurado, con presupuesto en bytes.",
                        "mimeType": "application/json"
                    },
                    {
                        "uri": "repo://symbol/{id}",
                        "name": "Símbolo",
                        "description": "Bundle de contexto del símbolo indicado en el último repositorio configurado.",
                        "mimeType": "application/json"
                    }
                ],
                "resourceTemplates": [
                    {
                        "uriTemplate": "repo://symbol/{id}",
                        "name": "Símbolo",
                        "description": "Sustituye {id} por el identificador del símbolo.",
                        "mimeType": "application/json"
                    }
                ]
            })),
            "resources/read" => self.read_resource(&params),
            other => Err(RpcError::new(
                -32601,
                format!("Método no soportado: {other}"),
            )),
        };

        if notification {
            return None;
        }
        Some(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => rpc_error(id, error),
        })
    }

    fn call_tool(&self, params: &Value) -> Result<Value, RpcError> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new(-32602, "tools/call requiere «name»".to_string()))?;
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        if !args.is_object() {
            return Err(RpcError::new(
                -32602,
                "«arguments» debe ser un objeto JSON".to_string(),
            ));
        }
        if EngramMcpBridge::handles(name) {
            return Ok(self.call_engram(name, &args));
        }
        match self.run_tool(name, &args) {
            Ok(text) => Ok(json!({
                "content": [{"type": "text", "text": text}],
                "isError": false
            })),
            Err(error) => Ok(json!({
                "content": [{
                    "type": "text",
                    "text": format!("{}: {}", error.code, error.message)
                }],
                "isError": true
            })),
        }
    }

    fn engram(&self) -> Option<Arc<EngramMcpBridge>> {
        lock(&self.engram).clone()
    }

    /// Catálogo de Engram si hay puente, runtime y Engram instalado.
    fn engram_catalog(&self) -> Option<crate::engram_gateway::BridgeCatalog> {
        let bridge = self.engram()?;
        self.runtime.as_ref()?.block_on(bridge.catalog())
    }

    /// Herramientas de Arka más las `mem_*` de Engram cuando está disponible.
    fn tools(&self) -> Vec<Value> {
        let mut tools = tool_definitions();
        if let Some(catalog) = self.engram_catalog() {
            tools.extend(catalog.tools);
        }
        tools
    }

    fn instructions(&self) -> String {
        let mut text = String::from(
            "Servidor MCP local de Arka Git. Sus herramientas de contexto son de solo lectura y \
             reciben el repositorio en sus argumentos.",
        );
        if let Some(catalog) = self.engram_catalog() {
            text.push_str(ENGRAM_GUIDANCE);
            if let Some(engram) = catalog.instructions.filter(|i| !i.trim().is_empty()) {
                text.push_str("\n\n--- Instrucciones de Engram ---\n");
                text.push_str(&engram);
            }
        }
        text
    }

    /// F-44.2: reenvía una herramienta `mem_*` a Engram; los fallos vuelven como `isError`.
    fn call_engram(&self, name: &str, args: &Value) -> Value {
        let error = |message: String| json!({"content": [{"type": "text", "text": message}], "isError": true});
        let Some(bridge) = self.engram() else {
            return error(format!(
                "engram.disabled: la memoria de Engram no está activada en este servidor ({name})"
            ));
        };
        let Some(runtime) = self.runtime.as_ref() else {
            return error("mcp.runtime: el runtime del servidor MCP no está disponible".into());
        };
        let repo = self.last_repo().ok();
        match runtime.block_on(bridge.call(name, args, repo.as_deref())) {
            Ok(result) => result,
            Err(e) => error(format!("{}: {}", e.code, e.message)),
        }
    }

    fn run_tool(&self, name: &str, args: &Value) -> AppResult<String> {
        let runtime = self.runtime.as_ref().ok_or_else(|| {
            DomainError::new(
                "mcp.runtime",
                "El runtime del servidor MCP no está disponible",
            )
        })?;
        match name {
            "repo_map" => {
                let request = MemoryRepoMap {
                    repo: required_str(args, "repo")?,
                    budget_bytes: optional_u64(args, &["budget_bytes", "budgetBytes"])
                        .unwrap_or(DEFAULT_REPO_MAP_BUDGET),
                    cursor: optional_str(args, &["cursor"]),
                    client: optional_str(args, &["client"]),
                };
                let dto = runtime.block_on(self.ops.repo_map(&request))?;
                to_json(&dto)
            }
            "search" => {
                let repo = required_str(args, "repo")?;
                let query = required_str(args, "query")?;
                let limit = optional_u64(args, &["limit"]).unwrap_or(30).clamp(1, 200) as u32;
                let dto = runtime.block_on(self.ops.search(&repo, &query, limit))?;
                to_json(&dto)
            }
            "get_context" => {
                let request = ContextRequest {
                    repo: required_str(args, "repo")?,
                    task: optional_str(args, &["task"]).unwrap_or_default(),
                    intent: parse_intent(optional_str(args, &["intent"]).as_deref()),
                    scope: parse_scope(optional_str(args, &["scope"]).as_deref()),
                    budget_bytes: optional_u64(args, &["budget_bytes", "budgetBytes"]).unwrap_or(0),
                    client: optional_str(args, &["client"]),
                    symbol: optional_str(args, &["symbol"]),
                };
                let dto = runtime.block_on(self.ops.get_context(request))?;
                to_json(&dto)
            }
            "explain" => {
                let repo = required_str(args, "repo")?;
                let topic = required_str(args, "topic")?;
                let dto = runtime.block_on(self.ops.explain(&repo, &topic))?;
                to_json(&dto)
            }
            "symbol_evolution" => {
                let repo = required_str(args, "repo")?;
                let path = required_str(args, "path")?;
                let symbol = required_str(args, "symbol")?;
                let limit = optional_u64(args, &["limit"]).unwrap_or(20).clamp(1, 200) as u32;
                let dto =
                    runtime.block_on(self.ops.symbol_evolution(&repo, &path, &symbol, limit))?;
                to_json(&dto)
            }
            "neighbors" => {
                let repo = required_str(args, "repo")?;
                let id = required_str(args, "id")?;
                let direction =
                    optional_str(args, &["direction"]).unwrap_or_else(|| "both".to_string());
                let dto = runtime.block_on(self.ops.neighbors(&repo, &id, &direction))?;
                to_json(&dto)
            }
            "shortest_path" => {
                let repo = required_str(args, "repo")?;
                let from = required_str(args, "from")?;
                let to = required_str(args, "to")?;
                let path = runtime.block_on(self.ops.shortest_path(&repo, &from, &to))?;
                to_json(&path)
            }
            "god_nodes" => {
                let repo = required_str(args, "repo")?;
                let limit = optional_u64(args, &["limit"]).unwrap_or(20).clamp(1, 200) as u32;
                let dto = runtime.block_on(self.ops.god_nodes(&repo, limit))?;
                to_json(&dto)
            }
            "graph_stats" => {
                let repo = required_str(args, "repo")?;
                let dto = runtime.block_on(self.ops.graph_stats(&repo))?;
                to_json(&dto)
            }
            other => Err(DomainError::new(
                "mcp.unknown-tool",
                format!("Herramienta MCP desconocida: {other}"),
            )),
        }
    }

    fn read_resource(&self, params: &Value) -> Result<Value, RpcError> {
        let uri = params
            .get("uri")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new(-32602, "resources/read requiere «uri»".to_string()))?;
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| RpcError::new(-32603, "Runtime MCP no disponible".to_string()))?;
        let repo = self
            .last_repo()
            .map_err(|message| RpcError::new(-32002, message))?;

        if uri == "repo://map" {
            let request = MemoryRepoMap {
                repo,
                budget_bytes: DEFAULT_REPO_MAP_BUDGET,
                cursor: None,
                client: None,
            };
            let dto = runtime
                .block_on(self.ops.repo_map(&request))
                .map_err(rpc_from_domain)?;
            return resource_contents(uri, &dto);
        }
        if let Some(id) = uri.strip_prefix("repo://symbol/") {
            let request = ContextRequest {
                repo,
                task: String::new(),
                intent: ContextIntentDto::Explain,
                scope: ContextScopeDto::Symbol,
                budget_bytes: 12_000,
                client: None,
                symbol: Some(percent_decode(id)),
            };
            let dto = runtime
                .block_on(self.ops.get_context(request))
                .map_err(rpc_from_domain)?;
            return resource_contents(uri, &dto);
        }
        Err(RpcError::new(
            -32002,
            format!("Recurso no encontrado: {uri}"),
        ))
    }

    fn last_repo(&self) -> Result<String, String> {
        lock(&self.state)
            .last_repo
            .clone()
            .filter(|repo| !repo.is_empty())
            .ok_or_else(|| {
                "No hay repositorio configurado. Llama antes a mcp.configureClient con «repo»."
                    .to_string()
            })
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

// ───────────────────────── HTTP mínimo ─────────────────────────

struct HttpRequest {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

struct HttpResponse {
    status: u16,
    body: Vec<u8>,
    headers: Vec<(String, String)>,
}

fn json_response(status: u16, value: Value) -> HttpResponse {
    HttpResponse {
        status,
        body: serde_json::to_vec(&value).unwrap_or_default(),
        headers: Vec::new(),
    }
}

fn empty_response(status: u16) -> HttpResponse {
    HttpResponse {
        status,
        body: Vec::new(),
        headers: Vec::new(),
    }
}

/// `read` que reintenta si una señal lo interrumpe. Con `SO_RCVTIMEO` activo, Linux nunca
/// reinicia la llamada (ni con `SA_RESTART`), y el SIGCHLD de cualquier proceso hijo lanzado por
/// otro hilo (git, gh, PTY…) la cortaba con EINTR: la petición acababa en 400.
fn read_retrying<R: Read>(stream: &mut R, buf: &mut [u8]) -> std::io::Result<usize> {
    loop {
        match stream.read(buf) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

fn read_request<R: Read>(stream: &mut R) -> Result<HttpRequest, (u16, String)> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let read = read_retrying(stream, &mut chunk)
            .map_err(|e| (400, format!("No se pudo leer la petición: {e}")))?;
        if read == 0 {
            return Err((400, "Petición HTTP vacía".to_string()));
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find_header_end(&buffer) {
            break position;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err((400, "Cabeceras HTTP demasiado grandes".to_string()));
        }
    };

    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| (400, "Línea de petición no válida".to_string()))?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| (400, "Falta la ruta de la petición".to_string()))?
        .to_string();
    let version = parts.next().unwrap_or("HTTP/1.1");
    if !version.starts_with("HTTP/1.") {
        return Err((400, format!("Versión HTTP no soportada: {version}")));
    }

    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return Err((413, "Cuerpo HTTP demasiado grande".to_string()));
    }

    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let read = read_retrying(stream, &mut chunk)
            .map_err(|e| (400, format!("No se pudo leer el cuerpo: {e}")))?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);

    Ok(HttpRequest {
        method,
        target,
        headers,
        body,
    })
}

/// Deja de escuchar aunque existan copias del descriptor. Un hijo creado con `fork` por otro hilo
/// (git, gh, PTY…) conserva una copia del listener hasta su `exec`, y cerrar solo nuestro
/// descriptor lo dejaría aceptando conexiones durante ese intervalo. En Linux, `shutdown` sobre un
/// socket en escucha lo pasa a CLOSE para todas las copias. En macOS falla (ENOTCONN) y se ignora:
/// allí `std::process` suele usar `posix_spawn`, sin esa ventana; con `fork` (PTY) la conexión que
/// entre en ese intervalo se resetea sin respuesta cuando el hijo hace `exec`.
fn close_listener(listener: TcpListener) {
    let _ = socket2::SockRef::from(&listener).shutdown(std::net::Shutdown::Both);
    drop(listener);
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|position| position + 4)
}

fn write_response(stream: &mut TcpStream, response: HttpResponse) {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
        response.status,
        reason_phrase(response.status),
        response.body.len()
    );
    for (key, value) in &response.headers {
        head.push_str(&format!("{key}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&response.body);
    let _ = stream.flush();
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Internal Server Error",
    }
}

fn split_target(target: &str) -> (&str, &str) {
    match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    }
}

fn split_host(host: &str) -> (&str, Option<&str>) {
    match host.rsplit_once(':') {
        Some((name, value)) if value.chars().all(|c| c.is_ascii_digit()) => (name, Some(value)),
        _ => (host, None),
    }
}

fn is_loopback(name: &str) -> bool {
    let name = name.trim_end_matches('.');
    name.eq_ignore_ascii_case("127.0.0.1") || name.eq_ignore_ascii_case("localhost")
}

fn host_allowed(host: &str, port: Option<u16>) -> bool {
    let (name, host_port) = split_host(host.trim());
    if !is_loopback(name) {
        return false;
    }
    match host_port {
        Some(value) => value
            .parse::<u16>()
            .ok()
            .is_some_and(|value| port == Some(value)),
        None => true,
    }
}

/// El `Origin` de un cliente local puede usar cualquier puerto de loopback; lo importante
/// es que el host sea `127.0.0.1` o `localhost` (protección contra DNS rebinding).
fn origin_allowed(origin: &str, _port: Option<u16>) -> bool {
    let origin = origin.trim().to_ascii_lowercase();
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or(rest);
    let (name, host_port) = split_host(authority);
    if !is_loopback(name) {
        return false;
    }
    host_port.is_none_or(|value| value.parse::<u16>().is_ok())
}

fn bearer_token(value: &str) -> Option<&str> {
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                if let (Some(high), Some(low)) =
                    (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
                {
                    out.push(high * 16 + low);
                    index += 3;
                    continue;
                }
                out.push(bytes[index]);
                index += 1;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right) {
        difference |= a ^ b;
    }
    difference == 0
}

fn endpoint_for(port: u16) -> String {
    format!("http://{HOST}:{port}/mcp")
}

// ───────────────────────── JSON-RPC / MCP ─────────────────────────

struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

fn rpc_error(id: Value, error: RpcError) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": error.code, "message": error.message}
    })
}

fn rpc_from_domain(error: DomainError) -> RpcError {
    RpcError::new(-32000, format!("{}: {}", error.code, error.message))
}

fn resource_contents(uri: &str, value: &impl Serialize) -> Result<Value, RpcError> {
    let text = serde_json::to_string(value)
        .map_err(|e| RpcError::new(-32603, format!("No se pudo serializar: {e}")))?;
    Ok(json!({
        "contents": [{
            "uri": uri,
            "mimeType": "application/json",
            "text": text
        }]
    }))
}

fn to_json(value: &impl Serialize) -> AppResult<String> {
    serde_json::to_string(value).map_err(|e| DomainError::new("mcp.serialize", e.to_string()))
}

fn required_str(args: &Value, name: &str) -> AppResult<String> {
    args.get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            DomainError::new("mcp.invalid-params", format!("Falta el argumento «{name}»"))
        })
}

fn optional_str(args: &Value, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| args.get(*name).and_then(Value::as_str))
        .map(str::to_string)
}

fn optional_u64(args: &Value, names: &[&str]) -> Option<u64> {
    names.iter().find_map(|name| {
        let value = args.get(*name)?;
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    })
}

fn parse_intent(value: Option<&str>) -> ContextIntentDto {
    match value.unwrap_or("implement").to_ascii_lowercase().as_str() {
        "review" => ContextIntentDto::Review,
        "diagnose" => ContextIntentDto::Diagnose,
        "explain" => ContextIntentDto::Explain,
        _ => ContextIntentDto::Implement,
    }
}

fn parse_scope(value: Option<&str>) -> ContextScopeDto {
    let normalized = value
        .unwrap_or("repo")
        .to_ascii_lowercase()
        .replace('-', "_");
    match normalized.as_str() {
        "branch" => ContextScopeDto::Branch,
        "worktree" => ContextScopeDto::Worktree,
        "staged_diff" | "stageddiff" => ContextScopeDto::StagedDiff,
        "diff" => ContextScopeDto::Diff,
        "issue" => ContextScopeDto::Issue,
        "pr" => ContextScopeDto::Pr,
        "symbol" => ContextScopeDto::Symbol,
        _ => ContextScopeDto::Repo,
    }
}

fn tool_definitions() -> Vec<Value> {
    let repo = json!({
        "type": "string",
        "description": "Ruta o identificador del repositorio sobre el que consultar."
    });
    let budget = json!({
        "type": "integer",
        "minimum": 512,
        "description": "Presupuesto en bytes. 0 usa el perfil del cliente."
    });
    vec![
        json!({
            "name": "repo_map",
            "description": "Mapa del repositorio con módulos, símbolos centrales, puntos de entrada y tests, respetando el presupuesto y con paginación por cursor.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "budget_bytes": budget
                },
                "required": ["repo"]
            }
        }),
        json!({
            "name": "search",
            "description": "Busca símbolos del índice con consumidores y tests; devuelve total, truncated y next_cursor.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "query": {"type": "string", "description": "Texto a buscar."},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200}
                },
                "required": ["repo", "query"]
            }
        }),
        json!({
            "name": "get_context",
            "description": "Compila un bundle de contexto único, deduplicado, citado y con presupuesto para una tarea.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "task": {"type": "string", "description": "Tarea o pregunta del asistente."},
                    "intent": {
                        "type": "string",
                        "enum": ["implement", "review", "diagnose", "explain"]
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["repo", "branch", "worktree", "staged_diff", "diff", "issue", "pr", "symbol"]
                    },
                    "budget_bytes": budget,
                    "symbol": {"type": "string", "description": "Símbolo concreto cuando scope = symbol."}
                },
                "required": ["repo"]
            }
        }),
        json!({
            "name": "explain",
            "description": "Explica una decisión citando ADR, issues, PR, commits o código, o reconoce el límite.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "topic": {"type": "string", "description": "Tema o decisión a explicar."}
                },
                "required": ["repo", "topic"]
            }
        }),
        json!({
            "name": "symbol_evolution",
            "description": "Historia de un símbolo desde Git, con incertidumbre explícita.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "path": {"type": "string", "description": "Ruta del archivo del símbolo."},
                    "symbol": {"type": "string", "description": "Nombre o id del símbolo."},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200}
                },
                "required": ["repo", "path", "symbol"]
            }
        }),
        json!({
            "name": "neighbors",
            "description": "Vecinos de un nodo del grafo: consumidores y/o dependencias.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "id": {"type": "string", "description": "Id del símbolo."},
                    "direction": {
                        "type": "string",
                        "enum": ["in", "out", "both"]
                    }
                },
                "required": ["repo", "id"]
            }
        }),
        json!({
            "name": "shortest_path",
            "description": "Camino más corto entre dos símbolos del grafo, como lista de ids.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "from": {"type": "string", "description": "Id del símbolo origen."},
                    "to": {"type": "string", "description": "Id del símbolo destino."}
                },
                "required": ["repo", "from", "to"]
            }
        }),
        json!({
            "name": "god_nodes",
            "description": "Símbolos más centrales del repositorio, ordenados por centralidad.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo,
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200}
                },
                "required": ["repo"]
            }
        }),
        json!({
            "name": "graph_stats",
            "description": "Estadísticas del grafo: nodos, aristas, aristas ambiguas, módulos, tests y huecos.",
            "inputSchema": {
                "type": "object",
                "properties": {"repo": repo},
                "required": ["repo"]
            }
        }),
    ]
}

// ───────────────────────── Configuración de clientes ─────────────────────────

fn normalize_client(client: &str) -> AppResult<&'static str> {
    match client.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude-code" | "claude_code" | "claudecode" => Ok("claude"),
        "codex" => Ok("codex"),
        "opencode" => Ok("opencode"),
        other => Err(DomainError::new(
            "mcp.unknown-client",
            format!("Cliente MCP desconocido: {other}"),
        )),
    }
}

fn guidance_for(client: &str) -> String {
    let (path, program) = match client {
        "claude" => ("~/.claude.json", "Claude Code"),
        "codex" => ("~/.codex/config.toml", "Codex"),
        _ => ("~/.config/opencode/opencode.json", "OpenCode"),
    };
    format!(
        "Reinicia {program}. Arka queda registrado como servidor MCP «arka» en {path}. \
         El token es efímero: si reinicias el servidor MCP de Arka, vuelve a generar la \
         configuración para el nuevo endpoint."
    )
}

fn render_config(
    client: &str,
    existing: Option<&str>,
    endpoint: &str,
    token: &str,
) -> AppResult<String> {
    match client {
        "claude" => merge_json(
            existing,
            "mcpServers",
            json!({
                "type": "http",
                "url": endpoint,
                "headers": {"Authorization": format!("Bearer {token}")}
            }),
            false,
        ),
        "opencode" => merge_json(
            existing,
            "mcp",
            json!({
                "type": "remote",
                "url": endpoint,
                "enabled": true,
                "headers": {"Authorization": format!("Bearer {token}")}
            }),
            true,
        ),
        "codex" => Ok(merge_toml(existing, endpoint, token)),
        other => Err(DomainError::new(
            "mcp.unknown-client",
            format!("Cliente MCP desconocido: {other}"),
        )),
    }
}

fn merge_json(
    existing: Option<&str>,
    section: &str,
    entry: Value,
    opencode_schema: bool,
) -> AppResult<String> {
    let mut root = match existing {
        Some(text) if !text.trim().is_empty() => {
            serde_json::from_str::<Value>(text).map_err(|e| {
                DomainError::new(
                    "mcp.config-invalid",
                    format!("La configuración existente no es JSON válido: {e}"),
                )
            })?
        }
        _ => Value::Object(serde_json::Map::new()),
    };
    let object = root.as_object_mut().ok_or_else(|| {
        DomainError::new(
            "mcp.config-invalid",
            "La configuración existente no es un objeto JSON",
        )
    })?;
    if opencode_schema && !object.contains_key("$schema") {
        object.insert(
            "$schema".to_string(),
            json!("https://opencode.ai/config.json"),
        );
    }
    let section_value = object
        .entry(section.to_string())
        .or_insert_with(|| json!({}));
    let section_object = section_value.as_object_mut().ok_or_else(|| {
        DomainError::new(
            "mcp.config-invalid",
            format!("La sección «{section}» no es un objeto JSON"),
        )
    })?;
    section_object.insert("arka".to_string(), entry);
    serde_json::to_string_pretty(&root)
        .map(|text| format!("{text}\n"))
        .map_err(|e| DomainError::new("mcp.serialize", e.to_string()))
}

fn remove_json_entry(existing: &str, section: &str) -> AppResult<(String, bool)> {
    let mut root = serde_json::from_str::<Value>(existing).map_err(|e| {
        DomainError::new(
            "mcp.config-invalid",
            format!("La configuración existente no es JSON válido: {e}"),
        )
    })?;
    let mut changed = false;
    if let Some(section_object) = root.get_mut(section).and_then(Value::as_object_mut) {
        changed = section_object.remove("arka").is_some();
        if section_object.is_empty()
            && let Some(object) = root.as_object_mut()
        {
            object.remove(section);
        }
    }
    let content = serde_json::to_string_pretty(&root)
        .map(|text| format!("{text}\n"))
        .map_err(|e| DomainError::new("mcp.serialize", e.to_string()))?;
    Ok((content, changed))
}

fn merge_toml(existing: Option<&str>, endpoint: &str, token: &str) -> String {
    let block = format!(
        "{TOML_START}\n[mcp_servers.arka]\nurl = {}\nhttp_headers = {{ Authorization = {} }}\n{TOML_END}\n",
        toml_string(endpoint),
        toml_string(&format!("Bearer {token}"))
    );
    let Some(text) = existing.filter(|text| !text.trim().is_empty()) else {
        return block;
    };
    if let Some(start) = text.find(TOML_START)
        && let Some(relative_end) = text[start..].find(TOML_END)
    {
        let end = start + relative_end + TOML_END.len();
        let head = text[..start].trim_end();
        let tail = text[end..].trim_start_matches(['\r', '\n']);
        let mut out = String::new();
        if !head.is_empty() {
            out.push_str(head);
            out.push_str("\n\n");
        }
        out.push_str(&block);
        out.push_str(tail);
        return out;
    }
    format!("{}\n\n{}", text.trim_end(), block)
}

fn remove_toml_block(existing: &str) -> (String, bool) {
    let Some(start) = existing.find(TOML_START) else {
        return (existing.to_string(), false);
    };
    let Some(relative_end) = existing[start..].find(TOML_END) else {
        return (existing.to_string(), false);
    };
    let end = start + relative_end + TOML_END.len();
    let head = existing[..start].trim_end();
    let tail = existing[end..].trim_start_matches(['\r', '\n']);
    let mut out = String::new();
    if !head.is_empty() {
        out.push_str(head);
    }
    if !tail.is_empty() {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(tail);
    }
    if !out.is_empty() {
        out.push('\n');
    }
    (out, true)
}

fn toml_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak-arka");
    PathBuf::from(name)
}

/// Escribe un archivo privado (0600 en Unix) de forma atómica: temporal nuevo en la misma carpeta,
/// `sync_all` y `rename`, así un fallo a mitad nunca deja `~/.claude.json` truncado. Si el
/// destino es un enlace simbólico se escribe en el archivo real y el enlace se conserva.
fn write_private(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| io_error("mcp.write-dir", parent, e))?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = parent.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options
        .open(&tmp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, &target));
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(io_error("mcp.write", &target, e));
    }
    Ok(())
}

fn io_error(code: &str, path: &Path, error: std::io::Error) -> DomainError {
    DomainError::new(code, format!("{}: {error}", path.display()))
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn last_four(token: &str) -> String {
    token
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ───────────────────────── Pruebas ─────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use arka_core::memory::application::McpControl;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    use tempfile::TempDir;

    #[derive(Default)]
    struct FakeOps {
        map: RepoMapDto,
        bundle: ContextBundleDto,
    }

    #[async_trait]
    impl ContextOps for FakeOps {
        async fn repo_map(&self, _request: &MemoryRepoMap) -> AppResult<RepoMapDto> {
            Ok(self.map.clone())
        }

        async fn search(
            &self,
            _repo: &str,
            _query: &str,
            _limit: u32,
        ) -> AppResult<MemorySearchDto> {
            Ok(MemorySearchDto::default())
        }

        async fn get_context(&self, _request: ContextRequest) -> AppResult<ContextBundleDto> {
            Ok(self.bundle.clone())
        }

        async fn explain(&self, _repo: &str, _topic: &str) -> AppResult<DecisionExplanationDto> {
            Ok(DecisionExplanationDto::default())
        }

        async fn symbol_evolution(
            &self,
            _repo: &str,
            _path: &str,
            _symbol: &str,
            _limit: u32,
        ) -> AppResult<SymbolEvolutionDto> {
            Ok(SymbolEvolutionDto::default())
        }

        async fn neighbors(
            &self,
            _repo: &str,
            _id: &str,
            _direction: &str,
        ) -> AppResult<Vec<MemoryConsumerDto>> {
            Ok(Vec::new())
        }

        async fn shortest_path(
            &self,
            _repo: &str,
            _from: &str,
            _to: &str,
        ) -> AppResult<Vec<String>> {
            Ok(vec!["a".into(), "b".into()])
        }

        async fn god_nodes(&self, _repo: &str, _limit: u32) -> AppResult<Vec<RepoMapSymbolDto>> {
            Ok(Vec::new())
        }

        async fn graph_stats(&self, _repo: &str) -> AppResult<MemoryGraphStatsDto> {
            Ok(MemoryGraphStatsDto::default())
        }
    }

    struct Fixture {
        server: McpServer,
        _dir: TempDir,
        map: RepoMapDto,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().expect("tempdir");
        let map = RepoMapDto {
            repo: "demo".to_string(),
            indexed_rev: Some("abc123".to_string()),
            head_rev: Some("abc123".to_string()),
            stale: false,
            dirty: true,
            budget_bytes: 1_024,
            used_bytes: 640,
            truncated: true,
            next_cursor: Some("7".to_string()),
            negative_facts: vec!["sin tests en el módulo ui".to_string()],
            ..Default::default()
        };
        let ops = FakeOps {
            map: map.clone(),
            bundle: ContextBundleDto {
                repo: "demo".to_string(),
                ..Default::default()
            },
        };
        let home = dir.path().join("home");
        let server =
            McpServer::new_with_ops(Arc::new(ops), dir.path().join("data")).with_home(home);
        Fixture {
            server,
            _dir: dir,
            map,
        }
    }

    fn start(fixture: &Fixture) -> u16 {
        fixture.server.start().expect("start");
        fixture.server.status().port.expect("puerto")
    }

    fn session_token(fixture: &Fixture) -> String {
        let path = fixture._dir.path().join("data").join(SESSION_FILE);
        let value: Value =
            serde_json::from_str(&fs::read_to_string(path).expect("sesión")).expect("json");
        value["token"].as_str().expect("token").to_string()
    }

    fn post(
        port: u16,
        host: &str,
        origin: Option<&str>,
        token: Option<&str>,
        body: &str,
    ) -> (u16, String) {
        let mut request = format!(
            "POST /mcp HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        if let Some(origin) = origin {
            request.push_str(&format!("Origin: {origin}\r\n"));
        }
        if let Some(token) = token {
            request.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        request.push_str("\r\n");
        request.push_str(body);
        raw(port, &request)
    }

    fn raw(port: u16, request: &str) -> (u16, String) {
        let mut stream = TcpStream::connect((HOST, port)).expect("conectar");
        exchange(&mut stream, request)
    }

    fn exchange(stream: &mut TcpStream, request: &str) -> (u16, String) {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        stream.write_all(request.as_bytes()).expect("escribir");
        let mut response = Vec::new();
        // macOS puede entregar el cierre del servidor como RST tras la respuesta completa.
        if let Err(e) = stream.read_to_end(&mut response) {
            assert!(
                e.kind() == std::io::ErrorKind::ConnectionReset && !response.is_empty(),
                "leer: {e:?}"
            );
        }
        let text = String::from_utf8_lossy(&response).to_string();
        let (head, body) = text.split_once("\r\n\r\n").expect("respuesta HTTP");
        let status = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse().ok())
            .expect("estado HTTP");
        (status, body.to_string())
    }

    fn rpc(port: u16, token: Option<&str>, method: &str, params: Value) -> (u16, String) {
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        })
        .to_string();
        post(port, &format!("127.0.0.1:{port}"), None, token, &body)
    }

    #[test]
    fn f_21_5_acepta_arc_dyn_context_facade() {
        use arka_core::memory::application::fakes::FakeFacade;

        let dir = tempfile::tempdir().expect("tempdir");
        let server = McpServer::new(Arc::new(FakeFacade::default()), dir.path().join("data"));
        server.start().expect("start");
        let port = server.status().port.expect("puerto");
        let token: Value = serde_json::from_str(
            &fs::read_to_string(dir.path().join("data").join(SESSION_FILE)).expect("sesión"),
        )
        .expect("json");
        let token = token["token"].as_str().expect("token");

        let (status, body) = rpc(
            port,
            Some(token),
            "tools/call",
            json!({"name": "repo_map", "arguments": {"repo": "demo"}}),
        );
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(value["result"]["isError"], false);
        let text = value["result"]["content"][0]["text"]
            .as_str()
            .expect("texto");
        let map: Value = serde_json::from_str(text).expect("dto");
        assert_eq!(map["repo"], "demo");
        server.stop().expect("stop");
    }

    #[test]
    fn f_21_5_health_es_publico_y_no_revela_datos() {
        let fixture = fixture();
        let port = start(&fixture);
        let (status, body) = raw(port, "GET /health HTTP/1.1\r\nConnection: close\r\n\r\n");
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(value, json!({"ok": true}));
    }

    /// Auditoría #413: el token solo vale en `Authorization: Bearer`; en la URL acabaría en logs
    /// e historiales.
    #[test]
    fn audit_413_el_token_en_la_query_string_no_autoriza() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();
        let request = format!(
            "POST /mcp?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let (status, _) = raw(port, &request);
        assert_eq!(status, 401);
    }

    /// Auditoría #413: `write_private` sustituye el archivo de forma atómica (temporal 0600 en la
    /// misma carpeta + rename) y no deja temporales. Si el destino es un enlace simbólico (dotfiles
    /// gestionados con stow, p. ej.), se escribe en el archivo real y el enlace se conserva.
    #[test]
    fn audit_413_write_private_es_atomico_y_privado() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sub").join("config.json");
        write_private(&path, b"uno").expect("primera");
        write_private(&path, b"dos").expect("segunda");
        assert_eq!(fs::read(&path).expect("leer"), b"dos");
        let entries: Vec<_> = fs::read_dir(path.parent().expect("padre"))
            .expect("dir")
            .map(|e| e.expect("entrada").file_name())
            .collect();
        assert_eq!(entries, [std::ffi::OsString::from("config.json")]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("meta").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{mode:o}");
            let real = dir.path().join("dotfiles").join("claude.json");
            fs::create_dir_all(real.parent().expect("padre")).expect("dotfiles");
            fs::write(&real, b"{}").expect("real");
            let link = dir.path().join("enlace.json");
            std::os::unix::fs::symlink(&real, &link).expect("symlink");
            write_private(&link, b"nuevo").expect("sobre enlace");
            assert_eq!(fs::read(&real).expect("leer"), b"nuevo");
            assert!(
                fs::symlink_metadata(&link)
                    .expect("meta")
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(
                fs::read_dir(real.parent().expect("padre"))
                    .expect("dir")
                    .count(),
                1
            );
        }
    }

    #[test]
    fn f_21_5_token_invalido_devuelve_401() {
        let fixture = fixture();
        let port = start(&fixture);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();

        let (status, _) = post(
            port,
            &format!("127.0.0.1:{port}"),
            None,
            Some("token-invalido"),
            &body,
        );
        assert_eq!(status, 401);

        let (status, _) = post(port, &format!("127.0.0.1:{port}"), None, None, &body);
        assert_eq!(status, 401);
    }

    #[test]
    fn f_21_5_host_y_origin_no_permitidos_devuelven_403() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();

        let (status, _) = post(port, "evil.example:1234", None, Some(&token), &body);
        assert_eq!(status, 403);

        let (status, _) = post(
            port,
            &format!("127.0.0.1:{port}"),
            Some("http://evil.example"),
            Some(&token),
            &body,
        );
        assert_eq!(status, 403);

        let (status, _) = post(
            port,
            &format!("localhost:{port}"),
            Some(&format!("http://localhost:{port}")),
            Some(&token),
            &body,
        );
        assert_eq!(status, 200);

        let (status, _) = post(
            port,
            &format!("127.0.0.1:{port}"),
            Some("http://localhost:3000"),
            Some(&token),
            &body,
        );
        assert_eq!(status, 200);
    }

    #[test]
    fn f_21_5_initialize_y_tools_list_respunden() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);

        let (status, body) = rpc(port, Some(&token), "initialize", json!({}));
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(value["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(value["result"]["serverInfo"]["name"], "arka-git");

        let (status, body) = rpc(port, Some(&token), "tools/list", json!({}));
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        let names: Vec<&str> = value["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        for expected in [
            "repo_map",
            "search",
            "get_context",
            "explain",
            "symbol_evolution",
            "neighbors",
            "shortest_path",
            "god_nodes",
            "graph_stats",
        ] {
            assert!(names.contains(&expected), "falta {expected}");
        }
    }

    fn tool_names(port: u16, token: &str) -> Vec<String> {
        let (_, body) = rpc(port, Some(token), "tools/list", json!({}));
        let value: Value = serde_json::from_str(&body).expect("json");
        value["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect()
    }

    #[test]
    fn f_44_2_sin_engram_tools_list_no_cambia_y_mem_da_error_claro() {
        let fixture = fixture();
        let fixture = Fixture {
            server: fixture.server.with_engram(Arc::new(EngramMcpBridge::new(
                "arka-engram-inexistente-123",
                Vec::new(),
            ))),
            ..fixture
        };
        let port = start(&fixture);
        let token = session_token(&fixture);

        let names = tool_names(port, &token);
        assert_eq!(names.len(), tool_definitions().len());
        assert!(names.iter().all(|n| !n.starts_with("mem_")));

        let (_, body) = rpc(port, Some(&token), "initialize", json!({}));
        let value: Value = serde_json::from_str(&body).expect("json");
        let instructions = value["result"]["instructions"].as_str().unwrap();
        assert!(!instructions.contains("Engram"));

        let (status, body) = rpc(
            port,
            Some(&token),
            "tools/call",
            json!({"name": "mem_save", "arguments": {"title": "x", "content": "y"}}),
        );
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(value["result"]["isError"], true);
        let text = value["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("engram.not-installed"), "{text}");
    }

    #[test]
    fn f_44_2_sin_puente_mem_tambien_es_error_de_herramienta() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);
        let (_, body) = rpc(
            port,
            Some(&token),
            "tools/call",
            json!({"name": "mem_search", "arguments": {"query": "x"}}),
        );
        let value: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(value["result"]["isError"], true);
    }

    #[test]
    fn f_44_2_con_engram_real_expone_mem_save_e_instrucciones() {
        let Some(binary) = crate::binary::locate_program("engram") else {
            return;
        };
        let data = tempfile::tempdir().unwrap();
        let env = vec![(
            "ENGRAM_DATA_DIR".to_string(),
            data.path().to_string_lossy().into_owned(),
        )];
        let fixture = fixture();
        let fixture = Fixture {
            server: fixture
                .server
                .with_engram(Arc::new(EngramMcpBridge::new(binary, env))),
            ..fixture
        };
        let port = start(&fixture);
        let token = session_token(&fixture);
        let names = tool_names(port, &token);
        assert!(names.iter().any(|n| n == "repo_map"));
        assert!(names.iter().any(|n| n == "mem_save"));
        assert!(names.iter().any(|n| n == "mem_search"));
        let (_, body) = rpc(port, Some(&token), "initialize", json!({}));
        let value: Value = serde_json::from_str(&body).expect("json");
        let instructions = value["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains("mem_save"));
    }

    #[test]
    fn f_21_5_repo_map_devuelve_el_json_del_dto() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);
        let (status, body) = rpc(
            port,
            Some(&token),
            "tools/call",
            json!({
                "name": "repo_map",
                "arguments": {"repo": "demo", "budget_bytes": 1024}
            }),
        );
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(value["result"]["isError"], false);
        let text = value["result"]["content"][0]["text"]
            .as_str()
            .expect("texto");
        let map: Value = serde_json::from_str(text).expect("dto");
        assert_eq!(map, serde_json::to_value(&fixture.map).expect("json dto"));
        assert_eq!(map["nextCursor"], "7");
        assert_eq!(map["truncated"], true);
    }

    #[test]
    fn f_21_6_preview_no_escribe_y_usa_endpoint_y_token() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);

        let preview = fixture
            .server
            .configure("claude", Some("demo"), false)
            .expect("preview");
        assert!(!preview.written);
        assert!(preview.backup.is_none());
        assert!(
            preview
                .content
                .contains(&format!("http://127.0.0.1:{port}/mcp"))
        );
        assert!(preview.content.contains(&format!("Bearer {token}")));
        let path = PathBuf::from(&preview.path);
        assert!(!path.exists(), "la vista previa no debe escribir {path:?}");

        let status = fixture.server.status();
        assert_eq!(
            status.endpoint.as_deref(),
            Some(endpoint_for(port).as_str())
        );
        assert_eq!(status.token_hint.as_deref().map(str::len), Some(4));
        assert_ne!(status.token_hint.as_deref(), Some(token.as_str()));
    }

    #[test]
    fn f_21_6_write_crea_backup_y_revoke_limpia_solo_arka() {
        let fixture = fixture();
        start(&fixture);

        let first = fixture
            .server
            .configure("codex", Some("demo"), true)
            .expect("write");
        assert!(first.written);
        assert!(first.backup.is_none());
        let path = PathBuf::from(&first.path);
        assert!(path.exists());

        let second = fixture
            .server
            .configure("codex", Some("demo"), true)
            .expect("write 2");
        assert!(second.backup.is_some());
        assert!(backup_path(&path).exists());

        let status = fixture.server.status();
        let codex = status
            .clients
            .iter()
            .find(|client| client.id == "codex")
            .expect("codex");
        assert!(codex.authorized);

        fixture.server.revoke("codex").expect("revoke");
        let content = fs::read_to_string(&path).expect("config");
        assert!(!content.contains(TOML_START));
        let codex = fixture
            .server
            .status()
            .clients
            .into_iter()
            .find(|client| client.id == "codex")
            .expect("codex");
        assert!(!codex.authorized);
    }

    #[test]
    fn f_21_6_las_conexiones_simultaneas_tienen_tope_y_se_liberan() {
        let fixture = fixture();
        let port = start(&fixture);
        let mut idle: Vec<TcpStream> = (0..MAX_CONNECTIONS + 5)
            .map(|_| TcpStream::connect((HOST, port)).expect("conectar"))
            .collect();
        // Las que sobran se cierran enseguida; las demás siguen esperando su petición.
        let mut last = idle.pop().unwrap();
        last.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        assert!(
            matches!(last.read(&mut [0; 1]), Ok(0)),
            "la conexión de más se cierra"
        );
        drop(idle);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while fixture.server.inner.connections.load(Ordering::SeqCst) > 0 {
            assert!(std::time::Instant::now() < deadline, "no se liberan");
            thread::sleep(Duration::from_millis(20));
        }
        let health = format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
        assert_eq!(raw(port, &health).0, 200);
    }

    #[test]
    fn f_21_6_stop_deja_de_aceptar_conexiones() {
        let fixture = fixture();
        let port = start(&fixture);
        fixture.server.stop().expect("stop");
        assert!(!fixture.server.status().running);

        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let result = TcpStream::connect_timeout(&address, Duration::from_millis(300));
        #[cfg(target_os = "linux")]
        assert!(result.is_err(), "el listener debe estar cerrado");
        // Fuera de Linux `shutdown` no cierra las copias heredadas por un hijo en pleno fork/exec:
        // el núcleo puede completar el handshake, pero nadie llega a responder.
        #[cfg(not(target_os = "linux"))]
        if let Ok(mut stream) = result {
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            let _ = stream.write_all(b"GET /health HTTP/1.1\r\nConnection: close\r\n\r\n");
            let mut response = Vec::new();
            let _ = stream.read_to_end(&mut response);
            assert!(response.is_empty(), "el servidor parado no debe responder");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn f_21_6_cerrar_el_listener_rechaza_conexiones_aunque_haya_copias_del_descriptor() {
        // Un proceso hijo creado con fork por otro hilo (git, gh, PTY…) hereda una copia del
        // descriptor hasta su exec; la copia de `try_clone` reproduce esa situación sin carreras.
        let listener = TcpListener::bind((HOST, 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let inherited = listener.try_clone().expect("dup");

        close_listener(listener);

        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let result = TcpStream::connect_timeout(&address, Duration::from_millis(300));
        assert!(result.is_err(), "el socket debe dejar de escuchar");
        drop(inherited);
    }

    /// Lector que falla con `Interrupted` antes de cada trozo, como un `read` bloqueante con
    /// `SO_RCVTIMEO` cuando llega una señal (SIGCHLD de otro hilo): Linux nunca lo reinicia.
    struct Interrumpido {
        datos: std::io::Cursor<Vec<u8>>,
        interrumpir: bool,
    }

    impl Read for Interrumpido {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.interrumpir = !self.interrumpir;
            if self.interrumpir {
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
            }
            let n = buf.len().min(8);
            self.datos.read(&mut buf[..n])
        }
    }

    #[test]
    fn f_21_5_una_senal_durante_la_lectura_no_convierte_la_peticion_en_400() {
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let raw = format!(
            "POST /mcp HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut reader = Interrumpido {
            datos: std::io::Cursor::new(raw.into_bytes()),
            interrumpir: false,
        };
        let request = read_request(&mut reader).expect("la petición debe leerse entera");
        assert_eq!(request.method, "POST");
        assert_eq!(request.body, body.as_bytes());
    }

    #[test]
    fn f_21_5_peticion_que_llega_tarde_no_devuelve_400() {
        // En macOS el socket aceptado hereda el modo no bloqueante del listener: si la petición
        // aún no ha llegado, la lectura falla con WouldBlock y el servidor respondía 400.
        let fixture = fixture();
        let port = start(&fixture);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();
        let request = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );

        let mut stream = TcpStream::connect((HOST, port)).expect("conectar");
        thread::sleep(Duration::from_millis(200));
        let (status, _) = exchange(&mut stream, &request);
        assert_eq!(status, 401);
    }

    #[cfg(unix)]
    #[test]
    fn f_21_5_session_file_tiene_permisos_0600() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = fixture();
        start(&fixture);
        let path = fixture._dir.path().join("data").join(SESSION_FILE);
        let mode = fs::metadata(path).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn f_21_5_recursos_usan_el_ultimo_repo_configurado() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);
        fixture
            .server
            .configure("claude", Some("demo"), false)
            .expect("preview");

        let (status, body) = rpc(
            port,
            Some(&token),
            "resources/read",
            json!({"uri": "repo://map"}),
        );
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        let text = value["result"]["contents"][0]["text"]
            .as_str()
            .expect("texto");
        let map: Value = serde_json::from_str(text).expect("dto");
        assert_eq!(map["repo"], "demo");

        let (status, body) = rpc(
            port,
            Some(&token),
            "resources/read",
            json!({"uri": "repo://symbol/foo"}),
        );
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(value["result"]["contents"][0]["uri"], "repo://symbol/foo");
    }

    #[test]
    fn f_21_5_recursos_sin_repo_devuelven_error_legible() {
        let fixture = fixture();
        let port = start(&fixture);
        let token = session_token(&fixture);
        let (status, body) = rpc(
            port,
            Some(&token),
            "resources/read",
            json!({"uri": "repo://map"}),
        );
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).expect("json");
        let message = value["error"]["message"].as_str().expect("mensaje");
        assert!(message.contains("repositorio"));
    }
}
