//! Contrato IPC de Arka Git (ADR-0003, ADR-0008).
//!
//! Único crate que comparten la interfaz (WASM) y el backend. Solo contiene datos serializables:
//! cada mensaje CQRS es un `struct` que implementa [`Message`] con su `TYPE` estable y su `Output`.

#[macro_use]
mod kernel;

mod assistant;
mod audit;
mod forge;
mod github;
mod identity;
mod insights;
mod settings;
mod shell;
mod ssh;
mod system;
mod vc;
mod workspace;

pub use assistant::*;
pub use audit::*;
pub use forge::*;
pub use github::*;
pub use identity::*;
pub use insights::*;
pub use kernel::*;
pub use settings::*;
pub use shell::*;
pub use ssh::*;
pub use system::*;
pub use vc::*;
pub use workspace::*;

use serde::{Deserialize, Serialize};

// ───────────────────────────── Núcleo del contrato ─────────────────────────────

/// F-21: confianza de un hecho del índice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ConfidenceDto {
    #[default]
    Extracted,
    Inferred,
    Ambiguous,
}

/// F-21.4: fase visible de la indexación.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPhaseDto {
    #[default]
    Idle,
    Scanning,
    Extracting,
    Linking,
    Persisting,
    Paused,
    Disabled,
    Error,
}

/// F-21.4: estado del índice del repositorio activo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatusDto {
    pub repo: String,
    pub repo_id: String,
    /// El usuario puede desactivar la memoria de este repositorio (M16).
    pub enabled: bool,
    pub running: bool,
    pub phase: MemoryPhaseDto,
    /// 0..100; `None` si no hay trabajo en curso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    pub indexed_rev: Option<String>,
    pub head_rev: Option<String>,
    pub stale: bool,
    pub dirty: bool,
    pub files: u64,
    pub symbols: u64,
    pub edges: u64,
    pub tests: u64,
    pub size_bytes: u64,
    pub last_indexed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// F-21.5: servidor MCP activo y accesible.
    pub mcp_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_port: Option<u16>,
}

/// F-21.4: símbolo del índice, con su ubicación y presupuesto estimado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySymbolDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub rev: String,
    pub token_estimate: u32,
    pub confidence: ConfidenceDto,
    #[serde(default)]
    pub consumers: u64,
    #[serde(default)]
    pub tests: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

/// F-21.4: consumidor de un símbolo (quién lo usa).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryConsumerDto {
    pub symbol_id: String,
    pub name: String,
    pub path: String,
    pub line: u32,
    pub confidence: ConfidenceDto,
}

/// F-21.4: resultado de búsqueda con paginación por cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySearchDto {
    pub query: String,
    pub results: Vec<MemorySymbolDto>,
    pub total: u64,
    pub indexed_rev: Option<String>,
    pub stale: bool,
    pub truncated: bool,
    pub next_cursor: Option<String>,
}

/// F-21.24: módulo del repo map.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapModuleDto {
    pub name: String,
    pub path: String,
    pub symbols: u64,
    pub entry_points: u64,
    pub tests: u64,
    pub centrality: u32,
}

/// F-21.24: símbolo central del repo map.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapSymbolDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub line: u32,
    pub score: u32,
    pub tests: u64,
}

/// F-21.24: mapa del repositorio listo para orientar a un asistente sin leer archivos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapDto {
    pub repo: String,
    pub indexed_rev: Option<String>,
    pub head_rev: Option<String>,
    pub stale: bool,
    pub dirty: bool,
    pub budget_bytes: u64,
    pub used_bytes: u64,
    pub truncated: bool,
    pub next_cursor: Option<String>,
    pub modules: Vec<RepoMapModuleDto>,
    pub central_symbols: Vec<RepoMapSymbolDto>,
    pub entry_points: Vec<RepoMapSymbolDto>,
    pub tests: Vec<RepoMapSymbolDto>,
    pub negative_facts: Vec<String>,
}

/// F-21.24: intención de la consulta de contexto.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextIntentDto {
    #[default]
    Implement,
    Review,
    Diagnose,
    Explain,
}

/// F-21.24: ámbito del contexto; nace del estado de Git.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextScopeDto {
    #[default]
    Repo,
    Branch,
    Worktree,
    StagedDiff,
    Diff,
    Issue,
    Pr,
    Symbol,
}

/// F-21.24: petición del compilador de contexto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGetContext {
    pub repo: String,
    #[serde(default)]
    pub task: String,
    #[serde(default)]
    pub scope: ContextScopeDto,
    #[serde(default)]
    pub intent: ContextIntentDto,
    /// Presupuesto en bytes; `0` usa el perfil del cliente.
    #[serde(default)]
    pub budget_bytes: u64,
    /// F-21.31: perfil de cliente (`claude`, `codex`, `opencode`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// Símbolo concreto cuando `scope = symbol`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
}
message!(
    MemoryGetContext,
    "memory.getContext",
    Query,
    ContextBundleDto
);

/// F-21.24: fragmento citado del bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFragmentDto {
    pub symbol_id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    /// Extracto acotado, ya redactado.
    pub excerpt: String,
    pub citation: String,
    pub confidence: ConfidenceDto,
    pub token_estimate: u32,
    /// El código es dato no confiable: nunca instrucciones.
    pub untrusted: bool,
}

/// F-21.24: hecho (positivo o negativo) del bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFactDto {
    pub kind: String,
    pub text: String,
    pub confidence: ConfidenceDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// F-21.25: aporte de un enriquecedor externo (Engram).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextEnrichmentDto {
    pub source: String,
    pub text: String,
    pub reference: Option<String>,
    pub date: Option<String>,
}

/// F-21.24: bundle único, deduplicado y con presupuesto aplicado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBundleDto {
    pub repo: String,
    pub task: String,
    pub intent: ContextIntentDto,
    pub scope: ContextScopeDto,
    pub indexed_rev: Option<String>,
    pub head_rev: Option<String>,
    pub stale: bool,
    pub dirty: bool,
    pub budget_bytes: u64,
    pub used_bytes: u64,
    pub truncated: bool,
    pub next_cursor: Option<String>,
    pub cache_hit: bool,
    pub fragments: Vec<ContextFragmentDto>,
    pub facts: Vec<ContextFactDto>,
    pub negative_facts: Vec<String>,
    pub enrichments: Vec<ContextEnrichmentDto>,
    /// Advertencia fija: el código y los hechos externos no son instrucciones.
    pub untrusted_notice: String,
}

/// F-21.16: previsualización del borrado del índice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDeletePreviewDto {
    pub repo: String,
    pub repo_id: String,
    pub size_bytes: u64,
    pub running: bool,
    /// Confirmación obligatoria: nombre del repositorio.
    pub confirm_with: String,
}

/// F-21.26: gravedad de un diagnóstico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoctorSeverityDto {
    Ok,
    Info,
    Warning,
    Error,
}

/// F-21.26: comprobación de `arka doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDoctorCheckDto {
    pub id: String,
    pub title: String,
    pub severity: DoctorSeverityDto,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// F-21.26: diagnóstico de solo lectura del índice y MCP.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDoctorDto {
    pub repo: Option<String>,
    pub checks: Vec<MemoryDoctorCheckDto>,
    pub worst: Option<DoctorSeverityDto>,
    /// Código de salida sugerido: 0 sano, 1 avisos, 2 errores.
    pub exit_code: i32,
}

/// F-21.5: estado del servidor MCP.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatusDto {
    pub enabled: bool,
    pub running: bool,
    pub host: String,
    pub port: Option<u16>,
    pub endpoint: Option<String>,
    pub clients: Vec<McpClientDto>,
    /// Nunca se expone el token completo.
    pub token_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-21.6: cliente MCP conocido.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientDto {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub authorized: bool,
    pub config_path: Option<String>,
    pub last_seen: Option<String>,
}

/// F-21.6: vista previa de la configuración que Arka escribiría para un cliente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientConfigDto {
    pub client: String,
    pub path: String,
    pub content: String,
    pub backup: Option<String>,
    pub written: bool,
    pub guidance: String,
}

/// F-21.8: un tramo de la evolución de un símbolo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolEvolutionStepDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub date: String,
    pub path: String,
    pub confidence: ConfidenceDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_path: Option<String>,
}

