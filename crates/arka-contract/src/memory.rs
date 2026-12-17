//! F-21 · Índice de contexto (Memoria).

use serde::{Deserialize, Serialize};

use crate::kernel::default_true;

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
