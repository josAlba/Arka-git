//! Puerto de la auditoría de comandos (F-15).

use crate::audit::domain::{AuditEntry, AuditFilter, CommandAuditEvent};

/// Almacén de las ejecuciones de `git` y `gh` que hace Arka.
///
/// La implementación real es un búfer circular en memoria; los handlers solo ven este contrato.
pub trait AuditTrail: Send + Sync {
    /// Añade una ejecución. Debe ser barato y no bloquear: se llama tras terminar el proceso.
    fn record(&self, event: CommandAuditEvent);
    /// Entradas que cumplen el filtro, de más reciente a más antigua.
    fn list(&self, filter: &AuditFilter) -> Vec<AuditEntry>;
    /// Vacía el registro (los ids siguen siendo monótonos).
    fn clear(&self);
}
