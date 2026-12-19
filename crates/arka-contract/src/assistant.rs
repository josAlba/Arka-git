//! Assistant: proveedores de IA, chat, agente y prompts (F-12).

use crate::{ConfidenceDto, Language};
use serde::{Deserialize, Serialize};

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
    /// #392: archivada (oculta de la lista principal, visible en «Archivadas»).
    #[serde(default)]
    pub archived: bool,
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
    /// #392: archivada.
    #[serde(default)]
    pub archived: bool,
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

/// #392: renombra una conversación guardada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryRename {
    pub repo: String,
    pub id: String,
    pub title: String,
}
message!(ChatHistoryRename, "assistant.historyRename", Command, ());

/// #392: archiva o desarchiva una conversación guardada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryArchive {
    pub repo: String,
    pub id: String,
    pub archived: bool,
}
message!(ChatHistoryArchive, "assistant.historyArchive", Command, ());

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

#[cfg(test)]
mod tests {
    use crate::*;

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
        // #392: archived es opcional al leer conversaciones antiguas.
        let summary: ChatConversationSummaryDto = serde_json::from_str(
            r#"{"id":"a","repo":"/r","title":"T","createdAt":"t","updatedAt":"t","messageCount":1,"attachmentCount":0}"#,
        )
        .unwrap();
        assert!(!summary.archived);
        let conv: ChatConversationDto = serde_json::from_str(
            r#"{"id":"a","repo":"/r","title":"T","createdAt":"t","updatedAt":"t","messages":[],"attachments":[]}"#,
        )
        .unwrap();
        assert!(!conv.archived);
    }

    #[test]
    fn i392_renombrar_y_archivar_conversacion_son_commands() {
        assert_eq!(ChatHistoryRename::KIND, MessageKind::Command);
        assert_eq!(ChatHistoryRename::TYPE, "assistant.historyRename");
        assert_eq!(ChatHistoryArchive::KIND, MessageKind::Command);
        assert_eq!(ChatHistoryArchive::TYPE, "assistant.historyArchive");
        let rename: ChatHistoryRename =
            serde_json::from_str(r#"{"repo":"/r","id":"a","title":"Nuevo"}"#).unwrap();
        assert_eq!(rename.title, "Nuevo");
        let archive: ChatHistoryArchive =
            serde_json::from_str(r#"{"repo":"/r","id":"a","archived":true}"#).unwrap();
        assert!(archive.archived);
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

    /// Auditoría #414: probar la conexión no cambia estado, así que es una Query
    /// (como `TestSshConnection`).
    #[test]
    fn audit_2_probar_la_conexion_de_ia_es_una_query() {
        assert_eq!(TestConnection::KIND, MessageKind::Query);
        assert_eq!(TestConnection::TYPE, "assistant.testConnection");
    }
}
