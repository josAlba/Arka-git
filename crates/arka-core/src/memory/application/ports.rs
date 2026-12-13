//! Puertos del contexto de memoria (F-21). El núcleo no abre archivos ni bases.

use async_trait::async_trait;

use arka_contract::{
    ContextBundleDto, ContextEnrichmentDto, DecisionEvidenceDto, McpClientConfigDto, McpStatusDto,
    MemoryDeletePreviewDto, MemoryDoctorDto, MemoryRepoMap, MemorySearchDto, MemoryStatusDto,
    RepoMapDto, SymbolEvolutionStepDto,
};

use super::super::domain::types::{
    DeleteInfo, IndexMeta, JobProgress, Node, Snapshot, StoreDiagnostics, SymbolHit,
};
use crate::shared::{AppResult, Ctx};

/// Archivo que el indexador puede leer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceFile {
    pub path: String,
    pub size: u64,
    pub modified_ms: u64,
    /// Hash de contenido si el adaptador ya lo calculó.
    pub hash: String,
    pub language: String,
}

/// Página de búsqueda del almacén.
#[derive(Debug, Clone, Default)]
pub struct SearchPage {
    pub hits: Vec<SymbolHit>,
    pub total: u64,
    pub next_cursor: Option<String>,
}

/// Persistencia del índice por repositorio (adaptador SQLite, M02).
#[async_trait]
pub trait MemoryStore: Send + Sync {
    async fn meta(&self, repo: &str) -> AppResult<IndexMeta>;
    async fn save_snapshot(&self, repo: &str, snapshot: &Snapshot) -> AppResult<()>;
    async fn load_snapshot(&self, repo: &str, rev: Option<&str>) -> AppResult<Option<Snapshot>>;
    async fn search(
        &self,
        repo: &str,
        query: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> AppResult<SearchPage>;
    async fn symbol(&self, repo: &str, id: &str) -> AppResult<Option<Node>>;
    async fn set_enabled(&self, repo: &str, enabled: bool) -> AppResult<IndexMeta>;
    async fn delete_info(&self, repo: &str, running: bool) -> AppResult<DeleteInfo>;
    async fn delete(&self, repo: &str) -> AppResult<()>;
    async fn gc(&self, repo: &str) -> AppResult<IndexMeta>;
    async fn diagnostics(&self, repo: Option<&str>) -> AppResult<StoreDiagnostics>;
    /// Marca que un repositorio está siendo indexado (para reanudar tras un cierre).
    async fn set_job(&self, repo: &str, job: &JobProgress) -> AppResult<()>;
    async fn job(&self, repo: &str) -> AppResult<Option<JobProgress>>;
}

/// Lectura del worktree y de Git. Nunca hace escrituras en el repositorio.
#[async_trait]
pub trait RepoSource: Send + Sync {
    async fn head_rev(&self, repo: &str) -> AppResult<String>;
    async fn branch(&self, repo: &str) -> AppResult<String>;
    async fn is_dirty(&self, repo: &str) -> AppResult<bool>;
    async fn is_shallow(&self, repo: &str) -> AppResult<bool>;
    async fn list_files(&self, repo: &str) -> AppResult<Vec<SourceFile>>;
    async fn read_text(&self, repo: &str, path: &str) -> AppResult<String>;
    /// Rutas con cambios (preparados o no).
    async fn changed_paths(&self, repo: &str, staged: bool) -> AppResult<Vec<String>>;
}

/// F-21.8/F-21.9: historia y decisiones. Sin `gh` degrada a evidencia local.
#[async_trait]
pub trait HistorySource: Send + Sync {
    async fn symbol_steps(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<Vec<SymbolEvolutionStepDto>>;
    async fn decision_evidence(
        &self,
        repo: &str,
        topic: &str,
    ) -> AppResult<Vec<DecisionEvidenceDto>>;
}

/// F-21.25: enriquecedor opcional; la implementación nula es el valor por defecto.
#[async_trait]
pub trait ContextEnricher: Send + Sync {
    async fn enrich(
        &self,
        repo: &str,
        task: &str,
        limit: usize,
    ) -> AppResult<Vec<ContextEnrichmentDto>>;
}

/// F-21.3: indexación en segundo plano, reanudable y cancelable.
pub trait BackgroundIndexer: Send + Sync {
    fn start(&self, repo: &str, incremental: bool) -> AppResult<()>;
    fn pause(&self, repo: &str) -> AppResult<()>;
    fn resume(&self, repo: &str) -> AppResult<()>;
    fn cancel(&self, repo: &str) -> AppResult<()>;
    fn progress(&self, repo: &str) -> Option<JobProgress>;
    fn running(&self, repo: &str) -> bool;
    /// #338: espera sin bloquear el hilo a que el trabajo de `repo` se detenga tras
    /// `cancel` (con un tope razonable). Por defecto no espera.
    fn wait_stopped(&self, _repo: &str) -> futures::future::BoxFuture<'static, ()> {
        Box::pin(std::future::ready(()))
    }
    /// Vigía opcional de cambios; la implementación nula no hace nada.
    fn watch(&self, _repo: &str) -> AppResult<()> {
        Ok(())
    }
}

/// F-21.5/F-21.6: control del servidor MCP del proceso.
pub trait McpControl: Send + Sync {
    fn status(&self) -> McpStatusDto;
    fn start(&self) -> AppResult<()>;
    fn stop(&self) -> AppResult<()>;
    fn configure(
        &self,
        client: &str,
        repo: Option<&str>,
        write: bool,
    ) -> AppResult<McpClientConfigDto>;
    fn revoke(&self, client: &str) -> AppResult<()>;
}

/// Servicio de contexto que consumen tanto el handler IPC como el servidor MCP.
#[async_trait]
pub trait ContextFacade: Send + Sync {
    async fn status(&self, repo: &str, ctx: &Ctx) -> AppResult<MemoryStatusDto>;
    async fn search(&self, repo: &str, query: &str, limit: u32) -> AppResult<MemorySearchDto>;
    /// F-22.1: repo map para el agente. La implementación nula puede rechazarlo.
    async fn repo_map(&self, _request: &MemoryRepoMap) -> AppResult<RepoMapDto> {
        Err(crate::shared::DomainError::new(
            "memory.repo-map-unsupported",
            "Esta implementación no expone repo_map",
        ))
    }
    async fn get_context(
        &self,
        request: super::super::domain::context::ContextRequest,
    ) -> AppResult<ContextBundleDto>;
    async fn doctor(&self, repo: Option<&str>) -> AppResult<MemoryDoctorDto>;
    async fn delete_preview(&self, repo: &str) -> AppResult<MemoryDeletePreviewDto>;
    async fn symbol_evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<arka_contract::SymbolEvolutionDto>;
    async fn explain(
        &self,
        repo: &str,
        topic: &str,
    ) -> AppResult<arka_contract::DecisionExplanationDto>;
}

// ───────────── F-21.33: revisión de commits con IA (ADR-0012) ─────────────

pub use crate::memory::domain::commit_review::{CommitInfo, ReviewSettings};

/// Lectura del historial para la revisión. Nunca escribe en el repositorio.
#[async_trait]
pub trait CommitLog: Send + Sync {
    /// Rama principal (`origin/HEAD`, o `main`/`master`/`trunk` si existen).
    async fn main_branch(&self, repo: &str) -> AppResult<Option<String>>;
    /// Commits de `rev` por primer padre, del más reciente al más antiguo, con rutas y estadística
    /// respecto al primer padre.
    async fn first_parent(&self, repo: &str, rev: &str, limit: u32) -> AppResult<Vec<CommitInfo>>;
    /// Commits concretos (para reintentos).
    async fn commits(&self, repo: &str, shas: &[String]) -> AppResult<Vec<CommitInfo>>;
    /// Diff del commit respecto a su primer padre, leyendo como mucho `max_bytes`.
    async fn diff(&self, repo: &str, sha: &str, max_bytes: usize) -> AppResult<String>;
}

/// Notas y ajustes de la revisión, guardados en el índice del repositorio.
#[async_trait]
pub trait CommitInsightStore: Send + Sync {
    async fn review_settings(&self, repo: &str) -> AppResult<ReviewSettings>;
    async fn save_review_settings(&self, repo: &str, settings: &ReviewSettings) -> AppResult<()>;
    async fn reviewed_shas(&self, repo: &str) -> AppResult<std::collections::BTreeSet<String>>;
    async fn save_insight(
        &self,
        repo: &str,
        insight: &arka_contract::CommitInsightDto,
    ) -> AppResult<()>;
    /// Notas de la más reciente a la más antigua; `path` filtra por prefijo de ruta tocada.
    async fn insights(
        &self,
        repo: &str,
        limit: u32,
        path: Option<&str>,
    ) -> AppResult<Vec<arka_contract::CommitInsightDto>>;
}

/// Modelo de IA que redacta las notas (el composition root lo cablea al proveedor activo).
#[async_trait]
pub trait InsightModel: Send + Sync {
    /// Proveedor y modelo activos, o `None` si no hay IA configurada.
    async fn describe(&self) -> Option<(String, String)>;
    async fn language(&self) -> arka_contract::Language;
    /// Texto y modelo que respondió.
    async fn complete(
        &self,
        prompt: crate::assistant::domain::Prompt,
        ctx: &Ctx,
    ) -> AppResult<(String, String)>;
}

/// Progreso de la cola de revisión de un repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReviewProgress {
    pub running: bool,
    pub done: u32,
    pub total: u32,
    pub current: Option<String>,
    pub failures: Vec<arka_contract::CommitReviewFailureDto>,
    pub message: Option<String>,
}

/// Qué se pide a la cola.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewJob {
    /// Commits nuevos de HEAD (revisión automática).
    Auto,
    /// Historial de la rama principal.
    Backfill { limit: u32 },
    /// Commits concretos (reintento).
    Shas(Vec<String>),
}

/// Cola en segundo plano, cancelable (adaptador en `arka-infra`).
pub trait BackgroundCommitReviewer: Send + Sync {
    fn enqueue(&self, repo: &str, job: ReviewJob) -> AppResult<()>;
    fn cancel(&self, repo: &str) -> AppResult<()>;
    fn progress(&self, repo: &str) -> Option<ReviewProgress>;
}
