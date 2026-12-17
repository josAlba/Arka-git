//! Contrato IPC de Arka Git (ADR-0003, ADR-0008).
//!
//! Único crate que comparten la interfaz (WASM) y el backend. Solo contiene datos serializables:
//! cada mensaje CQRS es un `struct` que implementa [`Message`] con su `TYPE` estable y su `Output`.

#[macro_use]
mod kernel;

mod audit;
mod settings;
mod system;
mod vc;
mod workspace;

pub use audit::*;
pub use kernel::*;
pub use settings::*;
pub use system::*;
pub use vc::*;
pub use workspace::*;

use serde::{Deserialize, Serialize};

// ───────────────────────────── Núcleo del contrato ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCellDto {
    pub date: String,
    pub count: u32,
    pub level: u8,
    pub in_range: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusiestDayDto {
    pub date: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreaksDto {
    pub current: u32,
    pub longest: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityDto {
    pub weeks: Vec<Vec<ActivityCellDto>>,
    pub total: u32,
    pub max: u32,
    pub busiest_day: Option<BusiestDayDto>,
    pub streaks: StreaksDto,
    pub top_authors: Vec<AuthorDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsightsActivity {
    pub repo: String,
    #[serde(default)]
    pub author: Option<String>,
    /// AAAA-MM-DD (por defecto, hoy)
    #[serde(default)]
    pub end: Option<String>,
}
message!(InsightsActivity, "insights.activity", Query, ActivityDto);

// ───────────────────────────── Identity (F-20) ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SigningFormat {
    Gpg,
    Ssh,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityProfileDto {
    /// Vacío al crear: el backend asigna uno.
    pub id: String,
    pub label: String,
    pub user_name: String,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_format: Option<SigningFormat>,
    pub sign_by_default: bool,
    pub color: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    Path,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRuleDto {
    pub profile_id: String,
    pub kind: RuleKind,
    pub pattern: String,
}

/// F-20.1: identidad global leída de `.gitconfig` (sin secretos de la clave, solo su id).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalIdentityDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_format: Option<SigningFormat>,
    #[serde(default)]
    pub sign_by_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesDto {
    pub profiles: Vec<IdentityProfileDto>,
    pub rules: Vec<ProfileRuleDto>,
    /// F-20.1: perfil que Arka considera activo para la identidad global.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile_id: Option<String>,
    /// Identidad actual de git global; `None` si no se pudo leer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<GlobalIdentityDto>,
    /// Perfil con el mismo email que la identidad global (destino de una sincronización).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_profile_id: Option<String>,
    /// `true` cuando la identidad global no coincide exactamente con el perfil activo.
    #[serde(default)]
    pub global_differs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdentityScope {
    Local,
    Global,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentIdentityDto {
    pub user_name: Option<String>,
    pub email: Option<String>,
    pub scope: IdentityScope,
    pub profile_id: Option<String>,
    pub suggested_profile_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdDto {
    pub id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListProfiles;
message!(ListProfiles, "identity.profiles", Query, ProfilesDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentIdentity {
    pub repo: String,
}
message!(
    CurrentIdentity,
    "identity.current",
    Query,
    CurrentIdentityDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveProfile {
    pub profile: IdentityProfileDto,
}
message!(SaveProfile, "identity.saveProfile", Command, IdDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteProfile {
    pub id: String,
}
message!(DeleteProfile, "identity.deleteProfile", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRule {
    pub rule: ProfileRuleDto,
}
message!(SaveRule, "identity.saveRule", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteRule {
    pub kind: RuleKind,
    pub pattern: String,
}
message!(DeleteRule, "identity.deleteRule", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyProfile {
    pub repo: String,
    pub profile_id: String,
}
message!(ApplyProfile, "identity.apply", Command, ());

/// F-20.3: perfil aplicado automáticamente a un repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedRuleDto {
    pub profile_id: String,
    pub label: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoApplyIdentity {
    pub repo: String,
}
message!(
    AutoApplyIdentity,
    "identity.autoApply",
    Command,
    Option<AppliedRuleDto>
);

/// F-20.6: importa `user.name`/`user.email` globales como primer perfil.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportGlobalIdentity;
message!(
    ImportGlobalIdentity,
    "identity.importGlobal",
    Command,
    Option<IdentityProfileDto>
);

/// F-20.1: escribe la identidad del perfil en `git config --global` y lo marca como activo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetGlobalProfile {
    pub profile_id: String,
}
// No devuelve nada (ADR-0014); la UI relee con `ListProfiles`.
message!(SetGlobalProfile, "identity.setGlobal", Command, ());

/// F-20.3: resultado de importar/actualizar un perfil desde la identidad global.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncGlobalResultDto {
    pub profile: IdentityProfileDto,
    pub created: bool,
    pub updated: bool,
    pub active_profile_id: String,
}

/// F-20.3: crea o actualiza (sin duplicar) un perfil con la identidad global actual.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncGlobalIdentity;
message!(
    SyncGlobalIdentity,
    "identity.syncGlobal",
    Command,
    SyncGlobalResultDto
);

// ───────────────────────────── Assistant (F-12) ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProviderKind {
    Openrouter,
    Anthropic,
    Openai,
}

impl AiProviderKind {
    pub const ALL: [AiProviderKind; 3] = [
        AiProviderKind::Openrouter,
        AiProviderKind::Anthropic,
        AiProviderKind::Openai,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderInfoDto {
    pub kind: AiProviderKind,
    pub label: String,
    pub recommended: bool,
    pub default_model: String,
    pub key_url: String,
    pub key_prefix: String,
    pub description: String,
    pub configured: bool,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsDto {
    pub active_provider: Option<AiProviderKind>,
    pub providers: Vec<AiProviderInfoDto>,
    pub language: Language,
    pub conventional_commits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelDto {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitSuggestionDto {
    pub summary: String,
    pub body: String,
}

/// F-12.4: título y descripción propuestos para una pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestSuggestionDto {
    pub title: String,
    pub body: String,
}

/// Nivel de confianza heurístico de una propuesta de resolución (F-07.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictConfidenceDto {
    High,
    Medium,
    Low,
}

/// Propuesta de la IA para un bloque o para un archivo completo (F-07.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSuggestionDto {
    pub path: String,
    /// `None` = archivo completo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
    /// Código o archivo propuesto; nunca se aplica solo.
    pub proposal: String,
    pub explanation: String,
    pub confidence: ConflictConfidenceDto,
    /// Siempre `true`: el usuario debe revisar y aceptar (F-07.3/F-07.4).
    pub pending_review: bool,
}

/// Resultado de «Resolver todo con IA» para un archivo (F-07.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFileSuggestionDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<ConflictSuggestionDto>,
    /// Nivel de confianza del resumen (también viaja dentro de `suggestion`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<ConflictConfidenceDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Query de una propuesta de resolución; `block = None` pide el archivo completo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestConflictResolution {
    pub repo: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
}
message!(
    SuggestConflictResolution,
    "assistant.suggestConflictResolution",
    Query,
    ConflictSuggestionDto
);

/// Recorre todos los archivos en conflicto y devuelve propuestas pendientes de revisión (F-07.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolveAllConflicts {
    pub repo: String,
}
message!(
    ResolveAllConflicts,
    "assistant.resolveAllConflicts",
    Query,
    Vec<ConflictFileSuggestionDto>
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessageDto {
    pub role: ChatRole,
    pub content: String,
    /// #222: modelo que generó la respuesta (solo en mensajes del asistente).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// #225: traza de la investigación que produjo la respuesta (solo del agente).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<AgentStepDto>,
    /// #392: hallazgos estructurados y validados de la respuesta (p. ej. al explicar un commit).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingDto>,
}

/// #392: categoría de un hallazgo del asistente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FindingKindDto {
    Bug,
    /// Posible fallo o riesgo.
    Risk,
    /// Punto fuerte.
    Strength,
    Suggestion,
}

impl FindingKindDto {
    pub const ALL: [FindingKindDto; 4] = [
        FindingKindDto::Bug,
        FindingKindDto::Risk,
        FindingKindDto::Strength,
        FindingKindDto::Suggestion,
    ];
}

/// #392: un hallazgo con título, explicación breve y, si el diff lo permite, archivo y línea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingDto {
    pub kind: FindingKindDto,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// #392: intención de un mensaje del chat que cambia cómo se construye el prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatIntentDto {
    /// «Explicar con IA» un commit: explicación conversacional + hallazgos estructurados.
    ExplainCommit { hash: String },
}

/// #222: respuesta del chat y modelo que la generó (el que informa el proveedor, p. ej. el modelo concreto
/// al que enruta `openrouter/free`, o el configurado si no lo informa).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatReplyDto {
    pub text: String,
    pub model: String,
    /// #392: hallazgos validados (vacío si no se pidieron o el modelo no los devolvió bien).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatAttachmentKind {
    Staged,
    Unstaged,
    Commit,
    /// `ref` = `"base...head"` (la rama que se compara con la base).
    Branch,
    File,
    /// `ref` = número de PR; sin `ref`, la PR abierta de la rama actual.
    PullRequest,
    Conflicts,
    /// Contexto automático del índice de memoria del repositorio (no requiere MCP).
    Memory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAttachmentDto {
    pub kind: ChatAttachmentKind,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// F-12.7: contexto que se enviará con el próximo mensaje (caracteres y tokens estimados).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAttachmentPreviewDto {
    pub kind: ChatAttachmentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    pub label: String,
    pub characters: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPreviewDto {
    pub characters: u64,
    /// Aproximación estable (caracteres / 4) para avisar antes de enviar.
    pub estimated_tokens: u64,
    pub attachments: Vec<ChatAttachmentPreviewDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatContextPreview {
    #[serde(default)]
    pub repo: Option<String>,
    pub text: String,
    #[serde(default)]
    pub attachments: Vec<ChatAttachmentDto>,
}
message!(
    ChatContextPreview,
    "assistant.chatPreview",
    Query,
    ChatPreviewDto
);

/// F-22.1: modo del agente interno de solo lectura.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentModeDto {
    #[default]
    Investigate,
    Plan,
}

/// #225: resultado de un paso de la investigación.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentStepStatusDto {
    #[default]
    Ok,
    /// La herramienta funcionó pero no encontró nada (búsqueda sin resultados…).
    Empty,
    Error,
}

/// F-22.1: una herramienta usada durante la investigación.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStepDto {
    pub tool: String,
    pub detail: String,
    #[serde(default)]
    pub citations: Vec<String>,
    pub confidence: ConfidenceDto,
    /// #225: ok, sin resultados o error.
    #[serde(default)]
    pub status: AgentStepStatusDto,
    /// #224/#225: objetivo de la herramienta (consulta, ruta, tipo de git…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// #224: progreso de `assistant.agent` por `dispatch_stream`; cada fragmento es este JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum AgentProgressDto {
    /// El modelo decide el siguiente paso (`index` = pasos ya hechos).
    Thinking { index: u32 },
    /// Se está ejecutando una herramienta.
    Tool {
        index: u32,
        tool: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    /// Paso terminado con su resultado.
    Done { index: u32, step: AgentStepDto },
    /// Se redacta la respuesta final con la evidencia reunida.
    Answering,
}

/// F-22.1/F-22.2: petición del agente interno (sin MCP, solo lectura).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRun {
    pub repo: String,
    pub task: String,
    #[serde(default)]
    pub mode: AgentModeDto,
    #[serde(default = "default_agent_steps")]
    pub max_steps: u32,
    #[serde(default = "default_agent_budget")]
    pub budget_bytes: u64,
}
message!(AgentRun, "assistant.agent", Query, AgentRunDto);

fn default_agent_steps() -> u32 {
    8
}
fn default_agent_budget() -> u64 {
    24_000
}

/// F-22.1/F-22.2: respuesta del agente con su traza y, en modo plan, el Markdown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunDto {
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_markdown: Option<String>,
    pub steps: Vec<AgentStepDto>,
    pub indexed_rev: Option<String>,
    pub stale: bool,
    pub truncated: bool,
}

/// F-12.8: resuelve las variables de una plantilla con el contexto actual del repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderChatPrompt {
    pub repo: String,
    pub body: String,
}
message!(RenderChatPrompt, "assistant.renderPrompt", Query, String);

/// F-12.8: prompt guardado por el usuario (los de serie también se pueden editar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPromptDto {
    pub id: String,
    pub name: String,
    pub body: String,
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatPromptsDto {
    pub prompts: Vec<ChatPromptDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPrompts;
message!(ChatPrompts, "assistant.prompts", Query, ChatPromptsDto);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveChatPrompt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub body: String,
}
// Devuelve el id del prompt (ADR-0014); la UI relee con `ChatPrompts`.
message!(SaveChatPrompt, "assistant.savePrompt", Command, String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteChatPrompt {
    pub id: String,
}
message!(DeleteChatPrompt, "assistant.deletePrompt", Command, ());

/// F-12.10: resumen de una conversación guardada en `chat-history.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatConversationSummaryDto {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: u32,
    pub attachment_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatConversationDto {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<ChatMessageDto>,
    pub attachments: Vec<ChatAttachmentDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryList {
    pub repo: String,
}
message!(
    ChatHistoryList,
    "assistant.history",
    Query,
    Vec<ChatConversationSummaryDto>
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryGet {
    pub repo: String,
    pub id: String,
}
message!(
    ChatHistoryGet,
    "assistant.historyGet",
    Query,
    Option<ChatConversationDto>
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatHistorySave {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Si falta, se deriva del primer mensaje del usuario.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub messages: Vec<ChatMessageDto>,
    #[serde(default)]
    pub attachments: Vec<ChatAttachmentDto>,
}
message!(
    ChatHistorySave,
    "assistant.historySave",
    Command,
    ChatConversationDto
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryDelete {
    pub repo: String,
    pub id: String,
}
message!(ChatHistoryDelete, "assistant.historyDelete", Command, ());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatencyDto {
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AiSettings;
message!(AiSettings, "assistant.settings", Query, AiSettingsDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListModels {
    pub kind: AiProviderKind,
}
message!(ListModels, "assistant.models", Query, Vec<AiModelDto>);

/// Streaming: emite el texto del modelo a medida que llega.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateCommitMessage {
    pub repo: String,
}
message!(
    GenerateCommitMessage,
    "assistant.generateCommitMessage",
    Query,
    CommitSuggestionDto
);

/// F-12.3: explicación en lenguaje llano de un commit, en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplainCommit {
    pub repo: String,
    pub hash: String,
}
message!(ExplainCommit, "assistant.explainCommit", Query, String);

/// F-12.4: título y descripción de una PR a partir de `base..head`, en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratePullRequest {
    pub repo: String,
    pub base: String,
    pub head: String,
}
message!(
    GeneratePullRequest,
    "assistant.generatePullRequest",
    Query,
    PullRequestSuggestionDto
);

/// Streaming: emite el texto del modelo a medida que llega.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    #[serde(default)]
    pub repo: Option<String>,
    pub messages: Vec<ChatMessageDto>,
    #[serde(default)]
    pub attachments: Vec<ChatAttachmentDto>,
    /// #392: intención del último mensaje (p. ej. explicar un commit con hallazgos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<ChatIntentDto>,
}
message!(Chat, "assistant.chat", Query, ChatReplyDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureProvider {
    pub kind: AiProviderKind,
    pub model: String,
    /// `None` mantiene la clave ya guardada.
    #[serde(default)]
    pub api_key: Option<String>,
    pub activate: bool,
}
message!(ConfigureProvider, "assistant.configure", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAiPreferences {
    pub language: Language,
    pub conventional_commits: bool,
}
message!(
    UpdateAiPreferences,
    "assistant.updatePreferences",
    Command,
    ()
);

/// F-12.1: borra la clave del proveedor del llavero. Si era el activo, pasa a otro configurado (o a ninguno).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveProviderKey {
    pub kind: AiProviderKind,
}
message!(RemoveProviderKey, "assistant.removeKey", Command, ());

/// F-12.1: prueba la conexión con el proveedor. No cambia estado: es una Query (auditoría #414).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestConnection {
    pub kind: AiProviderKind,
}
message!(
    TestConnection,
    "assistant.testConnection",
    Query,
    LatencyDto
);

// ───────────────────────────── Integraciones (F-23) ─────────────────────────────

/// F-23: forja con API soportada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForgeKind {
    Github,
    Gitlab,
    Bitbucket,
}

/// F-23.1: cuenta conectada. Nunca incluye el token (vive en el llavero).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAccountDto {
    /// `forja:host:login`.
    pub id: String,
    pub kind: ForgeKind,
    pub host: String,
    pub login: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    /// Usuario de la API (email de Atlassian en Bitbucket).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_user: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ForgeAccounts;
message!(ForgeAccounts, "forge.accounts", Query, Vec<ForgeAccountDto>);

/// F-23.1: verifica el token y conecta la cuenta.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectForge {
    pub kind: ForgeKind,
    /// Host propio (GitHub Enterprise, GitLab autogestionado). Vacío = el público.
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub auth_user: Option<String>,
    pub token: String,
}
message!(ConnectForge, "forge.connect", Command, ForgeAccountDto);

impl std::fmt::Debug for ConnectForge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectForge")
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("auth_user", &self.auth_user)
            .field("token", &"***")
            .finish()
    }
}

/// F-23.1: desconecta la cuenta y borra su token del llavero.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectForge {
    pub id: String,
}
message!(DisconnectForge, "forge.disconnect", Command, ());

/// F-23.3: repositorios de la cuenta que coinciden con la búsqueda (y públicos si `query` ≥ 3).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeRepositories {
    pub account_id: String,
    #[serde(default)]
    pub query: String,
}
message!(
    ForgeRepositories,
    "forge.repositories",
    Query,
    Vec<RemoteRepositoryDto>
);

// ───────────────────────────── Repositorios remotos por SSH (F-24) ─────────────────────────────

/// F-24.1: cómo se autentica `ssh`. Arka nunca guarda contraseñas ni passphrases (ADR-0010).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SshAuthDto {
    /// Claves cargadas en ssh-agent (o las de `~/.ssh` por defecto).
    Agent,
    /// Clave privada concreta (`-i <ruta> -o IdentitiesOnly=yes`).
    Key { path: String },
    /// `host` es un alias de `~/.ssh/config`: usuario, puerto y clave salen de ahí.
    Config,
}

/// F-24.1: datos editables de una conexión (alta, edición y prueba).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConnectionInputDto {
    pub name: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub auth: SshAuthDto,
}

/// F-24.1: conexión guardada (sin secretos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConnectionDto {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub auth: SshAuthDto,
    /// `usuario@host[:puerto]` para insignias y listas.
    pub label: String,
}

/// F-24.1: resultado de «Probar conexión».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshProbeDto {
    /// `uname -s` del servidor (`Linux`, `Darwin`…).
    pub os: String,
    /// `git version …` o `None` si git no está instalado en el servidor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_version: Option<String>,
    /// `$HOME` remoto.
    pub home: String,
}

