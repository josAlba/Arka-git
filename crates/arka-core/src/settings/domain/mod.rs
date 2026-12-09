//! Dominio de `settings`: aplicación validada de cambios parciales (F-14) y configuración de git
//! (F-39).

pub mod app_settings;
pub mod git_config;

pub use app_settings::apply_patch;
