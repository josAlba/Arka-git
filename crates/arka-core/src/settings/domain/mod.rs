//! Dominio de `settings`: aplicación validada de cambios parciales (F-14) y configuración de git
//! (F-39).

pub mod app_settings;
/// F-42: qué pasa al cerrar la ventana o pedir salir.
pub mod close_policy;
pub mod git_config;

pub use app_settings::apply_patch;
pub use close_policy::{CloseContext, CloseDecision, CloseTrigger, decide_close, starts_hidden};