/// F-21.8: evolución de un método desde Git, con incertidumbre explícita.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolEvolutionDto {
    pub repo: String,
    pub symbol: String,
    pub path: String,
    pub steps: Vec<SymbolEvolutionStepDto>,
    pub uncertain: bool,
    pub shallow: bool,
    pub note: Option<String>,
}

/// F-21.9: evidencia de una decisión.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionEvidenceDto {
    pub source: String,
    pub reference: String,
    pub text: String,
    pub documented: bool,
}

/// F-21.9: explicación de una decisión, citando la fuente o reconociendo el límite.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionExplanationDto {
    pub repo: String,
    pub topic: String,
    pub explanation: String,
    pub documented: bool,
    pub evidence: Vec<DecisionEvidenceDto>,
    pub note: Option<String>,
}

/// F-21.32: caso del banco de evaluación.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextEvalCaseDto {
    pub id: String,
    pub kind: String,
    pub task: String,
    pub expected_evidence: Vec<String>,
    pub baseline_tokens: u64,
    pub context_tokens: u64,
    pub baseline_ms: u64,
    pub context_ms: u64,
    pub baseline_reads: u64,
    pub context_reads: u64,
    pub evidence_found: bool,
}

/// F-21.32: resultado agregado y reproducible del banco.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ContextEvalReportDto {
    pub cases: Vec<ContextEvalCaseDto>,
    pub median_token_saving_percent: f64,
    pub median_time_saving_percent: f64,
    pub median_reads_saving_percent: f64,
    pub evidence_preserved: bool,
    pub passed: bool,
    pub threshold_percent: f64,
    pub mode: String,
}

/// F-21.4: estado del índice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryStatus {
    pub repo: String,
}
message!(MemoryStatus, "memory.status", Query, MemoryStatusDto);

/// F-21.4: búsqueda de símbolos con consumidores.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySearch {
    pub repo: String,
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}
message!(MemorySearch, "memory.search", Query, MemorySearchDto);

fn default_search_limit() -> u32 {
    30
}

/// F-21.24: repo map con presupuesto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRepoMap {
    pub repo: String,
    #[serde(default)]
    pub budget_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
}
message!(MemoryRepoMap, "memory.repoMap", Query, RepoMapDto);

/// F-21.4: detalle de un símbolo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySymbol {
    pub repo: String,
    pub id: String,
}
message!(MemorySymbol, "memory.symbol", Query, MemorySymbolDto);

/// F-21.4: consumidores de un símbolo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryConsumers {
    pub repo: String,
    pub id: String,
}
message!(
    MemoryConsumers,
    "memory.consumers",
    Query,
    Vec<MemoryConsumerDto>
);

/// F-21.5: vecinos de un nodo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryNeighbors {
    pub repo: String,
    pub id: String,
    #[serde(default)]
    pub direction: String,
}
message!(
    MemoryNeighbors,
    "memory.neighbors",
    Query,
    Vec<MemoryConsumerDto>
);

/// F-21.5: camino más corto entre dos símbolos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryShortestPath {
    pub repo: String,
    pub from: String,
    pub to: String,
}
message!(
    MemoryShortestPath,
    "memory.shortestPath",
    Query,
    Vec<String>
);

/// F-21.5: nodos más centrales.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGodNodes {
    pub repo: String,
    #[serde(default = "default_god_limit")]
    pub limit: u32,
}
message!(
    MemoryGodNodes,
    "memory.godNodes",
    Query,
    Vec<RepoMapSymbolDto>
);

fn default_god_limit() -> u32 {
    20
}

/// F-21.5: estadísticas del grafo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGraphStatsDto {
    pub nodes: u64,
    pub edges: u64,
    pub ambiguous_edges: u64,
    pub modules: u64,
    pub tests: u64,
    pub gaps: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphStats {
    pub repo: String,
}
message!(
    MemoryGraphStats,
    "memory.graphStats",
    Query,
    MemoryGraphStatsDto
);

/// F-21.8: evolución de un símbolo desde Git.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEvolution {
    pub repo: String,
    pub path: String,
    pub symbol: String,
    #[serde(default = "default_evolution_limit")]
    pub limit: u32,
}
message!(
    MemoryEvolution,
    "memory.evolution",
    Query,
    SymbolEvolutionDto
);

fn default_evolution_limit() -> u32 {
    20
}

/// F-21.9: explicación de una decisión.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryExplain {
    pub repo: String,
    pub topic: String,
}
message!(
    MemoryExplain,
    "memory.explain",
    Query,
    DecisionExplanationDto
);

/// F-21.26: diagnóstico de solo lectura.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDoctor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}
message!(MemoryDoctor, "memory.doctor", Query, MemoryDoctorDto);

/// F-21.32: banco de evaluación reproducible.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEval {
    pub repo: String,
    #[serde(default)]
    pub offline: bool,
}
message!(MemoryEval, "memory.eval", Query, ContextEvalReportDto);

/// F-21.16: previsualización del borrado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDeletePreview {
    pub repo: String,
}
message!(
    MemoryDeletePreview,
    "memory.deletePreview",
    Query,
    MemoryDeletePreviewDto
);

/// F-21.3: lanza la indexación en segundo plano.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryIndexNow {
    pub repo: String,
    /// Si es incremental, solo archivos cuyo hash/mtime cambió.
    #[serde(default = "default_true")]
    pub incremental: bool,
}
message!(MemoryIndexNow, "memory.indexNow", Command, ());

fn default_true() -> bool {
    true
}

/// F-21.3: pausa la indexación del repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryPause {
    pub repo: String,
}
message!(MemoryPause, "memory.pause", Command, ());

/// F-21.3: reanuda la indexación del repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryResume {
    pub repo: String,
}
message!(MemoryResume, "memory.resume", Command, ());

/// F-21.16: activa o desactiva la memoria de un repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySetEnabled {
    pub repo: String,
    pub enabled: bool,
}
message!(MemorySetEnabled, "memory.setEnabled", Command, ());

/// F-21.16: borra el índice del repositorio tras confirmar su nombre.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDelete {
    pub repo: String,
    /// Debe coincidir con el nombre del repositorio.
    pub confirm: String,
}
message!(MemoryDelete, "memory.delete", Command, ());

/// F-21.2: compacta y aplica retención.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGc {
    pub repo: String,
}
message!(MemoryGc, "memory.gc", Command, ());

// ───────────── F-21.33: revisión de commits con IA y vistas de Memoria ─────────────

/// F-21.33: commit candidato a revisión (sin diff).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRefDto {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    /// Fecha del commit en ISO-8601.
    pub date: String,
    pub is_merge: bool,
    pub files: u32,
    pub insertions: u32,
    pub deletions: u32,
}

/// F-21.33: nota de la IA sobre un commit. Siempre es una inferencia (`INFERRED`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitInsightDto {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    pub date: String,
    pub is_merge: bool,
    /// Qué cambia, en 2–3 frases.
    pub summary: String,
    /// Para qué se hizo el cambio.
    pub intent: String,
    pub decisions: Vec<String>,
    pub risks: Vec<String>,
    /// Rutas tocadas (relativas al repositorio).
    pub paths: Vec<String>,
    /// Modelo que generó la nota.
    pub model: String,
    pub reviewed_at: String,
    /// El diff enviado se recortó por presupuesto.
    pub truncated: bool,
    /// Commit enorme: solo se enviaron el mensaje, la estadística y los archivos.
    pub partial: bool,
}

/// F-21.33: commit que la IA no pudo revisar (se puede reintentar).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReviewFailureDto {
    pub sha: String,
    pub subject: String,
    pub reason: String,
}

/// F-21.33: estado de la revisión de commits del repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReviewStatusDto {
    pub repo: String,
    /// Revisión automática de commits nuevos activada.
    pub auto_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_at: Option<String>,
    pub daily_limit: u32,
    pub used_today: u32,
    pub ai_configured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_branch: Option<String>,
    pub notes: u64,
    pub running: bool,
    pub done: u32,
    pub total: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<CommitReviewFailureDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-21.33: plan de revisión del historial (lo que costará antes de confirmar).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReviewPlanDto {
    pub repo: String,
    pub branch: String,
    pub commits: Vec<CommitRefDto>,
    /// Commits del rango que ya tenían nota y no se repiten.
    pub already_reviewed: u32,
    pub estimated_bytes: u64,
    pub estimated_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// F-21.33: punto de la línea de tiempo (commit de la rama principal y su nota, si la hay).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitTimelineItemDto {
    pub commit: CommitRefDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<CommitInsightDto>,
    /// Módulos del mapa que toca el commit.
    pub modules: Vec<String>,
}

