//! Prompt que se envía a un modelo de IA: lo construye `assistant` y también lo usan `memory` (revisión
//! de commits) y `review`.

use std::sync::Arc;

use arka_contract::ChatRole;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptMessage {
    pub role: ChatRole,
    pub content: String,
}

/// Historial de mensajes compartido: el bucle del agente y la petición usan el mismo `Arc`
/// y sólo se copia si otro dueño sigue vivo (`Arc::make_mut`).
pub type PromptMessages = Arc<Vec<PromptMessage>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    pub messages: PromptMessages,
    pub max_tokens: u32,
}

/// Estimación estable para avisar antes de enviar: ~4 caracteres por token.
pub fn estimate_tokens(chars: usize) -> u64 {
    (chars as u64).div_ceil(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estima_unos_cuatro_caracteres_por_token() {
        assert_eq!(estimate_tokens(0), 0);
        assert_eq!(estimate_tokens(1), 1);
        assert_eq!(estimate_tokens(8), 2);
        assert_eq!(estimate_tokens(9), 3);
    }
}
