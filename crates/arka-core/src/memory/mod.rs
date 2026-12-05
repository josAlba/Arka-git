//! F-21: índice de contexto del repositorio para asistentes (MCP).
//!
//! Dominio puro (extracción, redacción, repo map, bundle) y aplicación por puertos. El SQLite,
//! Git, el vigía de archivos y el servidor MCP viven en `arka-infra`.

pub mod application;
pub mod domain;