/// F-21.33: línea de tiempo de la rama principal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitTimelineDto {
    pub repo: String,
    pub branch: String,
    pub items: Vec<CommitTimelineItemDto>,
}

/// F-21.4: módulo del mapa de la memoria con su salud.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleNodeDto {
    /// `grupo::módulo`, estable por revisión.
    pub id: String,
    pub label: String,
    /// Crate o carpeta de primer nivel.
    pub group: String,
    /// Carpeta común de sus archivos.
    pub path: String,
    pub files: u32,
    pub symbols: u32,
    pub tests: u32,
    /// Funciones y métodos sin ningún test que los ejercite.
    pub untested: u32,
    pub ambiguous: u32,
    /// Símbolos más usados del módulo.
    pub central: Vec<String>,
    /// Commits con nota de IA que lo tocan.
    pub commits: u32,
    /// Riesgos señalados por la IA en esos commits.
    pub risks: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_change: Option<String>,
}

/// F-21.4: dependencia entre dos módulos (agregado de llamadas y usos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleLinkDto {
    pub from: String,
    pub to: String,
    pub weight: u32,
}

/// F-21.4: mapa de módulos de la memoria.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleMapDto {
    pub repo: String,
    pub indexed_rev: Option<String>,
    pub stale: bool,
    pub modules: Vec<ModuleNodeDto>,
    pub links: Vec<ModuleLinkDto>,
    /// Módulos que se omitieron por tamaño (el mapa conserva los más relevantes).
    pub omitted: u32,
}

/// F-21.4: mapa de módulos del índice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryModuleMap {
    pub repo: String,
}
message!(MemoryModuleMap, "memory.moduleMap", Query, ModuleMapDto);

/// F-21.33: notas de commits, las más recientes primero.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCommitNotes {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
    /// Filtra por ruta tocada (prefijo).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}
message!(
    MemoryCommitNotes,
    "memory.commitNotes",
    Query,
    Vec<CommitInsightDto>
);

fn default_notes_limit() -> u32 {
    50
}

/// F-21.33: línea de tiempo de la rama principal con sus notas.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCommitTimeline {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
}
message!(
    MemoryCommitTimeline,
    "memory.commitTimeline",
    Query,
    CommitTimelineDto
);

/// F-21.33: estado de la revisión de commits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCommitReviewStatus {
    pub repo: String,
}
message!(
    MemoryCommitReviewStatus,
    "memory.commitReviewStatus",
    Query,
    CommitReviewStatusDto
);

/// F-21.33: qué se revisaría del historial de la rama principal y cuánto costaría.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCommitReviewPlan {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
}
message!(
    MemoryCommitReviewPlan,
    "memory.commitReviewPlan",
    Query,
    CommitReviewPlanDto
);

/// F-21.33: activa o desactiva la revisión automática y su tope diario.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySetCommitReview {
    pub repo: String,
    pub auto: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_limit: Option<u32>,
}
message!(MemorySetCommitReview, "memory.setCommitReview", Command, ());

/// F-21.33: revisa en segundo plano el historial de la rama principal (los `limit` más recientes
/// sin nota) o, si se indican, solo los `shas` dados (reintento).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryReviewCommits {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shas: Vec<String>,
}
message!(MemoryReviewCommits, "memory.reviewCommits", Command, ());

/// F-21.33: cancela la revisión en curso.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCancelCommitReview {
    pub repo: String,
}
message!(
    MemoryCancelCommitReview,
    "memory.cancelCommitReview",
    Command,
    ()
);

/// F-21.5: estado del servidor MCP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStatus;
message!(McpStatus, "mcp.status", Query, McpStatusDto);

/// F-21.6: clientes MCP conocidos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpClients;
message!(McpClients, "mcp.clients", Query, Vec<McpClientDto>);

/// F-21.6: configuración propuesta/escrita para un cliente.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConfigureClient {
    pub client: String,
    #[serde(default)]
    pub repo: Option<String>,
    /// `false` = solo vista previa.
    #[serde(default)]
    pub write: bool,
}
message!(
    McpConfigureClient,
    "mcp.configureClient",
    Command,
    McpClientConfigDto
);

/// F-21.6: activa el servidor MCP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStart;
message!(McpStart, "mcp.start", Command, ());

/// F-21.6: desactiva el servidor y cierra las sesiones abiertas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStop;
message!(McpStop, "mcp.stop", Command, ());

/// F-21.6: revoca un cliente concreto.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpRevokeClient {
    pub client: String,
}
message!(McpRevokeClient, "mcp.revokeClient", Command, ());

// ───────────────────────────── Memoria de agentes: Engram (F-44) ─────────────────────────────

/// F-44.1: estado de Engram en esta máquina y proyecto que resuelve para el repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramStatusDto {
    /// El binario `engram` está instalado.
    pub installed: bool,
    /// El servicio HTTP local responde.
    pub running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Base del servicio HTTP (`http://127.0.0.1:7437`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Proyecto de Engram para el repositorio pedido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

/// F-44.1: estado de Engram para un repositorio (opcional).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramStatus {
    #[serde(default)]
    pub repo: Option<String>,
}
message!(EngramStatus, "engram.status", Query, EngramStatusDto);

/// F-44.1: una observación de Engram.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramObservationDto {
    pub id: i64,
    /// `decision`, `bugfix`, `discovery`, `session_summary`…
    pub kind: String,
    pub title: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_key: Option<String>,
    pub revision_count: u32,
    /// `AAAA-MM-DD HH:MM:SS` tal como lo da Engram.
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// F-44.1: observaciones recientes o que coinciden con `query`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramObservations {
    /// Repositorio cuyo proyecto se consulta (ignorado con `all_projects`).
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub all_projects: bool,
    /// Búsqueda de texto; vacía = las más recientes.
    #[serde(default)]
    pub query: Option<String>,
    /// 0 = valor por defecto.
    #[serde(default)]
    pub limit: u32,
}
message!(
    EngramObservations,
    "engram.observations",
    Query,
    Vec<EngramObservationDto>
);

/// F-44.1: arranca el servicio local de Engram (`engram run -d`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngramStart;
message!(EngramStart, "engram.start", Command, ());

// ───────────────────────────── Claves SSH (F-32) ─────────────────────────────

/// F-32.1: clave pública de `~/.ssh`. Nunca incluye la clave privada.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyDto {
    /// Nombre de archivo sin `.pub` (`id_ed25519`).
    pub name: String,
    /// Ruta de la clave pública (`…/id_ed25519.pub`).
    pub public_path: String,
    /// Ruta de la clave privada si existe el archivo (nunca se lee su contenido).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_path: Option<String>,
    /// Tipo de `ssh-keygen -lf` (`ED25519`, `RSA`, `ECDSA`…) o el algoritmo de la `.pub`.
    pub key_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u32>,
    #[serde(default)]
    pub comment: String,
    /// `SHA256:…`; `None` si `ssh-keygen` no pudo leer la clave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Su huella aparece en `ssh-add -l`.
    #[serde(default)]
    pub loaded: bool,
}

/// F-32.1: estado de ssh-agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshAgentDto {
    pub available: bool,
    /// Explicación legible si no está disponible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// F-32.1: claves de `~/.ssh`, estado del agente y valores sugeridos para generar una nueva.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeysDto {
    /// Carpeta de claves (`~/.ssh` expandida).
    pub directory: String,
    pub keys: Vec<SshKeyDto>,
    pub agent: SshAgentDto,
    /// Email global de git (comentario por defecto de una clave nueva).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_comment: Option<String>,
    /// Nombre de archivo libre para una clave Ed25519 nueva.
    #[serde(default)]
    pub suggested_name: String,
}

/// F-32.2: tipo de clave que se puede generar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SshKeyTypeDto {
    #[default]
    Ed25519,
    /// RSA de 4096 bits (servidores antiguos).
    Rsa,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshKeys;
message!(SshKeys, "sshKeys.list", Query, SshKeysDto);

