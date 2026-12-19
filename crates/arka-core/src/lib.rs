//! Núcleo de Arka Git: dominio y aplicación (docs/sdd/03, ADR-0008).
//!
//! Reglas (constitución III–V): este crate no hace E/S. No usa `std::fs`, `std::process`, `std::net`
//! ni runtimes asíncronos; toda interacción con el exterior pasa por los puertos de cada contexto.

pub mod shared;

pub mod agent_memory;
pub mod assistant;
pub mod audit;
pub mod github;
pub mod identity;
pub mod insights;
pub mod integrations;
pub mod memory;
pub mod review;
pub mod settings;
pub mod ssh;
pub mod system;
pub mod updates;
pub mod version_control;
pub mod workspace;

#[cfg(test)]
mod wiring_tests;
