//! Casos de uso de `system`.

#[cfg(test)]
pub mod fakes;
pub mod handlers;
pub mod ports;
pub mod third_party;

pub use handlers::*;
pub use third_party::*;
