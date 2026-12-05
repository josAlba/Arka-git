//! F-13.1: notificaciones de GitHub (hilos no leídos) para el centro de actividad.
//!
//! El adaptador traduce la respuesta de `gh api notifications` a este read model. Aquí solo
//! viven los datos y las validaciones puras; no hay E/S (constitución II).

use crate::shared::{AppResult, fail};

/// Un hilo de notificación tal como se muestra en el centro de GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Identificador del hilo (`notifications/threads/<id>`).
    pub id: String,
    /// Motivo de la notificación (`review_requested`, `mention`, `assign`…).
    pub reason: String,
    pub title: String,
    /// Tipo del sujeto (`PullRequest`, `Issue`, `Release`, `Discussion`, `Commit`…).
    pub item_type: String,
    /// URL web segura (`https://github.com/...`) para abrir el hilo en el navegador.
    pub url: String,
    /// Repositorio `owner/name` al que pertenece el hilo.
    pub repository: String,
    /// `false` si el hilo ya se marcó como leído en GitHub.
    pub unread: bool,
    pub updated_at: String,
}

/// Cuántos hilos siguen sin leer (para el badge de la pestaña).
pub fn unread_count(notifications: &[Notification]) -> usize {
    notifications
        .iter()
        .filter(|notification| notification.unread)
        .count()
}

/// El id de un hilo llega de GitHub y se usa como segmento de una ruta de `gh api`.
/// Se exige no vacío y solo dígitos/guiones para no construir rutas arbitrarias.
pub fn validate_notification_id(id: &str) -> AppResult<&str> {
    let id = id.trim();
    if id.is_empty() {
        return fail(
            "gh.notification-id-required",
            "Falta el identificador de la notificación",
        );
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return fail(
            "gh.invalid-notification-id",
            "El identificador de la notificación no es válido",
        );
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(unread: bool) -> Notification {
        Notification {
            id: "123".into(),
            reason: "mention".into(),
            title: "Arregla el login".into(),
            item_type: "PullRequest".into(),
            url: "https://github.com/o/r/pull/42".into(),
            repository: "o/r".into(),
            unread,
            updated_at: "2026-12-05T10:00:00Z".into(),
        }
    }

    #[test]
    fn f_13_1_cuenta_los_hilos_sin_leer() {
        let list = [sample(true), sample(false), sample(true)];
        assert_eq!(unread_count(&list), 2);
        assert_eq!(unread_count(&[]), 0);
    }

    #[test]
    fn f_13_1_valida_el_id_del_hilo() {
        assert_eq!(validate_notification_id(" 123 ").unwrap(), "123");
        assert_eq!(
            validate_notification_id("  ").unwrap_err().code,
            "gh.notification-id-required"
        );
        assert_eq!(
            validate_notification_id("../user").unwrap_err().code,
            "gh.invalid-notification-id"
        );
    }
}
