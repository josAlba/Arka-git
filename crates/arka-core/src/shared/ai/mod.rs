//! Shared kernel de IA (auditoría #414): tipos que comparten `assistant`, `memory` y `review` sin que
//! un contexto dependa del dominio de otro.

pub mod completion;
pub mod diff;
pub mod prompt;
pub mod redaction;

pub use completion::{AiCompletionPort, Completed, CompletionRequest, ReasoningEffort};
pub use diff::{DiffBlock, clip_lines, drop_denied, split_diff};
pub use prompt::{Prompt, PromptMessage, PromptMessages, estimate_tokens};
pub use redaction::{REDACTED, Redaction, SecretsPolicy};
