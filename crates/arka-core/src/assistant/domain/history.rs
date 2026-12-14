//! Historial local de conversaciones por repositorio (F-12.10).
//!
//! Solo guarda mensajes y descriptores de adjunto (tipo + referencia): nunca claves ni
//! contenido de archivos sensibles.

use arka_contract::{
    ChatAttachmentDto, ChatConversationDto, ChatConversationSummaryDto, ChatMessageDto, ChatRole,
};
use serde::{Deserialize, Serialize};

/// Longitud máxima del título automático.
pub const TITLE_MAX_CHARS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedConversation {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<ChatMessageDto>,
    pub attachments: Vec<ChatAttachmentDto>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatHistoryState {
    pub conversations: Vec<SavedConversation>,
}

/// Título legible a partir del primer mensaje del usuario.
pub fn title_from_messages(messages: &[ChatMessageDto]) -> String {
    let text = messages
        .iter()
        .find(|m| m.role == ChatRole::User)
        .map(|m| m.content.as_str())
        .unwrap_or_default();
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return "Conversación".into();
    }
    let mut title: String = clean.chars().take(TITLE_MAX_CHARS).collect();
    if clean.chars().count() > TITLE_MAX_CHARS {
        title.push('…');
    }
    title
}

/// Recorta un título explícito y cae al automático si queda vacío.
pub fn normalize_title(title: Option<&str>, messages: &[ChatMessageDto]) -> String {
    let explicit = title.map(str::trim).filter(|t| !t.is_empty());
    match explicit {
        Some(t) => {
            let mut short: String = t.chars().take(80).collect();
            if t.chars().count() > 80 {
                short.push('…');
            }
            short
        }
        None => title_from_messages(messages),
    }
}

impl ChatHistoryState {
    pub fn find(&self, repo: &str, id: &str) -> Option<&SavedConversation> {
        self.conversations
            .iter()
            .find(|c| c.repo == repo && c.id == id)
    }

    pub fn upsert(&mut self, conversation: SavedConversation) -> SavedConversation {
        match self
            .conversations
            .iter_mut()
            .find(|c| c.id == conversation.id)
        {
            Some(existing) => *existing = conversation.clone(),
            None => self.conversations.push(conversation.clone()),
        }
        conversation
    }

    pub fn delete(&mut self, repo: &str, id: &str) -> bool {
        let before = self.conversations.len();
        self.conversations
            .retain(|c| !(c.repo == repo && c.id == id));
        self.conversations.len() != before
    }

    pub fn list(&self, repo: &str) -> Vec<ChatConversationSummaryDto> {
        let mut list: Vec<_> = self
            .conversations
            .iter()
            .filter(|c| c.repo == repo)
            .map(ChatConversationSummaryDto::from)
            .collect();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        list
    }
}

impl From<&SavedConversation> for ChatConversationSummaryDto {
    fn from(c: &SavedConversation) -> Self {
        Self {
            id: c.id.clone(),
            repo: c.repo.clone(),
            title: c.title.clone(),
            created_at: c.created_at.clone(),
            updated_at: c.updated_at.clone(),
            message_count: c.messages.len() as u32,
            attachment_count: c.attachments.len() as u32,
        }
    }
}

impl From<&SavedConversation> for ChatConversationDto {
    fn from(c: &SavedConversation) -> Self {
        Self {
            id: c.id.clone(),
            repo: c.repo.clone(),
            title: c.title.clone(),
            created_at: c.created_at.clone(),
            updated_at: c.updated_at.clone(),
            messages: c.messages.clone(),
            attachments: c.attachments.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: ChatRole, content: &str) -> ChatMessageDto {
        ChatMessageDto {
            findings: Vec::new(),
            role,
            content: content.into(),
            model: None,
            steps: Vec::new(),
        }
    }

    fn conversation(id: &str, repo: &str, title: &str, updated: &str) -> SavedConversation {
        SavedConversation {
            id: id.into(),
            repo: repo.into(),
            title: title.into(),
            created_at: "2026-12-05T10:00:00.000Z".into(),
            updated_at: updated.into(),
            messages: vec![
                msg(ChatRole::User, "hola"),
                msg(ChatRole::Assistant, "¿qué tal?"),
            ],
            attachments: vec![],
        }
    }

    #[test]
    fn f_12_10_titulo_automatico_desde_el_primer_mensaje_del_usuario() {
        assert_eq!(
            title_from_messages(&[
                msg(ChatRole::Assistant, "saludo"),
                msg(ChatRole::User, "  ¿Qué   cambia\n en esta rama? "),
            ]),
            "¿Qué cambia en esta rama?"
        );
        assert_eq!(title_from_messages(&[]), "Conversación");
        let long = format!("{} fin", "a".repeat(80));
        let title = title_from_messages(&[msg(ChatRole::User, &long)]);
        assert_eq!(title.chars().count(), TITLE_MAX_CHARS + 1);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn f_12_10_normaliza_titulos_explicitos() {
        let messages = [msg(ChatRole::User, "auto")];
        assert_eq!(
            normalize_title(Some("  Mi título  "), &messages),
            "Mi título"
        );
        assert_eq!(normalize_title(Some("   "), &messages), "auto");
        assert_eq!(normalize_title(None, &messages), "auto");
    }

    #[test]
    fn f_12_10_lista_por_repositorio_y_ordena_por_fecha() {
        let mut state = ChatHistoryState::default();
        state.upsert(conversation("a", "/r", "Uno", "2026-12-05T10:00:00.000Z"));
        state.upsert(conversation("b", "/r", "Dos", "2026-12-05T12:00:00.000Z"));
        state.upsert(conversation(
            "c",
            "/otro",
            "Tres",
            "2026-12-05T13:00:00.000Z",
        ));
        let list = state.list("/r");
        assert_eq!(
            list.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(),
            vec!["Dos", "Uno"]
        );
        assert_eq!(list[0].message_count, 2);
        assert!(state.list("/nada").is_empty());
    }

    #[test]
    fn f_12_10_guarda_actualiza_y_borra_sin_mezclar_repos() {
        let mut state = ChatHistoryState::default();
        state.upsert(conversation("a", "/r", "Uno", "2026-12-05T10:00:00.000Z"));
        let updated = SavedConversation {
            title: "Uno bis".into(),
            updated_at: "2026-12-05T11:00:00.000Z".into(),
            ..conversation("a", "/r", "Uno", "2026-12-05T10:00:00.000Z")
        };
        state.upsert(updated);
        assert_eq!(state.conversations.len(), 1);
        assert_eq!(state.find("/r", "a").unwrap().title, "Uno bis");
        assert!(state.find("/otro", "a").is_none());
        assert!(!state.delete("/otro", "a"));
        assert!(state.delete("/r", "a"));
        assert!(state.conversations.is_empty());
    }

    #[test]
    fn f_12_10_el_json_no_contiene_claves_ni_secretos() {
        let mut state = ChatHistoryState::default();
        state.upsert(conversation("a", "/r", "Uno", "2026-12-05T10:00:00.000Z"));
        let json = serde_json::to_string(&state).unwrap();
        assert!(!json.contains("apiKey"));
        assert!(!json.contains("sk-"));
        assert!(json.contains("\"repo\":\"/r\""));
    }
}