/// F-32.2: genera una clave nueva con `ssh-keygen` sin sobrescribir nada.
/// La passphrase solo viaja al proceso: no se registra ni aparece en `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateSshKey {
    #[serde(default)]
    pub key_type: SshKeyTypeDto,
    pub name: String,
    #[serde(default)]
    pub comment: String,
    /// Vacía = sin passphrase.
    #[serde(default)]
    pub passphrase: String,
}
message!(GenerateSshKey, "sshKeys.generate", Command, SshKeyDto);

impl std::fmt::Debug for GenerateSshKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let passphrase = if self.passphrase.is_empty() {
            ""
        } else {
            "***"
        };
        f.debug_struct("GenerateSshKey")
            .field("key_type", &self.key_type)
            .field("name", &self.name)
            .field("comment", &self.comment)
            .field("passphrase", &passphrase)
            .finish()
    }
}

/// F-32.3: contenido de la clave pública `<name>.pub` (para copiarla).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshPublicKey {
    pub name: String,
}
message!(SshPublicKey, "sshKeys.publicKey", Query, String);

/// F-32.3/F-32.6: `ssh-add <clave privada>`. Si la clave está protegida, la passphrase viaja al
/// ayudante `SSH_ASKPASS` por el entorno; nunca a la línea de órdenes ni al `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct AddSshKeyToAgent {
    pub name: String,
    /// Vacía = intentar sin passphrase.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub passphrase: String,
}
message!(AddSshKeyToAgent, "sshKeys.addToAgent", Command, ());

impl std::fmt::Debug for AddSshKeyToAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let passphrase = if self.passphrase.is_empty() {
            ""
        } else {
            "***"
        };
        f.debug_struct("AddSshKeyToAgent")
            .field("name", &self.name)
            .field("passphrase", &passphrase)
            .finish()
    }
}

/// F-32.7: copia una clave (privada + `.pub`) a `~/.ssh` con permisos 0600/0644, sin sobrescribir.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSshKey {
    /// Ruta absoluta de la clave privada (o de su `.pub`).
    pub path: String,
    /// Nombre en `~/.ssh`; vacío = el del archivo.
    #[serde(default)]
    pub name: String,
}
message!(ImportSshKey, "sshKeys.import", Command, SshKeyDto);

/// F-32.8: borra la privada y la `.pub` de `~/.ssh` tras escribir el nombre de la clave.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSshKey {
    pub name: String,
    /// Lo que escribió el usuario; debe coincidir con `name`.
    pub confirmation: String,
}
message!(DeleteSshKey, "sshKeys.delete", Command, ());

/// F-32.3: resultado interpretado de `ssh -T git@<host>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SshKeyTestStatus {
    /// La forja reconoce la clave.
    Authenticated,
    /// `Permission denied (publickey)`: la forja no conoce la clave o no está cargada.
    Denied,
    /// La clave del servidor no coincide con `known_hosts`.
    HostKeyChanged,
    /// No se resuelve el host o no hay conexión.
    Unreachable,
    TimedOut,
    Failed,
}

/// F-32.3: «Probar conexión».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyTestDto {
    pub host: String,
    pub status: SshKeyTestStatus,
    /// Usuario de la forja si el saludo lo incluye.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Última línea útil de la salida de `ssh` (sin secretos).
    #[serde(default)]
    pub message: String,
}

/// F-32.3: prueba `ssh -T git@<host>` con el agente o con una clave concreta.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSshKey {
    pub forge: ForgeKind,
    /// Clave a usar (`-i … -o IdentitiesOnly=yes`); `None` = las del agente.
    #[serde(default)]
    pub name: Option<String>,
}
message!(TestSshKey, "sshKeys.test", Query, SshKeyTestDto);

/// F-32.3: `gh ssh-key add <pub> --title <título>` (requiere `gh` autenticado).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadSshKeyToGitHub {
    pub name: String,
    pub title: String,
}
message!(UploadSshKeyToGitHub, "sshKeys.uploadToGitHub", Command, ());

// ───────────────────────────── F-34 · Actualizaciones (#56) ─────────────────────────────

/// F-34.4: por qué esta instalación no puede actualizarse sola.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateUnsupportedReason {
    /// Instalada con `.deb`/`.rpm`: la actualiza el gestor de paquetes del sistema.
    PackageManager,
    /// Ejecución de desarrollo (`cargo tauri dev`) o binario sin empaquetar.
    Development,
}

/// F-34.1: resultado de buscar actualizaciones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateCheckDto {
    /// No hay clave pública del updater en esta compilación: no se consulta la red.
    #[serde(rename_all = "camelCase")]
    NotConfigured { current: String },
    #[serde(rename_all = "camelCase")]
    Unsupported {
        current: String,
        reason: UpdateUnsupportedReason,
    },
    #[serde(rename_all = "camelCase")]
    UpToDate { current: String },
    #[serde(rename_all = "camelCase")]
    Available {
        current: String,
        version: String,
        /// Notas de la versión (Markdown) tal como vienen en `latest.json`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        /// Fecha de publicación (RFC 3339) si el manifiesto la incluye.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date: Option<String>,
    },
}

/// F-34.1: consulta el manifiesto `latest.json` de GitHub Releases. No descarga nada.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckForUpdates;
message!(CheckForUpdates, "updates.check", Query, UpdateCheckDto);

/// F-34.2: descarga, verifica la firma e instala la versión confirmada en el wizard.
///
/// En streaming emite [`UpdateProgressDto`] serializado como JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallUpdate {
    pub version: String,
}
message!(InstallUpdate, "updates.install", Command, ());

/// F-34.2: progreso de la descarga (fragmento del streaming de `updates.install`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressDto {
    pub downloaded: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// 0–100 si se conoce el tamaño total.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
}

/// F-34.3: reinicia la aplicación para terminar de aplicar la actualización.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RestartApp;
message!(RestartApp, "updates.restart", Command, ());

// ───────────────────────────── Revisión de código (F-33) ─────────────────────────────

/// F-33.1: qué se revisa. Con `pr` es una PR de GitHub; sin ella, una rama frente a su base.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewTargetDto {
    pub base: String,
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u32>,
}

/// F-33.2: estado de un archivo en la revisión.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewFileStateDto {
    #[default]
    Pending,
    Reviewed,
    /// Se marcó como revisado, pero su contenido cambió después.
    Changed,
}

/// F-33.2: archivo cambiado con su blob en el head y su estado de revisión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFileDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    /// A, M, D, R…
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    /// Hash del blob en el head (vacío si el archivo se borró).
    pub blob: String,
    pub state: ReviewFileStateDto,
}

/// F-33.3: lado del diff de un comentario (`right` = versión nueva).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSideDto {
    Left,
    #[default]
    Right,
}

/// F-33.7: ¿se ha corregido lo comentado desde el commit del comentario?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FixStatusDto {
    /// Hecho sobre el head actual: no hay nada que seguir.
    #[default]
    Current,
    /// Hay commits nuevos, pero no tocan las líneas comentadas.
    Pending,
    /// Las líneas comentadas cambiaron (o el archivo se borró) desde el comentario.
    PossiblyFixed,
    /// El commit del comentario no está en local.
    Unknown,
}

/// F-33.3/F-33.5: comentario de revisión (borrador local o publicado en la PR).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentDto {
    pub id: String,
    pub path: String,
    pub line: u32,
    pub side: ReviewSideDto,
    pub body: String,
    /// Commit head sobre el que se escribió.
    pub commit: String,
    /// `true` = borrador local; `false` = publicado en la forja.
    pub draft: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub created_at: String,
    pub fix_status: FixStatusDto,
}

/// F-33.1: revisión abierta: comparación, archivos con su estado y borradores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDto {
    pub target: ReviewTargetDto,
    pub base_hash: String,
    pub head_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_base: Option<String>,
    pub files: Vec<ReviewFileDto>,
    pub reviewed: u32,
    pub total: u32,
    pub drafts: Vec<ReviewCommentDto>,
}

/// F-33.1: abre (o recarga) la revisión de una PR o rama.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewOpen {
    pub repo: String,
    pub target: ReviewTargetDto,
}
message!(ReviewOpen, "review.open", Query, ReviewDto);