/// F-24.2: carpeta de un listado remoto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEntryDto {
    pub name: String,
    pub path: String,
    /// Contiene `.git`.
    pub is_repository: bool,
    /// Empieza por `.`.
    pub hidden: bool,
}

/// F-24.2: listado de una carpeta remota (solo subcarpetas, ordenadas por nombre).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDirectoryDto {
    /// Ruta absoluta resuelta (`pwd` remoto).
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub entries: Vec<RemoteEntryDto>,
}

/// F-24.3: repositorio remoto añadido a Repositorios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRepositoryDto {
    pub connection_id: String,
    pub connection_name: String,
    /// `usuario@host[:puerto]` de la conexión (insignia).
    pub connection_label: String,
    pub path: String,
    pub name: String,
}

/// F-24.5: estado resumido de un repositorio remoto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepoStatusDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub dirty_count: u32,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshConnections;
message!(
    SshConnections,
    "ssh.connections",
    Query,
    Vec<SshConnectionDto>
);

/// F-24.1: crea (sin `id`) o edita (con `id`) una conexión.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSshConnection {
    #[serde(default)]
    pub id: Option<String>,
    pub connection: SshConnectionInputDto,
}
message!(
    SaveSshConnection,
    "ssh.saveConnection",
    Command,
    SshConnectionDto
);

