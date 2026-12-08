//! F-18: reglas puras del panel de terminal integrado.

/// Al desplegar el panel dentro de un repositorio se abre una terminal en el worktree
/// activo si todavía no tiene ninguna, para no obligar a pulsar «+» cada vez.
///
/// Solo cuenta la transición cerrado → abierto: si el usuario cierra todas las pestañas
/// con el panel abierto, no se le abre otra por sorpresa. Tampoco cuando ya hay una
/// petición en curso (abrir desde la sub-pestaña del worktree), que crea la suya.
pub fn should_autostart(
    was_open: bool,
    is_open: bool,
    visible_tabs: usize,
    pending_request: bool,
) -> bool {
    !was_open && is_open && visible_tabs == 0 && !pending_request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abre_una_terminal_al_desplegar_el_panel_vacio() {
        assert!(should_autostart(false, true, 0, false));
    }

    #[test]
    fn no_abre_otra_si_el_worktree_ya_tiene_terminales() {
        assert!(!should_autostart(false, true, 1, false));
    }

    #[test]
    fn no_abre_nada_al_cerrar_ni_con_el_panel_ya_abierto() {
        assert!(!should_autostart(true, false, 0, false));
        // El usuario cerró la última pestaña con el panel abierto.
        assert!(!should_autostart(true, true, 0, false));
        assert!(!should_autostart(false, false, 0, false));
    }

    #[test]
    fn respeta_la_peticion_lanzada_desde_el_worktree() {
        assert!(!should_autostart(false, true, 0, true));
    }
}
