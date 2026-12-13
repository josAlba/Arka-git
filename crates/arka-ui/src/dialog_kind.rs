//! #363: variantes del componente `Dialog` (info, confirmación y peligro).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DialogKind {
    /// Diálogo neutro (por defecto): sin icono salvo que se pida uno.
    #[default]
    Plain,
    Info,
    Confirm,
    /// Acción destructiva: acento rojo y el foco inicial va a «Cancelar» (`.dialog-cancel`).
    Danger,
}

impl DialogKind {
    pub const fn class(self) -> &'static str {
        match self {
            DialogKind::Plain => "dialog",
            DialogKind::Info => "dialog dialog-info",
            DialogKind::Confirm => "dialog dialog-confirm",
            DialogKind::Danger => "dialog dialog-danger",
        }
    }

    /// Icono de la cabecera por defecto.
    pub const fn icon(self) -> Option<&'static str> {
        match self {
            DialogKind::Plain => None,
            DialogKind::Info => Some("lightbulb"),
            DialogKind::Confirm => Some("check"),
            DialogKind::Danger => Some("warn"),
        }
    }

    /// Selector del elemento que recibe el foco al abrir (`None` = el primero enfocable).
    pub const fn initial_focus(self) -> Option<&'static str> {
        match self {
            DialogKind::Danger => Some(".dialog-cancel"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i363_plain_keeps_the_smoke_class() {
        assert_eq!(DialogKind::default().class(), "dialog");
        for kind in [DialogKind::Info, DialogKind::Confirm, DialogKind::Danger] {
            assert!(kind.class().starts_with("dialog "), "{kind:?}");
            assert!(kind.icon().is_some(), "{kind:?}");
        }
    }

    #[test]
    fn i363_danger_focuses_cancel_first() {
        assert_eq!(DialogKind::Danger.initial_focus(), Some(".dialog-cancel"));
        assert_eq!(DialogKind::Confirm.initial_focus(), None);
    }

    #[test]
    fn i363_variant_styles_exist_in_both_themes() {
        let css = include_str!("../styles.css");
        for class in [
            "dialog-info",
            "dialog-confirm",
            "dialog-danger",
            "dialog-x",
            "dialog-head-icon",
        ] {
            assert!(
                css.contains(&format!(".{class}")),
                "falta .{class} en styles.css"
            );
        }
        assert!(
            css.contains("backdrop-filter"),
            "el fondo del diálogo se desenfoca"
        );
    }
}