/// F-24.1: borra la conexión y olvida sus repositorios remotos (no toca el servidor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteSshConnection {
    pub id: String,
}
message!(DeleteSshConnection, "ssh.deleteConnection", Command, ());

/// F-24.1: prueba una conexión (guardada o no) en modo `BatchMode`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestSshConnection {
    pub connection: SshConnectionInputDto,
}
message!(TestSshConnection, "ssh.testConnection", Query, SshProbeDto);

/// F-24.2: subcarpetas de `path` (`~` si va vacío).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshListDirectory {
    pub connection_id: String,
    #[serde(default)]
    pub path: String,
}
message!(
    SshListDirectory,
    "ssh.listDirectory",
    Query,
    RemoteDirectoryDto
);

/// F-24.3: repositorios git bajo `root` hasta `depth` niveles (1–6).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshFindRepositories {
    pub connection_id: String,
    pub root: String,
    pub depth: u8,
}
message!(
    SshFindRepositories,
    "ssh.findRepositories",
    Query,
    ScanFolderResultDto
);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshRepositories;
message!(
    SshRepositories,
    "ssh.repositories",
    Query,
    Vec<SshRepositoryDto>
);

/// F-24.3: añade repositorios remotos a Repositorios.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSshRepositories {
    pub connection_id: String,
    pub paths: Vec<String>,
}
message!(AddSshRepositories, "ssh.addRepositories", Command, ());

