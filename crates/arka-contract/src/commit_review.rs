//! F-21.33: revisión de commits con IA y vistas de Memoria.

use serde::{Deserialize, Serialize};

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

/// F-21.34: estado de Engram como destino de las notas de commits (distinto de la vista
/// de F-44, `EngramStatusDto`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramPublishStatusDto {
    pub repo: String,
    /// `not-detected`, `unreachable` o `available`.
    pub state: String,
    /// Solo el host y el puerto, nunca credenciales.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_host: Option<String>,
    /// Motivo legible cuando no está disponible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// La publicación está activada en este repositorio.
    pub publishing: bool,
    pub pending: u32,
    pub published: u32,
    pub failed: u32,
    /// Notas locales que aún no están en la bandeja (para «Publicar notas existentes»).
    pub unpublished: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// F-21.34: estado de la publicación en Engram para el repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEngramPublishStatus {
    pub repo: String,
}
message!(
    MemoryEngramPublishStatus,
    "memory.engramPublishStatus",
    Query,
    EngramPublishStatusDto
);

/// F-21.34: activa o desactiva la publicación de notas en Engram.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySetEngramPublish {
    pub repo: String,
    pub enabled: bool,
}
message!(
    MemorySetEngramPublish,
    "memory.setEngramPublish",
    Command,
    ()
);

/// F-21.34: publica las notas existentes y, si se pide, reintenta las fallidas.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryPublishCommitNotes {
    pub repo: String,
    #[serde(default)]
    pub retry_failed: bool,
}
message!(
    MemoryPublishCommitNotes,
    "memory.publishCommitNotes",
    Command,
    ()
);
