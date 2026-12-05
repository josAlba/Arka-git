//! Integración con GitHub mediante `gh` (F-13, ADR-0005).

pub mod cli;
pub mod parser;

pub use cli::{GhCli, map_gh_error};