/// F-24.3: olvida un repositorio remoto (no borra nada en el servidor).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSshRepository {
    pub connection_id: String,
    pub path: String,
}
message!(RemoveSshRepository, "ssh.removeRepository", Command, ());

/// F-24.4: clona en el servidor (streaming del progreso de git) y lo añade a los remotos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshCloneRepository {
    pub connection_id: String,
    pub url: String,
    pub parent_dir: String,
    pub directory_name: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub depth: Option<u32>,
}
message!(SshCloneRepository, "ssh.clone", Command, PathDto);

/// F-24.5: rama y cambios de un repositorio remoto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRepositoryStatus {
    pub connection_id: String,
    pub path: String,
}
message!(
    SshRepositoryStatus,
    "ssh.repositoryStatus",
    Query,
    RemoteRepoStatusDto
);

// ───────────────────────────── GitHub (F-13) ─────────────────────────────

/// F-13.1: instalación y sesión de `gh`, más el usuario visible en la interfaz.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhStatusDto {
    pub installed: bool,
    pub authenticated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Guía legible cuando falta la instalación o la sesión.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Resumen de checks de una PR para pintar un único indicador en la lista.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestChecksDto {
    /// `success`, `failure`, `pending`, `neutral` o `none`.
    pub state: String,
    pub total: u32,
    pub passed: u32,
    pub failed: u32,
    pub pending: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestDto {
    pub number: u32,
    pub title: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_email: Option<String>,
    pub head_ref: String,
    pub base_ref: String,
    pub is_draft: bool,
    pub url: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_decision: Option<String>,
    pub updated_at: String,
    pub checks: PullRequestChecksDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestCheckDto {
    pub name: String,
    /// `success`, `failure`, `pending`, `neutral` o `skipped`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestCommitDto {
    pub oid: String,
    pub message: String,
    pub author: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestDetailDto {
    pub pull_request: PullRequestDto,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<PullRequestCheckDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<PullRequestCommitDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mergeable: Option<String>,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    #[serde(default)]
    pub changed_files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDto {
    pub number: u32,
    pub title: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_email: Option<String>,
    pub url: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
}

/// F-13.5: detalle de una issue. `body` es Markdown en crudo y la UI lo pinta como texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetailDto {
    pub issue: IssueDto,
    #[serde(default)]
    pub body: String,
}

/// Resultado de crear una PR o una issue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreatedDto {
    pub number: u32,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhStatus;
message!(GhStatus, "gh.status", Query, GhStatusDto);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPullRequests {
    pub repo: String,
}
message!(
    GhPullRequests,
    "gh.pullRequests",
    Query,
    Vec<PullRequestDto>
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPullRequest {
    pub repo: String,
    pub number: u32,
}
message!(GhPullRequest, "gh.pullRequest", Query, PullRequestDetailDto);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreatePullRequest {
    pub repo: String,
    pub base: String,
    pub head: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
}
message!(
    GhCreatePullRequest,
    "gh.createPullRequest",
    Command,
    GhCreatedDto
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCheckoutPullRequest {
    pub repo: String,
    pub number: u32,
}
message!(GhCheckoutPullRequest, "gh.checkoutPullRequest", Command, ());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhIssues {
    pub repo: String,
}
message!(GhIssues, "gh.issues", Query, Vec<IssueDto>);

/// F-13.5: detalle de una issue con su cuerpo Markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhIssue {
    pub repo: String,
    pub number: u32,
}
message!(GhIssue, "gh.issue", Query, IssueDetailDto);

/// F-13.5: crea una rama local desde una issue y hace checkout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateIssueBranch {
    pub repo: String,
    pub number: u32,
    pub branch: String,
    pub base: String,
}
message!(GhCreateIssueBranch, "gh.createIssueBranch", Command, ());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateIssue {
    pub repo: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
}
message!(GhCreateIssue, "gh.createIssue", Command, GhCreatedDto);

/// F-13.6: repositorio que ya existe en GitHub y se puede clonar (F-01.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepositoryDto {
    pub name: String,
    pub name_with_owner: String,
    pub owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// URL web del repositorio.
    pub url: String,
    /// URL lista para `git clone`.
    pub clone_url: String,
    pub is_private: bool,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhRepositories {
    /// Vacío = repositorios del usuario autenticado; con valor, de esa organización.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}
message!(
    GhRepositories,
    "gh.repositories",
    Query,
    Vec<RemoteRepositoryDto>
);

/// F-13.6: usuario autenticado y organizaciones donde puede crear repositorios.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhOwners;
message!(GhOwners, "gh.owners", Query, Vec<String>);

/// F-13.6: crea un repositorio remoto vacío o publica una carpeta local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateRepository {
    /// Vacío = usuario autenticado; puede ser una organización.
    #[serde(default)]
    pub owner: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub private: bool,
    /// Solo al crear un repositorio vacío (`gh repo create --add-readme`).
    #[serde(default)]
    pub with_readme: bool,
    /// Carpeta local ya inicializada con git que se publica y recibe push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(default)]
    pub push: bool,
}
message!(
    GhCreateRepository,
    "gh.createRepository",
    Command,
    GhRepositoryCreatedDto
);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhRepositoryCreatedDto {
    pub full_name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub pushed: bool,
}

/// F-13.1: hilo del centro de notificaciones de GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhNotificationDto {
    /// Identificador del hilo (`notifications/threads/<id>`).
    pub id: String,
    /// Motivo: `review_requested`, `mention`, `assign`, `ci_activity`…
    pub reason: String,
    pub title: String,
    /// Tipo del sujeto: `PullRequest`, `Issue`, `Release`, `Discussion`…
    pub item_type: String,
    /// URL web `https://github.com/...` para abrir el hilo.
    pub url: String,
    pub repository: String,
    pub unread: bool,
    pub updated_at: String,
}

/// F-13.1: lista de notificaciones. Por defecto solo las no leídas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhNotifications {
    #[serde(default)]
    pub all: bool,
}
message!(
    GhNotifications,
    "gh.notifications",
    Query,
    Vec<GhNotificationDto>
);

/// F-13.1: marca un hilo como leído.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhMarkNotificationRead {
    pub id: String,
}
message!(
    GhMarkNotificationRead,
    "gh.markNotificationRead",
    Command,
    ()
);

