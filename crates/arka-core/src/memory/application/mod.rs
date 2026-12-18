pub mod commit_review;
pub mod external_publish;
#[cfg(any(test, feature = "testing"))]
pub mod fakes;
pub mod handlers;
pub mod null;
pub mod ports;

/// Presentación de la memoria para otros contextos (p. ej. el chat de `assistant`), que no deben
/// depender del dominio de `memory`.
pub use crate::memory::domain::context::{
    ContextRequest, render_bundle_for_chat, render_readme, render_repo_overview,
};
pub use handlers::*;
pub use ports::*;