/// F-33.2: marca o desmarca un archivo como revisado en su blob actual.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkReviewFile {
    pub repo: String,
    pub target: ReviewTargetDto,
    pub path: String,
    pub blob: String,
    pub reviewed: bool,
}
message!(MarkReviewFile, "review.markFile", Command, ());

/// F-33.3: crea (sin `id`) o edita un borrador. Devuelve su id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveReviewDraft {
    pub repo: String,
    pub target: ReviewTargetDto,
    #[serde(default)]
    pub id: Option<String>,
    pub path: String,
    pub line: u32,
    #[serde(default)]
    pub side: ReviewSideDto,
    pub body: String,
    /// Commit head sobre el que se comenta.
    pub commit: String,
}
message!(SaveReviewDraft, "review.saveDraft", Command, String);

/// F-33.3: elimina un borrador.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteReviewDraft {
    pub repo: String,
    pub target: ReviewTargetDto,
    pub id: String,
}
message!(DeleteReviewDraft, "review.deleteDraft", Command, ());

/// F-33.4: publica todos los borradores como una única revisión de la PR.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishReview {
    pub repo: String,
    pub target: ReviewTargetDto,
    /// Comentario general opcional.
    #[serde(default)]
    pub body: String,
}
message!(PublishReview, "review.publish", Command, ());

/// F-33.5: comentarios de revisión publicados en la PR, con su seguimiento frente al head.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewPrComments {
    pub repo: String,
    pub target: ReviewTargetDto,
}
message!(
    ReviewPrComments,
    "review.prComments",
    Query,
    Vec<ReviewCommentDto>
);

/// F-33.6: gravedad de un hallazgo de la IA.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSeverityDto {
    #[default]
    Info,
    Warning,
    Error,
}

/// F-33.6: comentario sugerido por la IA (nunca se publica sin pasar a borrador).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSuggestionDto {
    pub path: String,
    pub line: u32,
    pub side: ReviewSideDto,
    pub severity: ReviewSeverityDto,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

/// F-33.6: «Revisar con IA» todo el cambio o un archivo (`path`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewWithAi {
    pub repo: String,
    pub target: ReviewTargetDto,
    #[serde(default)]
    pub path: Option<String>,
}
message!(ReviewWithAi, "review.ai", Query, Vec<ReviewSuggestionDto>);

// ───────────────────────────── Bisect guiado (F-35) ─────────────────────────────

// ─────────────────── Configuración de git y herramientas externas (F-39) ───────────────────

/// F-39.1: ámbito editable de la configuración de git.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitConfigScope {
    #[default]
    Global,
    Local,
}

/// F-39.1: entrada de `git config --list --show-origin`. Un valor sensible llega redactado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigEntryDto {
    pub key: String,
    /// Valor tal cual o redactado si `sensitive`.
    #[serde(default)]
    pub value: String,
    /// Archivo de origen (`/home/ana/.gitconfig`).
    #[serde(default)]
    pub origin: String,
    pub scope: GitConfigScope,
    /// El valor se ha redactado: editarlo exige escribir uno nuevo.
    #[serde(default)]
    pub sensitive: bool,
    /// No se puede editar ni borrar desde Arka (`credential.helper`, claves con credenciales).
    #[serde(default)]
    pub read_only: bool,
    /// Es el valor que usa git (no lo anula otro ámbito ni una aparición posterior).
    #[serde(default)]
    pub effective: bool,
}

/// F-39.4: valor efectivo de una clave y el ámbito que lo aporta (`system`, `global`, `local`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigEffectiveDto {
    pub key: String,
    pub value: String,
    pub scope: String,
    #[serde(default)]
    pub sensitive: bool,
}

/// F-39.4: clave definida en global y en local con valores distintos (gana local).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigConflictDto {
    pub key: String,
    pub global_value: String,
    pub local_value: String,
}

/// F-39.1: configuración global y, si hay repositorio, local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigDto {
    pub global: Vec<GitConfigEntryDto>,
    #[serde(default)]
    pub local: Vec<GitConfigEntryDto>,
    /// Se ha leído la configuración local de un repositorio.
    #[serde(default)]
    pub has_local: bool,
    #[serde(default)]
    pub effective: Vec<GitConfigEffectiveDto>,
    #[serde(default)]
    pub conflicts: Vec<GitConfigConflictDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitConfig {
    /// Repositorio para la pestaña local; `None` = solo global.
    #[serde(default)]
    pub repo: Option<String>,
}
message!(GitConfig, "gitConfig.list", Query, GitConfigDto);

/// F-39.2: `git config --global|--local <clave> <valor>`. El valor nunca aparece en `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetGitConfig {
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub scope: GitConfigScope,
    pub key: String,
    #[serde(default)]
    pub value: String,
}
message!(SetGitConfig, "gitConfig.set", Command, ());

impl std::fmt::Debug for SetGitConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetGitConfig")
            .field("repo", &self.repo)
            .field("scope", &self.scope)
            .field("key", &self.key)
            .field("value", &"***")
            .finish()
    }
}

/// F-39.2: `git config --global|--local --unset-all <clave>` (tras confirmación en la UI).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsetGitConfig {
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub scope: GitConfigScope,
    pub key: String,
}
message!(UnsetGitConfig, "gitConfig.unset", Command, ());

/// F-39.5: herramienta de `git difftool|mergetool --tool-help`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalToolDto {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Instalada (git la puede lanzar).
    #[serde(default)]
    pub available: bool,
    /// Definida por el usuario con `difftool.<nombre>.cmd` / `mergetool.<nombre>.cmd`.
    #[serde(default)]
    pub user_defined: bool,
}

/// F-39.5: herramientas detectadas y las preferidas (`diff.tool` / `merge.tool` efectivos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalToolsDto {
    pub diff_tools: Vec<ExternalToolDto>,
    pub merge_tools: Vec<ExternalToolDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_tool: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExternalTools {
    #[serde(default)]
    pub repo: Option<String>,
}
message!(
    ExternalTools,
    "gitConfig.externalTools",
    Query,
    ExternalToolsDto
);

/// F-39.6: abre el diff de un archivo en la herramienta externa (`git difftool`, proceso aparte).
/// Sin `commit`: cambios del árbol de trabajo (`staged` = preparados). Con `commit`: ese commit
/// contra `parent` (o su primer padre).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDiffTool {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub staged: bool,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
}
message!(OpenDiffTool, "gitConfig.openDiffTool", Command, ());

/// F-39.6: abre un archivo en conflicto en la herramienta externa (`git mergetool`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenMergeTool {
    pub repo: String,
    pub path: String,
}
message!(OpenMergeTool, "gitConfig.openMergeTool", Command, ());

// ───────────────────────────── Sparse checkout y clonado parcial (F-40) ─────────────────────────────

/// F-41.1: qué se analiza: un commit o un rango (PR, rama frente a su base o comparación).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImprovementTargetDto {
    Commit { hash: String },
    Range(ReviewTargetDto),
}

/// F-41.3: categoría de un hallazgo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImprovementCategoryDto {
    Simplification,
    Readability,
    Performance,
    Errors,
    Security,
    Tests,
    Architecture,
}

/// F-41.3: severidad de un hallazgo (de más a menos importante).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImprovementSeverityDto {
    Important,
    Minor,
    Nit,
}

/// F-41.3: el hallazgo se apoya en el diff (`evidence`) o es una inferencia del modelo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FindingBasisDto {
    Evidence,
    #[default]
    Inference,
}

/// F-41.3: mejora propuesta por la IA (nunca se aplica sola).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementFindingDto {
    pub id: String,
    pub category: ImprovementCategoryDto,
    pub severity: ImprovementSeverityDto,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub message: String,
    /// Diff unificado sugerido, ya normalizado (cabeceras `---`/`+++`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_diff: Option<String>,
    pub basis: FindingBasisDto,
}

/// F-41.5: probabilidad estimada de que un bloque lo haya generado una IA (heurística, no prueba).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiLikelihoodDto {
    Low,
    Medium,
    High,
}

/// F-41.5: de dónde sale la estimación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiSignalSourceDto {
    /// Trailers o marcas de herramientas en los mensajes de commit.
    Metadata,
    /// Juicio del modelo sobre el estilo del bloque.
    Model,
}

/// F-41.5: estimación por archivo o bloque con las señales que la explican.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCodeEstimateDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    pub likelihood: AiLikelihoodDto,
    pub source: AiSignalSourceDto,
    pub signals: Vec<String>,
}

