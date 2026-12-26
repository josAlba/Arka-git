//! #365: visor de archivos en el área central del Historial (en vez de un modal).

/// Presentación del diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiffMode {
    /// Una columna con numeración vieja/nueva.
    #[default]
    Unified,
    /// Antiguo a la izquierda, nuevo a la derecha.
    Split,
}

impl DiffMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Unified => Self::Split,
            Self::Split => Self::Unified,
        }
    }
}

/// Archivo vecino de `current` en `files` (`step` = -1 anterior, +1 siguiente). Sin vuelta:
/// en los extremos no hay vecino.
pub fn adjacent_file(files: &[String], current: &str, step: isize) -> Option<String> {
    let at = files.iter().position(|f| f == current)?;
    let next = at.checked_add_signed(step)?;
    files.get(next).cloned()
}

/// Tecla del visor → acción. Solo teclas sin modificadores que no chocan con el scroll del diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageKey {
    Close,
    Previous,
    Next,
    ToggleMode,
}

pub fn stage_key(key: &str) -> Option<StageKey> {
    match key {
        "Escape" => Some(StageKey::Close),
        "[" => Some(StageKey::Previous),
        "]" => Some(StageKey::Next),
        "s" | "S" => Some(StageKey::ToggleMode),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<String> {
        ["a.rs", "b.rs", "c.rs"].map(String::from).to_vec()
    }

    #[test]
    fn i365_next_and_previous_file() {
        assert_eq!(adjacent_file(&files(), "b.rs", 1).as_deref(), Some("c.rs"));
        assert_eq!(adjacent_file(&files(), "b.rs", -1).as_deref(), Some("a.rs"));
    }

    #[test]
    fn i365_no_wrap_at_the_edges() {
        assert_eq!(adjacent_file(&files(), "c.rs", 1), None);
        assert_eq!(adjacent_file(&files(), "a.rs", -1), None);
    }

    #[test]
    fn i365_unknown_file_has_no_neighbour() {
        assert_eq!(adjacent_file(&files(), "z.rs", 1), None);
        assert_eq!(adjacent_file(&[], "a.rs", 1), None);
    }

    #[test]
    fn i365_keys() {
        assert_eq!(stage_key("Escape"), Some(StageKey::Close));
        assert_eq!(stage_key("["), Some(StageKey::Previous));
        assert_eq!(stage_key("]"), Some(StageKey::Next));
        assert_eq!(stage_key("s"), Some(StageKey::ToggleMode));
        assert_eq!(stage_key("ArrowDown"), None);
    }

    #[test]
    fn i365_unified_is_the_default() {
        assert_eq!(DiffMode::default(), DiffMode::Unified);
        assert_eq!(DiffMode::Unified.toggled(), DiffMode::Split);
        assert_eq!(DiffMode::Split.toggled(), DiffMode::Unified);
    }
}
