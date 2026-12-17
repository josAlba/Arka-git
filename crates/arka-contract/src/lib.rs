//! Contrato IPC de Arka Git (ADR-0003, ADR-0008).
//!
//! Único crate que comparten la interfaz (WASM) y el backend. Solo contiene datos serializables:
//! cada mensaje CQRS es un `struct` que implementa [`Message`] con su `TYPE` estable y su `Output`.
//!
//! Los mensajes y DTOs viven en un módulo por contexto (el prefijo de su `TYPE`); todos se
//! re-exportan aquí, así que la API pública es plana: `arka_contract::VcStatus`.

// `kernel` va primero: define la macro `message!` que usan el resto de módulos.
#[macro_use]
mod kernel;

mod assistant;
mod audit;
mod commit_review;
mod engram;
mod forge;
mod git_config;
mod github;
mod identity;
mod improvements;
mod insights;
mod mcp;
mod memory;
mod review;
mod settings;
mod shell;
mod ssh;
mod ssh_keys;
mod system;
mod updates;
mod vc;
mod workspace;

pub use assistant::*;
pub use audit::*;
pub use commit_review::*;
pub use engram::*;
pub use forge::*;
pub use git_config::*;
pub use github::*;
pub use identity::*;
pub use improvements::*;
pub use insights::*;
pub use kernel::*;
pub use mcp::*;
pub use memory::*;
pub use review::*;
pub use settings::*;
pub use shell::*;
pub use ssh::*;
pub use ssh_keys::*;
pub use system::*;
pub use updates::*;
pub use vc::*;
pub use workspace::*;

#[cfg(test)]
mod tests;