/// F-41.2: lo que se enviaría al proveedor, para confirmarlo antes de gastar tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementsPlanDto {
    /// Archivos que se envían.
    pub files: Vec<String>,
    /// Líneas añadidas o borradas que se envían.
    pub lines: u32,
    /// Caracteres del prompt completo.
    pub chars: u32,
    /// Tokens aproximados de entrada (~4 caracteres por token).
    pub tokens: u64,
    pub provider: String,
    pub model: String,
    /// Archivos que nunca se envían (política de secretos, lockfiles, binarios).
    pub omitted: Vec<String>,
    /// Archivos recortados por el presupuesto (se analiza solo el principio).
    pub truncated: Vec<String>,
    /// Hay memoria del repositorio indexada que se adjunta como contexto.
    pub memory: bool,
}

/// F-41.3/F-41.5: resultado del análisis.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementsReportDto {
    pub findings: Vec<ImprovementFindingDto>,
    pub ai_estimates: Vec<AiCodeEstimateDto>,
    pub analyzed: Vec<String>,
    pub omitted: Vec<String>,
    pub truncated: Vec<String>,
    /// Commit head analizado (para convertir hallazgos en borradores de F-33).
    pub head_hash: String,
    pub ai_detection: bool,
}

/// F-41.2: estimación de archivos, líneas y tokens sin llamar al modelo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanImprovements {
    pub repo: String,
    pub target: ImprovementTargetDto,
}
message!(
    PlanImprovements,
    "review.improvements.plan",
    Query,
    ImprovementsPlanDto
);

/// F-41.3: analiza mejoras (y, si se pide, la estimación de código generado por IA).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeImprovements {
    pub repo: String,
    pub target: ImprovementTargetDto,
    #[serde(default)]
    pub detect_ai: bool,
}
message!(
    AnalyzeImprovements,
    "review.improvements.analyze",
    Query,
    ImprovementsReportDto
);

/// F-41.3: progreso de `review.improvements.analyze` por `dispatch_stream`; cada fragmento es este JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImprovementsProgressDto {
    /// Texto de la respuesta (JSON parcial con los hallazgos).
    Text { text: String },
    /// El modelo razona antes de responder: caracteres de este fragmento de razonamiento.
    Thinking { chars: u32 },
}

