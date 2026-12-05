//! Dominio de `assistant`: catálogo de proveedores, preferencias y construcción de prompts (F-12, ADR-0004).

pub mod ai_provider;
pub mod ai_settings;
pub mod prompt_builder;

pub use ai_provider::{AiProviderConfig, AiProviderInfo, provider_info, providers};
pub use ai_settings::AiSettingsState;
pub use prompt_builder::{
    Attachment, CondensedDiff, ConflictPrompt, Prompt, PromptBuilder, PromptMessage, condense_diff,
    parse_commit_suggestion, parse_conflict_suggestion,
};
