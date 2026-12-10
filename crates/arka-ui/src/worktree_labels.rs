//! F-16 (#281): textos del selector de worktrees y de la barra lateral (lógica pura, testeable en nativo).

use crate::i18n::{t, tp};

/// Nombre visible de un worktree: su rama o «HEAD desacoplado».
pub fn branch_label(branch: Option<&str>) -> String {
    match branch {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => t("repo.branch_detached"),
    }
}

/// Texto de la insignia de cambios sin commit: el número (con tope «99+»), o `None` si no hay cambios.
pub fn dirty_badge(n: u32) -> Option<String> {
    match n {
        0 => None,
        1..=99 => Some(n.to_string()),
        _ => Some("99+".to_string()),
    }
}

/// Nombre accesible del recuento de cambios («1 cambio sin commit», «3 cambios sin commit»).
pub fn dirty_title(n: u32) -> String {
    tp(
        "worktrees.dirty_count_one",
        "worktrees.dirty_count_many",
        n as usize,
    )
}

/// Nombre accesible del botón de bloqueo según el estado actual del worktree.
pub fn lock_action_label(locked: bool) -> String {
    if locked {
        t("worktrees.unlock_title")
    } else {
        t("worktrees.lock_title")
    }
}

/// Texto solo para lectores de pantalla que sigue a la rama en el botón del selector (#281).
/// El nombre accesible empieza por el texto visible (WCAG 2.5.3, regla axe `label-content-name-mismatch`).
pub fn switch_name_suffix(count: usize) -> String {
    tp(
        "worktrees.switch_sr_one",
        "worktrees.switch_sr_many",
        count.max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_rama_se_muestra_tal_cual() {
        assert_eq!(branch_label(Some("feature/login")), "feature/login");
    }

    #[test]
    fn sin_rama_se_muestra_head_desacoplado_traducido() {
        assert_eq!(branch_label(None), "HEAD desacoplado");
        assert_eq!(branch_label(Some("")), "HEAD desacoplado");
    }

    #[test]
    fn sin_cambios_no_hay_insignia() {
        assert_eq!(dirty_badge(0), None);
    }

    #[test]
    fn la_insignia_muestra_el_numero_de_cambios() {
        assert_eq!(dirty_badge(1).as_deref(), Some("1"));
        assert_eq!(dirty_badge(42).as_deref(), Some("42"));
        assert_eq!(dirty_badge(99).as_deref(), Some("99"));
        assert_eq!(dirty_badge(100).as_deref(), Some("99+"));
    }

    #[test]
    fn el_titulo_del_recuento_concuerda_en_numero() {
        assert_eq!(dirty_title(1), "1 cambio sin commit");
        assert_eq!(dirty_title(3), "3 cambios sin commit");
    }

    #[test]
    fn el_boton_de_bloqueo_nombra_la_accion_contraria_al_estado() {
        assert_eq!(lock_action_label(false), "Bloquear worktree");
        assert_eq!(lock_action_label(true), "Desbloquear worktree");
    }

    #[test]
    fn el_selector_anade_tras_la_rama_que_es_el_worktree_activo() {
        assert_eq!(switch_name_suffix(0), ", worktree activo");
        assert_eq!(switch_name_suffix(1), ", worktree activo");
        assert_eq!(switch_name_suffix(3), ", worktree activo de 3");
    }
}
