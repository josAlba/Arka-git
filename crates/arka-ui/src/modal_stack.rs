//! NFR-5: orden de los diálogos modales abiertos (lógica pura).
//!
//! Cada diálogo escucha el teclado de toda la ventana. Con uno encima de otro solo debe responder el
//! de arriba: si no, un `Escape` los cierra todos y `Tab` se atrapa en el de abajo.

use crate::shortcuts::ShortcutAction;

/// Diálogos abiertos, del primero al último.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ModalStack {
    open: Vec<u32>,
    last: u32,
}

impl ModalStack {
    pub const fn new() -> Self {
        Self {
            open: Vec::new(),
            last: 0,
        }
    }

    /// Apila un diálogo y devuelve su identificador.
    pub fn push(&mut self) -> u32 {
        self.last += 1;
        self.open.push(self.last);
        self.last
    }

    /// Lo quita esté donde esté: no siempre se cierran en orden.
    pub fn remove(&mut self, id: u32) {
        self.open.retain(|open| *open != id);
    }

    pub fn is_top(&self, id: u32) -> bool {
        self.open.last() == Some(&id)
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
}

/// F-53: atajos globales que siguen activos con un modal abierto. Actuarían sobre la vista de detrás,
/// que no se puede ver ni tocar (p. ej. publicar mientras se confirma otra cosa). Salir funciona
/// siempre; la ayuda de atajos (`help_open`) es un modal que se cierra con su propio atajo y desde
/// el que se puede pasar a la paleta.
pub fn allowed_over_modal(action: ShortcutAction, help_open: bool) -> bool {
    match action {
        ShortcutAction::Quit => true,
        ShortcutAction::Help | ShortcutAction::Palette => help_open,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_54_solo_responde_el_dialogo_de_arriba() {
        let mut stack = ModalStack::new();
        let wizard = stack.push();
        let confirm = stack.push();
        assert!(!stack.is_top(wizard));
        assert!(stack.is_top(confirm));
        stack.remove(confirm);
        assert!(stack.is_top(wizard));
        stack.remove(wizard);
        assert!(stack.is_empty());
    }

    #[test]
    fn f_54_cerrar_el_de_abajo_no_afecta_al_de_arriba() {
        let mut stack = ModalStack::new();
        let below = stack.push();
        let above = stack.push();
        stack.remove(below);
        assert!(stack.is_top(above));
        assert!(!stack.is_top(below));
    }

    #[test]
    fn f_53_con_un_modal_abierto_no_se_publica_ni_se_cambia_de_vista() {
        for action in [
            ShortcutAction::Push,
            ShortcutAction::Pull,
            ShortcutAction::Fetch,
            ShortcutAction::ViewChanges,
            ShortcutAction::GraphFocus,
            ShortcutAction::Settings,
            ShortcutAction::Palette,
            ShortcutAction::Help,
        ] {
            assert!(!allowed_over_modal(action, false), "{action:?}");
        }
        assert!(allowed_over_modal(ShortcutAction::Quit, false));
    }

    #[test]
    fn f_53_la_ayuda_se_cierra_con_su_atajo() {
        assert!(allowed_over_modal(ShortcutAction::Help, true));
        assert!(allowed_over_modal(ShortcutAction::Palette, true));
        assert!(!allowed_over_modal(ShortcutAction::Push, true));
    }
}
