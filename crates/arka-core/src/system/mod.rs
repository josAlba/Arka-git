//! Sistema: unidades y puntos de montaje (F-16.7) y software de terceros (F-43).
//!
//! Las sondas viven en `arka-infra`; el dominio solo conoce nombres, bytes y el catálogo de
//! herramientas, sin E/S.

pub mod application;
pub mod domain;
