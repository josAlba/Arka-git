//! Shared kernel de IA (auditoría #414): tipos que comparten `assistant`, `memory` y `review` sin que
//! un contexto dependa del dominio de otro.

pub mod prompt;
pub mod redaction;

pub use prompt::{Prompt, PromptMessage, estimate_tokens};
pub use redaction::{REDACTED, Redaction, SecretsPolicy};
