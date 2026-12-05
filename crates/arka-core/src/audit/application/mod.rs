//! Casos de uso y puerto de auditoría.

#[cfg(test)]
pub mod fakes;
pub mod handlers;
pub mod ports;

pub use handlers::{AuditLogQueryHandler, ClearAuditLogHandler};
pub use ports::AuditTrail;
