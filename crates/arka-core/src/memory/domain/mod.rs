pub mod commit_review;
pub mod context;
pub mod decisions;
pub mod eval;
pub mod evolution;
pub mod external_note;
pub mod module_map;
/// Re-export del shared kernel (`shared::ai::redaction`) para no romper las rutas existentes.
pub use crate::shared::ai::redaction;
pub mod repo_map;
pub mod rust;
pub mod types;
