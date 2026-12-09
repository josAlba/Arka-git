//! F-33: actualizaciones de la aplicación (#56).
//!
//! El dominio decide si el updater está configurado, compara versiones y resume el progreso;
//! la descarga, la verificación de la firma y la instalación las hace el adaptador de `src-tauri`
//! (`tauri-plugin-updater`). Sin E/S.

pub mod application;
pub mod domain;
