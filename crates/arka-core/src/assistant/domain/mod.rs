//! Dominio de `assistant`: catálogo de proveedores, preferencias y construcción de prompts (F-12, ADR-0004).

pub mod agent_protocol;
pub mod ai_provider;
pub mod ai_settings;
pub mod findings;
pub mod history;
pub mod prompt_builder;
pub mod prompts;

pub use agent_protocol::{AgentAction, agent_final_text, parse_agent_action};
pub use ai_provider::{AiProviderConfig, AiProviderInfo, provider_info, providers};
pub use ai_settings::AiSettingsState;
pub use findings::{FINDINGS_FENCE, extract_findings};
pub use history::{ChatHistoryState, SavedConversation, normalize_title, title_from_messages};
pub use prompt_builder::{
    Attachment, CommitPrompt, CondensedDiff, ConflictPrompt, MEMORY_ATTACHMENT_LABEL, Prompt,
    PromptBuilder, PromptMessage, PromptMessages, attachment_block, condense_diff, estimate_tokens,
    parse_commit_suggestion, parse_conflict_suggestion, parse_pull_request,
};
pub use prompts::{
    BUILTIN_REVIEW_DIFF, BUILTIN_SUMMARY, BUILTIN_WRITE_TESTS, PromptLibrary, SavedPrompt,
    TEMPLATE_VARIABLES, is_builtin, render_template, validate_prompt,
};