/// F-13.1: marca todos los hilos como leídos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhMarkAllNotificationsRead;
message!(
    GhMarkAllNotificationsRead,
    "gh.markAllNotificationsRead",
    Command,
    ()
);

// ───────────────────────────── Shell (solo entrega; los resuelve la app) ─────────────────────────────

/// F-18.1/F-18.2: resultado de abrir una pestaña de terminal integrada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOpenedDto {
    pub id: String,
    pub title: String,
}

/// F-18.1: evento enviado por el hilo que espera al shell cuando la sesión termina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalExitDto {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<u32>,
}

/// F-18.4: abre la terminal del sistema en la carpeta de un worktree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenSystemTerminal {
    pub cwd: String,
}
message!(OpenSystemTerminal, "shell.openTerminal", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickDirectory {
    #[serde(default)]
    pub title: Option<String>,
}
message!(PickDirectory, "shell.pickDirectory", Query, Option<String>);

/// F-22.2: guarda un plan Markdown con el diálogo nativo. Devuelve la ruta o `None` si se cancela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMarkdown {
    #[serde(default)]
    pub suggested_name: String,
    pub content: String,
}
message!(SaveMarkdown, "shell.saveMarkdown", Command, Option<String>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenExternal {
    pub url: String,
}
message!(OpenExternal, "shell.openExternal", Command, ());

/// F-28: notificación del sistema (la UI decide cuándo: solo sin foco y con el ajuste activo).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifySystem {
    pub title: String,
    pub body: String,
}
message!(NotifySystem, "shell.notify", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShowInFolder {
    pub path: String,
}
message!(ShowInFolder, "shell.showInFolder", Command, ());

/// Abre el asistente del repositorio en una ventana propia (o la enfoca si ya existe).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAssistantWindow {
    pub repo: String,
}
message!(
    OpenAssistantWindow,
    "shell.openAssistantWindow",
    Command,
    ()
);

const ASSISTANT_QUERY: &str = "assistant=";

/// Etiqueta de la ventana del asistente: estable por repositorio y válida para Tauri.
pub fn assistant_window_label(repo: &str) -> String {
    // FNV-1a de 64 bits: determinista entre ejecuciones (no como `DefaultHasher`).
    let hash = repo.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("assistant-{hash:016x}")
}

