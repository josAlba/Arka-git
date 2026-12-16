//! Memoria de agentes con Engram (F-44).
//!
//! Arka no guarda esta memoria: la consulta en el servicio local de Engram a través del puerto
//! [`application::ports::EngramGateway`], que implementa `arka-infra` por HTTP. Sin Engram, las
//! consultas devuelven un estado «no instalado» en vez de fallar el resto de la aplicación.

pub mod application;
pub mod domain;