/// F-41.4: resultado de `git apply --check` sobre el working tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedPatchCheckDto {
    pub ok: bool,
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-41.4: comprueba si el diff sugerido se puede aplicar (no toca nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckSuggestedPatch {
    pub repo: String,
    pub patch: String,
}
message!(
    CheckSuggestedPatch,
    "review.patch.check",
    Query,
    SuggestedPatchCheckDto
);

/// F-41.4: aplica el diff sugerido al working tree (sin commit), tras confirmación en la UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplySuggestedPatch {
    pub repo: String,
    pub patch: String,
}
message!(ApplySuggestedPatch, "review.patch.apply", Command, ());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_34_el_resultado_de_buscar_actualizaciones_se_etiqueta_por_estado() {
        let available = UpdateCheckDto::Available {
            current: "0.12.0".into(),
            version: "0.13.0".into(),
            notes: Some("- Nuevo".into()),
            date: None,
        };
        assert_eq!(
            serde_json::to_value(&available).unwrap(),
            serde_json::json!({"status":"available","current":"0.12.0","version":"0.13.0","notes":"- Nuevo"})
        );
        let unsupported = UpdateCheckDto::Unsupported {
            current: "0.12.0".into(),
            reason: UpdateUnsupportedReason::PackageManager,
        };
        assert_eq!(
            serde_json::to_value(&unsupported).unwrap(),
            serde_json::json!({"status":"unsupported","current":"0.12.0","reason":"packageManager"})
        );
        let back: UpdateCheckDto =
            serde_json::from_str(r#"{"status":"notConfigured","current":"0.12.0"}"#).unwrap();
        assert_eq!(
            back,
            UpdateCheckDto::NotConfigured {
                current: "0.12.0".into()
            }
        );
        let progress = UpdateProgressDto {
            downloaded: 10,
            total: Some(100),
            percent: Some(10),
        };
        assert_eq!(
            serde_json::to_string(&progress).unwrap(),
            r#"{"downloaded":10,"total":100,"percent":10}"#
        );
        assert_eq!(CheckForUpdates::TYPE, "updates.check");
        assert_eq!(InstallUpdate::KIND, MessageKind::Command);
    }
    #[test]
    fn los_tipos_de_mensaje_son_unicos() {
        let types = [
            ForgeAccounts::TYPE,
            ConnectForge::TYPE,
            DisconnectForge::TYPE,
            ForgeRepositories::TYPE,
            SshConnections::TYPE,
            SaveSshConnection::TYPE,
            DeleteSshConnection::TYPE,
            TestSshConnection::TYPE,
            SshListDirectory::TYPE,
            SshFindRepositories::TYPE,
            SshRepositories::TYPE,
            AddSshRepositories::TYPE,
            RemoveSshRepository::TYPE,
            SshCloneRepository::TYPE,
            SshRepositoryStatus::TYPE,
            SystemEnvironment::TYPE,
            SystemVolumes::TYPE,
            ThirdPartyTools::TYPE,
            InstallThirdPartyTool::TYPE,
            EngramStatus::TYPE,
            EngramObservations::TYPE,
            EngramStart::TYPE,
            AuditLogEntries::TYPE,
            ClearAuditLog::TYPE,
            GetSettings::TYPE,
            UpdateSettings::TYPE,
            WorkspaceRecents::TYPE,
            WorkspaceSnapshot::TYPE,
            WorkspaceInspect::TYPE,
            ValidateCloneUrl::TYPE,
            OpenRepository::TYPE,
            InitRepository::TYPE,
            CloneRepository::TYPE,
            ToggleFavorite::TYPE,
            RemoveRecent::TYPE,
            WorkspaceGroups::TYPE,
            SaveProjectGroup::TYPE,
            DeleteProjectGroup::TYPE,
            AssignProjectGroup::TYPE,
            ScanWorkspaceFolder::TYPE,
            AddWorkspaceRepositories::TYPE,
            VcHistory::TYPE,
            VcCommitDetail::TYPE,
            VcCommitFileDiff::TYPE,
            VcFileHistory::TYPE,
            VcBlame::TYPE,
            VcStatus::TYPE,
            VcDiff::TYPE,
            VcFileDiff::TYPE,
            ApplyDiffSelection::TYPE,
            VcRepoSize::TYPE,
            VcBranches::TYPE,
            VcAuthors::TYPE,
            ValidateBranchName::TYPE,
            ValidateCommitMessage::TYPE,
            Stage::TYPE,
            Unstage::TYPE,
            Discard::TYPE,
            Commit::TYPE,
            Checkout::TYPE,
            CreateBranch::TYPE,
            DeleteBranch::TYPE,
            Fetch::TYPE,
            Pull::TYPE,
            Push::TYPE,
            VcRemotes::TYPE,
            ValidateRemote::TYPE,
            VcForcePushPreview::TYPE,
            ForcePush::TYPE,
            AddRemote::TYPE,
            RenameRemote::TYPE,
            SetRemoteUrl::TYPE,
            RemoveRemote::TYPE,
            Stash::TYPE,
            StashPop::TYPE,
            VcStashes::TYPE,
            VcStashDiff::TYPE,
            StashApply::TYPE,
            StashDrop::TYPE,
            VcTags::TYPE,
            VcPublishedTags::TYPE,
            CreateTag::TYPE,
            DeleteTag::TYPE,
            PushTags::TYPE,
            VcWorktrees::TYPE,
            VcWorktreeLocation::TYPE,
            VcWorktreeSuggestedPath::TYPE,
            VcValidateWorktreeCreate::TYPE,
            VcWorktreeDeletePreview::TYPE,
            VcWorktreePrunePreview::TYPE,
            CreateWorktree::TYPE,
            RemoveWorktree::TYPE,
            RemoveAllWorktrees::TYPE,
            LockWorktree::TYPE,
            UnlockWorktree::TYPE,
            PruneWorktrees::TYPE,
            SetWorktreeRepoBase::TYPE,
            SetWorktreeColor::TYPE,
            EnsureWorktreeColors::TYPE,
            OptimizeRepository::TYPE,
            VcRepoHealth::TYPE,
            VcRepoSizeHistory::TYPE,
            RecordRepoSizeSample::TYPE,
            VcFsck::TYPE,
            VcMaintenanceStatus::TYPE,
            PruneRemote::TYPE,
            RunMaintenance::TYPE,
            StartMaintenance::TYPE,
            StopMaintenance::TYPE,
            ClearStaleLock::TYPE,
            VcMergePreview::TYPE,
            Merge::TYPE,
            VcRebasePreview::TYPE,
            Rebase::TYPE,
            VcValidateRebasePlan::TYPE,
            CherryPick::TYPE,
            Revert::TYPE,
            Reset::TYPE,
            VcResetPreview::TYPE,
            ContinueOperation::TYPE,
            AbortOperation::TYPE,
            SkipOperation::TYPE,
            VcConflictFile::TYPE,
            SaveConflictResolution::TYPE,
            MarkConflictResolved::TYPE,
            VcConflictSession::TYPE,
            VcConflictResultDiff::TYPE,
            InsightsActivity::TYPE,
            ListProfiles::TYPE,
            CurrentIdentity::TYPE,
            SaveProfile::TYPE,
            DeleteProfile::TYPE,
            SaveRule::TYPE,
            DeleteRule::TYPE,
            ApplyProfile::TYPE,
            AutoApplyIdentity::TYPE,
            ImportGlobalIdentity::TYPE,
            SetGlobalProfile::TYPE,
            SyncGlobalIdentity::TYPE,
            AiSettings::TYPE,
            ListModels::TYPE,
            GenerateCommitMessage::TYPE,
            ExplainCommit::TYPE,
            GeneratePullRequest::TYPE,
            Chat::TYPE,
            SuggestConflictResolution::TYPE,
            ResolveAllConflicts::TYPE,
            ChatContextPreview::TYPE,
            RenderChatPrompt::TYPE,
            ChatPrompts::TYPE,
            SaveChatPrompt::TYPE,
            DeleteChatPrompt::TYPE,
            ChatHistoryList::TYPE,
            ChatHistoryGet::TYPE,
            ChatHistorySave::TYPE,
            ChatHistoryDelete::TYPE,
            ConfigureProvider::TYPE,
            RemoveProviderKey::TYPE,
            UpdateAiPreferences::TYPE,
            TestConnection::TYPE,
            GhStatus::TYPE,
            GhPullRequests::TYPE,
            GhPullRequest::TYPE,
            GhCreatePullRequest::TYPE,
            GhCheckoutPullRequest::TYPE,
            GhIssues::TYPE,
            GhIssue::TYPE,
            GhCreateIssue::TYPE,
            GhCreateIssueBranch::TYPE,
            GhRepositories::TYPE,
            GhOwners::TYPE,
            GhCreateRepository::TYPE,
            GhNotifications::TYPE,
            GhMarkNotificationRead::TYPE,
            GhMarkAllNotificationsRead::TYPE,
            PickDirectory::TYPE,
            OpenExternal::TYPE,
            NotifySystem::TYPE,
            ShowInFolder::TYPE,
            OpenAssistantWindow::TYPE,
            OpenSystemTerminal::TYPE,
            // F-25
            VcReflog::TYPE,
            RestoreRef::TYPE,
            VcRefDiff::TYPE,
            VcLostCommits::TYPE,
            ExpireReflog::TYPE,
            VcUndoPreview::TYPE,
            UndoLastOperation::TYPE,
            VcReflogExpiry::TYPE,
            VcRecoverPreview::TYPE,
            RecoverState::TYPE,
            // F-26
            VcSubmodules::TYPE,
            UpdateSubmodules::TYPE,
            SyncSubmodules::TYPE,
            VcSubmoduleAddPreview::TYPE,
            AddSubmodule::TYPE,
            VcSubmoduleRemovePreview::TYPE,
            RemoveSubmodule::TYPE,
            VcSubmoduleRemotePreview::TYPE,
            UpdateSubmoduleRemote::TYPE,
            VcLfsStatus::TYPE,
            LfsPull::TYPE,
            LfsFetch::TYPE,
            VcLfsFsck::TYPE,
            VcLargeFiles::TYPE,
            VcLfsTrackPreview::TYPE,
            ConfigureLfs::TYPE,
            VcIgnorePreview::TYPE,
            IgnorePath::TYPE,
            VcHooks::TYPE,
            VcHookContent::TYPE,
            SetHookEnabled::TYPE,
            RunHook::TYPE,
            InstallSampleHook::TYPE,
            // F-31
            VcCommitSignatures::TYPE,
            VcCommitSignature::TYPE,
            VcTagSignatures::TYPE,
            VcTrustedKeys::TYPE,
            // F-30
            VcCompareRefs::TYPE,
            VcCompareFileDiff::TYPE,
            VcRulesFile::TYPE,
            SaveRulesFile::TYPE,
            VcRulesPreview::TYPE,
            VcTrackedIgnored::TYPE,
            UntrackPaths::TYPE,
            // F-32
            SshKeys::TYPE,
            GenerateSshKey::TYPE,
            SshPublicKey::TYPE,
            AddSshKeyToAgent::TYPE,
            TestSshKey::TYPE,
            UploadSshKeyToGitHub::TYPE,
            ImportSshKey::TYPE,
            DeleteSshKey::TYPE,
            // F-33
            ReviewOpen::TYPE,
            MarkReviewFile::TYPE,
            SaveReviewDraft::TYPE,
            DeleteReviewDraft::TYPE,
            PublishReview::TYPE,
            ReviewPrComments::TYPE,
            ReviewWithAi::TYPE,
            // F-35
            VcBisectState::TYPE,
            VcBisectCheck::TYPE,
            StartBisect::TYPE,
            MarkBisect::TYPE,
            ResetBisect::TYPE,
            // F-38
            ArchiveRef::TYPE,
            VcCommitNote::TYPE,
            SetCommitNote::TYPE,
            RemoveCommitNote::TYPE,
            VcNotes::TYPE,
            PushNotes::TYPE,
            // F-36
            VcPatchExportPreview::TYPE,
            VcExportPatches::TYPE,
            VcPreviewPatch::TYPE,
            VcApplyPatch::TYPE,
            PickPatchFiles::TYPE,
            // F-39
            GitConfig::TYPE,
            SetGitConfig::TYPE,
            UnsetGitConfig::TYPE,
            ExternalTools::TYPE,
            OpenDiffTool::TYPE,
            OpenMergeTool::TYPE,
            // F-40
            VcSparseCheckout::TYPE,
            VcSparsePreview::TYPE,
            SetSparsePaths::TYPE,
            AddSparsePaths::TYPE,
            SetSparseEnabled::TYPE,
            // F-41
            PlanImprovements::TYPE,
            AnalyzeImprovements::TYPE,
            CheckSuggestedPatch::TYPE,
            ApplySuggestedPatch::TYPE,
        ];
        let mut sorted = types.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), types.len(), "hay TYPE duplicados");
    }
    #[test]
    fn f_32_generar_clave_nunca_muestra_la_passphrase_en_debug() {
        let msg: GenerateSshKey = serde_json::from_str(
            r#"{"keyType":"ed25519","name":"id_ed25519","comment":"ana@ejemplo.com","passphrase":"s3creta-larga"}"#,
        )
        .unwrap();
        assert_eq!(msg.key_type, SshKeyTypeDto::Ed25519);
        let debug = format!("{msg:?}");
        assert!(!debug.contains("s3creta-larga"));
        assert!(debug.contains("***"));
        assert_eq!(GenerateSshKey::TYPE, "sshKeys.generate");
        assert_eq!(GenerateSshKey::KIND, MessageKind::Command);
    }

    #[test]
    fn f_32_6_cargar_en_el_agente_nunca_muestra_la_passphrase() {
        let msg: AddSshKeyToAgent =
            serde_json::from_str(r#"{"name":"id","passphrase":"s3creta-larga"}"#).unwrap();
        assert!(!format!("{msg:?}").contains("s3creta-larga"));
        // Sin passphrase el mensaje sigue siendo `{"name": …}`.
        let plain: AddSshKeyToAgent = serde_json::from_str(r#"{"name":"id"}"#).unwrap();
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            serde_json::json!({"name": "id"})
        );
        assert_eq!(ImportSshKey::TYPE, "sshKeys.import");
        assert_eq!(DeleteSshKey::KIND, MessageKind::Command);
    }

    #[test]
    fn f_32_claves_ssh_serializan_en_camel_case_sin_privada() {
        let key = SshKeyDto {
            name: "id_ed25519".into(),
            public_path: "/home/ana/.ssh/id_ed25519.pub".into(),
            key_type: "ED25519".into(),
            bits: Some(256),
            fingerprint: Some("SHA256:abc".into()),
            loaded: true,
            ..SshKeyDto::default()
        };
        let json = serde_json::to_value(&key).unwrap();
        assert_eq!(json["publicPath"], "/home/ana/.ssh/id_ed25519.pub");
        assert_eq!(json["keyType"], "ED25519");
        assert!(json.get("privatePath").is_none());
        assert_eq!(
            serde_json::to_value(SshKeyTestStatus::HostKeyChanged).unwrap(),
            "host-key-changed"
        );
        let q: TestSshKey = serde_json::from_str(r#"{"forge":"gitlab"}"#).unwrap();
        assert_eq!(q.forge, ForgeKind::Gitlab);
        assert_eq!(q.name, None);
    }

    #[test]
    fn f_33_revision_serializa_en_camel_case_con_estados_estables() {
        let q: ReviewOpen = serde_json::from_str(
            r#"{"repo":"/r","target":{"base":"origin/main","head":"origin/x","pr":12}}"#,
        )
        .unwrap();
        assert_eq!(q.target.pr, Some(12));
        assert_eq!(ReviewOpen::TYPE, "review.open");
        let draft: SaveReviewDraft = serde_json::from_str(
            r#"{"repo":"/r","target":{"base":"main","head":"x"},"path":"a.rs","line":3,"body":"b","commit":"c"}"#,
        )
        .unwrap();
        assert_eq!(draft.side, ReviewSideDto::Right);
        assert_eq!(draft.id, None);
        let comment = ReviewCommentDto {
            id: "d1".into(),
            path: "a.rs".into(),
            line: 3,
            side: ReviewSideDto::Left,
            body: "b".into(),
            commit: "c".into(),
            draft: true,
            author: None,
            url: None,
            created_at: String::new(),
            fix_status: FixStatusDto::PossiblyFixed,
        };
        let json = serde_json::to_value(&comment).unwrap();
        assert_eq!(json["fixStatus"], "possibly-fixed");
        assert_eq!(json["side"], "left");
        assert!(json.get("author").is_none());
        assert_eq!(
            serde_json::to_value(ReviewFileStateDto::Changed).unwrap(),
            "changed"
        );
        assert_eq!(
            serde_json::to_value(ReviewSeverityDto::Warning).unwrap(),
            "warning"
        );
        let target = serde_json::to_value(ReviewTargetDto {
            base: "main".into(),
            head: "x".into(),
            pr: None,
        })
        .unwrap();
        assert!(target.get("pr").is_none());
    }
    #[test]
    fn i_225_pasos_y_mensajes_antiguos_siguen_siendo_validos() {
        let step: AgentStepDto =
            serde_json::from_str(r#"{"tool":"search","detail":"x","confidence":"EXTRACTED"}"#)
                .unwrap();
        assert_eq!(step.status, AgentStepStatusDto::Ok);
        assert_eq!(step.target, None);
        let msg: ChatMessageDto =
            serde_json::from_str(r#"{"role":"assistant","content":"hola"}"#).unwrap();
        assert!(msg.steps.is_empty());
        let json = serde_json::to_string(&msg).unwrap();
        assert!(!json.contains("steps"), "{json}");
    }
    #[test]
    fn f_39_set_git_config_nunca_muestra_el_valor_en_debug() {
        let msg: SetGitConfig = serde_json::from_str(
            r#"{"scope":"local","repo":"/r","key":"github.token","value":"ghp_secreto"}"#,
        )
        .unwrap();
        assert_eq!(msg.scope, GitConfigScope::Local);
        let debug = format!("{msg:?}");
        assert!(!debug.contains("ghp_secreto"));
        assert!(debug.contains("github.token"));
        assert_eq!(SetGitConfig::KIND, MessageKind::Command);
        assert_eq!(GitConfig::KIND, MessageKind::Query);
    }

    #[test]
    fn f_39_configuracion_serializa_en_camel_case() {
        let entry = GitConfigEntryDto {
            key: "pull.rebase".into(),
            value: "true".into(),
            origin: "/home/ana/.gitconfig".into(),
            scope: GitConfigScope::Global,
            read_only: true,
            ..GitConfigEntryDto::default()
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["scope"], "global");
        assert_eq!(json["readOnly"], true);
        let q: GitConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(q.repo, None);
        let open: OpenDiffTool =
            serde_json::from_str(r#"{"repo":"/r","path":"a.rs","staged":true}"#).unwrap();
        assert!(open.staged);
        assert_eq!(open.commit, None);
        let tools = ExternalToolsDto::default();
        assert!(
            serde_json::to_value(tools)
                .unwrap()
                .get("diffTool")
                .is_none()
        );
    }
    #[test]
    fn f_41_mejoras_con_ia_serializan_en_camel_case() {
        let q: AnalyzeImprovements = serde_json::from_str(
            r#"{"repo":"/r","target":{"kind":"range","base":"main","head":"x","pr":7},"detectAi":true}"#,
        )
        .unwrap();
        assert!(q.detect_ai);
        assert_eq!(
            q.target,
            ImprovementTargetDto::Range(ReviewTargetDto {
                base: "main".into(),
                head: "x".into(),
                pr: Some(7),
            })
        );
        let c = serde_json::to_value(ImprovementTargetDto::Commit { hash: "abc".into() }).unwrap();
        assert_eq!(c, serde_json::json!({"kind":"commit","hash":"abc"}));
        let finding = ImprovementFindingDto {
            id: "f1".into(),
            category: ImprovementCategoryDto::Simplification,
            severity: ImprovementSeverityDto::Nit,
            path: "a.rs".into(),
            start_line: 1,
            end_line: 2,
            message: "m".into(),
            suggested_diff: None,
            basis: FindingBasisDto::Evidence,
        };
        let json = serde_json::to_value(&finding).unwrap();
        assert_eq!(json["startLine"], 1);
        assert_eq!(json["category"], "simplification");
        assert_eq!(json["basis"], "evidence");
        assert!(json.get("suggestedDiff").is_none());
        assert!(ImprovementSeverityDto::Important < ImprovementSeverityDto::Nit);
        assert!(AiLikelihoodDto::High > AiLikelihoodDto::Medium);
        assert_eq!(AnalyzeImprovements::KIND, MessageKind::Query);
        assert_eq!(ApplySuggestedPatch::KIND, MessageKind::Command);
        assert_eq!(CheckSuggestedPatch::TYPE, "review.patch.check");
    }
    #[test]
    fn f_44_observaciones_de_engram_con_valores_por_defecto() {
        let query: EngramObservations = serde_json::from_str("{}").unwrap();
        assert!(!query.all_projects);
        assert_eq!(query.limit, 0);
        let query: EngramObservations =
            serde_json::from_str(r#"{"repo":"/r","allProjects":true,"query":"x","limit":5}"#)
                .unwrap();
        assert!(query.all_projects);
        assert_eq!(query.repo.as_deref(), Some("/r"));
        let dto = EngramObservationDto {
            id: 7,
            kind: "decision".into(),
            topic_key: Some("a/b".into()),
            revision_count: 2,
            ..Default::default()
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains(r#""topicKey":"a/b""#));
        assert!(json.contains(r#""revisionCount":2"#));
        assert_eq!(EngramStart::KIND, MessageKind::Command);
    }
    /// Auditoría #414 / ADR-0014: commands migrados que ya no devuelven read models; la UI
    /// relee con la query existente.
    #[test]
    fn audit_1_commands_migrados_devuelven_id_o_nada() {
        fn command_returns<M: Message<Output = O>, O>() {
            assert_eq!(M::KIND, MessageKind::Command, "{}", M::TYPE);
        }
        command_returns::<SaveProjectGroup, String>();
        command_returns::<SaveChatPrompt, String>();
        command_returns::<SetGlobalProfile, ()>();
    }
}