/// URL de la app para la ventana del asistente, con el repositorio codificado.
pub fn assistant_window_url(repo: &str) -> String {
    let mut out = format!("index.html?{ASSISTANT_QUERY}");
    for b in repo.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Repositorio de la ventana del asistente a partir de `location.search`; `None` en la principal.
pub fn assistant_repo_from_query(search: &str) -> Option<String> {
    let raw = search
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix(ASSISTANT_QUERY))?;
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok().filter(|r| !r.is_empty())
}

// ───────────────────────── F-21 · Índice de contexto (MCP) ─────────────────────────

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

/// F-36.2: diálogo nativo para elegir parches (solo la app). Vacío si se cancela.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickPatchFiles {
    #[serde(default)]
    pub title: Option<String>,
}
message!(PickPatchFiles, "shell.pickPatchFiles", Query, Vec<String>);

// ───────────────────────────── F-37: visor de imágenes y binarios ─────────────────────────────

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
    fn la_ventana_del_asistente_tiene_una_etiqueta_estable_y_valida_por_repo() {
        let a = assistant_window_label("/home/ana/código/arka");
        assert_eq!(a, assistant_window_label("/home/ana/código/arka"));
        assert_ne!(a, assistant_window_label("/home/ana/código/otro"));
        assert!(a.starts_with("assistant-"));
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    }

    #[test]
    fn la_url_de_la_ventana_del_asistente_conserva_el_repo() {
        for repo in [
            "/home/ana/arka",
            "C:\\Users\\Ana\\mis repos\\app&co",
            "/tmp/ñandú/100%?#=+",
        ] {
            let url = assistant_window_url(repo);
            assert!(url.starts_with("index.html?assistant="));
            let query = url.trim_start_matches("index.html");
            assert_eq!(assistant_repo_from_query(query).as_deref(), Some(repo));
        }
    }

    #[test]
    fn sin_parametro_de_asistente_es_la_ventana_principal() {
        assert_eq!(assistant_repo_from_query(""), None);
        assert_eq!(assistant_repo_from_query("?otra=1"), None);
        assert_eq!(assistant_repo_from_query("?assistant="), None);
        assert_eq!(assistant_repo_from_query("?assistant=%ZZ"), None);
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
    fn f_24_1_la_autenticacion_ssh_se_serializa_etiquetada_y_sin_secretos() {
        let input = SshConnectionInputDto {
            name: "dev".into(),
            host: "dev.example.com".into(),
            port: Some(2222),
            user: Some("ana".into()),
            auth: SshAuthDto::Key {
                path: "~/.ssh/id_ed25519".into(),
            },
        };
        let json = serde_json::to_value(&input).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "name": "dev",
                "host": "dev.example.com",
                "port": 2222,
                "user": "ana",
                "auth": { "kind": "key", "path": "~/.ssh/id_ed25519" }
            })
        );
        let agent: SshAuthDto =
            serde_json::from_value(serde_json::json!({ "kind": "agent" })).unwrap();
        assert_eq!(agent, SshAuthDto::Agent);
        let config: SshAuthDto =
            serde_json::from_value(serde_json::json!({ "kind": "config" })).unwrap();
        assert_eq!(config, SshAuthDto::Config);
    }
    #[test]
    fn f_18_los_terminales_serializan_en_camel_case_y_los_ajustes_son_compatibles() {
        let opened = TerminalOpenedDto {
            id: "t1".into(),
            title: "feature/login · zsh".into(),
        };
        assert_eq!(
            serde_json::to_string(&opened).unwrap(),
            r#"{"id":"t1","title":"feature/login · zsh"}"#
        );
        let exit = TerminalExitDto {
            id: "t1".into(),
            code: Some(7),
        };
        assert_eq!(
            serde_json::to_string(&exit).unwrap(),
            r#"{"id":"t1","code":7}"#
        );
        assert_eq!(
            serde_json::to_string(&TerminalExitDto {
                id: "t1".into(),
                code: None
            })
            .unwrap(),
            r#"{"id":"t1"}"#
        );

        // Los ajustes antiguos (sin campos de terminal) siguen cargando.
        let old: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(old.terminal_shell, None);
        assert_eq!(old.terminal_app, None);
        assert!(
            old.gravatar_enabled,
            "#169: un documento antiguo sin el campo carga Gravatar activado"
        );
        assert_eq!(
            serde_json::to_string(&AppSettingsDto::default()).unwrap(),
            r#"{"theme":"dark","language":"es","gitPath":"git","ghPath":"gh","pullMode":"merge","worktreesBaseDir":null,"autoRefreshMinutes":10,"autoFetchMinutes":5,"gravatarEnabled":true,"graphColumns":{"graphWidth":0,"authorWidth":120,"dateWidth":96,"hashWidth":60,"refsWidth":170,"showGraph":true,"authorMode":"avatarName","showDate":true,"relativeDate":true,"showHash":true,"showRefs":true,"showBadges":true,"graphScale":100},"graphFocus":{"layout":"metro","focus":"dimmed","labels":"full","avatars":true,"minimap":true},"notificationsEnabled":true,"signatureBadges":true,"checkUpdatesOnStart":true,"closeBehavior":"background","launchAtLogin":false}"#
        );

        let patch: SettingsPatch =
            serde_json::from_str(r#"{"terminalShell":"/bin/fish","terminalApp":"iTerm"}"#).unwrap();
        assert_eq!(patch.terminal_shell, Some(Some("/bin/fish".into())));
        assert_eq!(patch.terminal_app, Some(Some("iTerm".into())));
        let clear = SettingsPatch {
            terminal_shell: Some(None),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_string(&clear).unwrap(),
            r#"{"terminalShell":null}"#,
            "el patch debe poder volver al valor por defecto"
        );
        // `null` debe llegar como «vaciar» (Some(None)), no confundirse con un campo ausente.
        let clear: SettingsPatch = serde_json::from_str(r#"{"terminalShell":null}"#).unwrap();
        assert_eq!(clear.terminal_shell, Some(None));
        assert_eq!(clear.terminal_app, None);
        let clear: SettingsPatch = serde_json::from_str(r#"{"terminalApp":null}"#).unwrap();
        assert_eq!(clear.terminal_app, Some(None));
        let clear: SettingsPatch = serde_json::from_str(r#"{"worktreesBaseDir":null}"#).unwrap();
        assert_eq!(clear.worktrees_base_dir, Some(None));
        let absent: SettingsPatch = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.terminal_shell, None);
        assert_eq!(absent.worktrees_base_dir, None);
        assert_eq!(absent.gravatar_enabled, None);
        // #90: el ajuste de Gravatar viaja en camelCase; #169 lo activa por defecto.
        let gravatar: SettingsPatch = serde_json::from_str(r#"{"gravatarEnabled":true}"#).unwrap();
        assert_eq!(gravatar.gravatar_enabled, Some(true));
        assert_eq!(
            serde_json::to_string(&SettingsPatch {
                gravatar_enabled: Some(true),
                ..Default::default()
            })
            .unwrap(),
            r#"{"gravatarEnabled":true}"#
        );
        let configured = AppSettingsDto {
            terminal_shell: Some("/bin/fish".into()),
            terminal_app: Some("iTerm".into()),
            ..Default::default()
        };
        let json = serde_json::to_string(&configured).unwrap();
        assert!(json.contains(r#""terminalShell":"/bin/fish""#), "{json}");
        assert!(json.contains(r#""terminalApp":"iTerm""#), "{json}");
        let cmd: OpenSystemTerminal = serde_json::from_str(r#"{"cwd":"/r/wt"}"#).unwrap();
        assert_eq!(cmd.cwd, "/r/wt");
    }
    #[test]
    fn f_13_los_dtos_de_github_usan_camel_case_y_toleran_campos_ausentes() {
        let status = GhStatusDto {
            installed: true,
            authenticated: true,
            version: Some("2.60.1".into()),
            user: Some("monalisa".into()),
            host: Some("github.com".into()),
            detail: None,
        };
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"installed":true,"authenticated":true,"version":"2.60.1","user":"monalisa","host":"github.com"}"#
        );

        let pr = PullRequestDto {
            number: 42,
            title: "Arregla el login".into(),
            author: "monalisa".into(),
            author_avatar: None,
            author_email: None,
            head_ref: "feature/login".into(),
            base_ref: "main".into(),
            is_draft: false,
            url: "https://github.com/o/r/pull/42".into(),
            labels: vec!["bug".into()],
            reviewers: vec!["hubot".into()],
            review_decision: Some("APPROVED".into()),
            updated_at: "2026-12-05T10:00:00Z".into(),
            checks: PullRequestChecksDto {
                state: "success".into(),
                total: 2,
                passed: 2,
                failed: 0,
                pending: 0,
            },
        };
        let json = serde_json::to_string(&pr).unwrap();
        assert!(json.contains(r#""headRef":"feature/login""#), "{json}");
        assert!(json.contains(r#""isDraft":false"#), "{json}");
        assert!(json.contains(r#""state":"success""#), "{json}");

        let created: GhCreatedDto = serde_json::from_str(r#"{"number":7}"#).unwrap();
        assert_eq!(created.number, 7);
        assert_eq!(created.url, "");
        let checkout: GhCheckoutPullRequest =
            serde_json::from_str(r#"{"repo":"/r","number":42}"#).unwrap();
        assert_eq!(checkout.number, 42);
        let create: GhCreatePullRequest =
            serde_json::from_str(r#"{"repo":"/r","base":"main","head":"f","title":"t"}"#).unwrap();
        assert!(!create.draft && create.body.is_empty());
        let detail = IssueDetailDto {
            issue: IssueDto {
                number: 7,
                title: "Bug".into(),
                author: "hubot".into(),
                author_avatar: None,
                author_email: None,
                url: "https://github.com/o/r/issues/7".into(),
                updated_at: "2026-12-04T10:00:00Z".into(),
                labels: vec!["bug".into()],
                assignees: vec!["monalisa".into()],
            },
            body: "Cuerpo".into(),
        };
        let json = serde_json::to_string(&detail).unwrap();
        assert!(json.contains(r#""body":"Cuerpo""#), "{json}");
        assert!(json.contains(r#""updatedAt":"#), "{json}");
        let branch: GhCreateIssueBranch = serde_json::from_str(
            r#"{"repo":"/r","number":7,"branch":"feature/7-x","base":"develop"}"#,
        )
        .unwrap();
        assert_eq!((branch.number, branch.branch.as_str()), (7, "feature/7-x"));

        let repositories: GhRepositories =
            serde_json::from_str(r#"{"owner":"Arka-Labs","limit":50}"#).unwrap();
        assert_eq!(repositories.owner.as_deref(), Some("Arka-Labs"));
        assert_eq!(repositories.limit, Some(50));
        let remote = RemoteRepositoryDto {
            name: "arka-git".into(),
            name_with_owner: "josAlba/arka-git".into(),
            owner: "josAlba".into(),
            description: Some("Cliente git".into()),
            url: "https://github.com/josAlba/arka-git".into(),
            clone_url: "git@github.com:josAlba/arka-git.git".into(),
            is_private: true,
            updated_at: "2026-12-05T10:00:00Z".into(),
            language: Some("Rust".into()),
        };
        let json = serde_json::to_string(&remote).unwrap();
        assert!(
            json.contains(r#""nameWithOwner":"josAlba/arka-git""#),
            "{json}"
        );
        assert!(
            json.contains(r#""cloneUrl":"git@github.com:josAlba/arka-git.git""#),
            "{json}"
        );
        let create: GhCreateRepository = serde_json::from_str(
            r#"{"name":"demo","private":true,"localPath":"/tmp/demo","push":true}"#,
        )
        .unwrap();
        assert!(create.private && create.push);
        assert_eq!(create.local_path.as_deref(), Some("/tmp/demo"));
        assert!(create.owner.is_empty() && !create.with_readme);
        let owners: Vec<String> = serde_json::from_str(r#"["monalisa","Arka-Labs"]"#).unwrap();
        assert_eq!(owners.len(), 2);

        let notification = GhNotificationDto {
            id: "1".into(),
            reason: "review_requested".into(),
            title: "Arregla el login".into(),
            item_type: "PullRequest".into(),
            url: "https://github.com/o/r/pull/42".into(),
            repository: "o/r".into(),
            unread: true,
            updated_at: "2026-12-05T10:00:00Z".into(),
        };
        let json = serde_json::to_string(&notification).unwrap();
        assert!(json.contains(r#""itemType":"PullRequest""#), "{json}");
        assert!(json.contains(r#""updatedAt":"#), "{json}");
        let all: GhNotifications = serde_json::from_str("{}").unwrap();
        assert!(!all.all);
        let read: GhMarkNotificationRead = serde_json::from_str(r#"{"id":"1"}"#).unwrap();
        assert_eq!(read.id, "1");
        assert_eq!(
            serde_json::to_string(&GhMarkAllNotificationsRead).unwrap(),
            "null"
        );

        // Los ajustes antiguos sin `ghPath` siguen cargando con `gh` del PATH.
        let old: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(old.gh_path, DEFAULT_GH_PATH);
        let clear: SettingsPatch = serde_json::from_str(r#"{"ghPath":null}"#).unwrap();
        assert_eq!(clear.gh_path, Some(None));
    }

    #[test]
    fn f_12_7_los_adjuntos_del_chat_serializan_sus_variantes() {
        let branch = ChatAttachmentDto {
            kind: ChatAttachmentKind::Branch,
            reference: Some("main...feature/x".into()),
        };
        assert_eq!(
            serde_json::to_string(&branch).unwrap(),
            r#"{"kind":"branch","ref":"main...feature/x"}"#
        );
        let pr = ChatAttachmentDto {
            kind: ChatAttachmentKind::PullRequest,
            reference: None,
        };
        assert_eq!(
            serde_json::to_string(&pr).unwrap(),
            r#"{"kind":"pullRequest"}"#
        );
        let preview = ChatPreviewDto {
            characters: 4000,
            estimated_tokens: 1000,
            attachments: vec![ChatAttachmentPreviewDto {
                kind: ChatAttachmentKind::Conflicts,
                reference: None,
                label: "Conflictos abiertos".into(),
                characters: 120,
            }],
        };
        let json = serde_json::to_string(&preview).unwrap();
        assert!(json.contains(r#""estimatedTokens":1000"#), "{json}");
        assert!(json.contains(r#""kind":"conflicts""#), "{json}");
    }

    #[test]
    fn f_12_8_y_f_12_10_los_mensajes_de_prompts_e_historial_toleran_campos_ausentes() {
        let save: ChatHistorySave =
            serde_json::from_str(r#"{"repo":"/r","messages":[{"role":"user","content":"hola"}]}"#)
                .unwrap();
        assert!(save.id.is_none() && save.title.is_none() && save.attachments.is_empty());
        let prompt: SaveChatPrompt =
            serde_json::from_str(r#"{"name":"Tests","body":"{{diff}}"}"#).unwrap();
        assert!(prompt.id.is_none());
        let list: ChatHistoryList = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(list.repo, "/r");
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
    fn i_224_el_progreso_del_agente_viaja_como_json_etiquetado() {
        let tool = AgentProgressDto::Tool {
            index: 2,
            tool: "search".into(),
            target: Some("favicon".into()),
        };
        let json = serde_json::to_string(&tool).unwrap();
        assert_eq!(
            json,
            r#"{"phase":"tool","index":2,"tool":"search","target":"favicon"}"#
        );
        assert_eq!(
            serde_json::from_str::<AgentProgressDto>(&json).unwrap(),
            tool
        );
        let thinking = serde_json::to_string(&AgentProgressDto::Thinking { index: 0 }).unwrap();
        assert_eq!(thinking, r#"{"phase":"thinking","index":0}"#);
        let done: AgentProgressDto = serde_json::from_str(
            r#"{"phase":"done","index":1,"step":{"tool":"read_file","detail":"x","confidence":"EXTRACTED","status":"error"}}"#,
        )
        .unwrap();
        match done {
            AgentProgressDto::Done { step, .. } => {
                assert_eq!(step.status, AgentStepStatusDto::Error)
            }
            other => panic!("{other:?}"),
        }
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
    fn i392_chat_con_intencion_y_hallazgos() {
        let chat: Chat = serde_json::from_value(serde_json::json!({
            "repo": "/r",
            "messages": [{"role": "user", "content": "Explica el commit `abc1234`"}],
            "intent": {"type": "explainCommit", "hash": "abc1234"}
        }))
        .unwrap();
        assert_eq!(
            chat.intent,
            Some(ChatIntentDto::ExplainCommit {
                hash: "abc1234".into()
            })
        );
        // Sin intención (clientes y conversaciones anteriores) sigue siendo válido.
        let old: Chat =
            serde_json::from_value(serde_json::json!({"messages": [], "attachments": []})).unwrap();
        assert_eq!(old.intent, None);
        let msg: ChatMessageDto =
            serde_json::from_value(serde_json::json!({"role": "assistant", "content": "x"}))
                .unwrap();
        assert!(msg.findings.is_empty());

        let finding = FindingDto {
            kind: FindingKindDto::Risk,
            title: "t".into(),
            detail: "d".into(),
            file: Some("src/a.rs".into()),
            line: Some(3),
        };
        let json = serde_json::to_value(&finding).unwrap();
        assert_eq!(json["kind"], "risk");
        assert_eq!(json["line"], 3);
        let reply = ChatReplyDto {
            text: "hola".into(),
            model: "m".into(),
            findings: Vec::new(),
        };
        assert!(
            serde_json::to_value(&reply)
                .unwrap()
                .get("findings")
                .is_none()
        );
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

    /// Auditoría #414: probar la conexión no cambia estado, así que es una Query
    /// (como `TestSshConnection`).
    #[test]
    fn audit_2_probar_la_conexion_de_ia_es_una_query() {
        assert_eq!(TestConnection::KIND, MessageKind::Query);
        assert_eq!(TestConnection::TYPE, "assistant.testConnection");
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
