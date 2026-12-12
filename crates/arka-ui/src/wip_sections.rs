//! Secciones del panel WIP del Historial (#334).
//!
//! Cada sección tiene un id DOM estable que no depende del idioma.

use crate::i18n::t;

/// Sección del panel de cambios pendientes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WipSection {
    Conflicted,
    Unstaged,
    Untracked,
    Staged,
}

impl WipSection {
    /// Orden en que se pintan.
    pub const ALL: [Self; 4] = [
        Self::Conflicted,
        Self::Unstaged,
        Self::Untracked,
        Self::Staged,
    ];

    /// Título en el idioma activo; reactivo si se lee dentro de un closure de la vista.
    pub fn title(self) -> String {
        match self {
            Self::Conflicted => t("changed_files.conflict_section"),
            Self::Unstaged => t("changed_files.unstaged_section"),
            Self::Untracked => t("changed_files.untracked_section"),
            Self::Staged => t("changed_files.staged_section"),
        }
    }

    /// Id DOM de la sección (prefijo de las filas del árbol); igual en todos los idiomas.
    pub fn dom_id(self) -> &'static str {
        match self {
            Self::Conflicted => "wip-conflicted",
            Self::Unstaged => "wip-unstaged",
            Self::Untracked => "wip-untracked",
            Self::Staged => "wip-staged",
        }
    }

    pub fn is_staged(self) -> bool {
        self == Self::Staged
    }

    pub fn is_conflicted(self) -> bool {
        self == Self::Conflicted
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::Language;

    use super::*;
    use crate::i18n::set_language;

    #[test]
    fn issue_334_titles_follow_the_active_language() {
        set_language(Language::En);
        let english: Vec<String> = WipSection::ALL.iter().map(|s| s.title()).collect();
        assert_eq!(
            english,
            ["Conflicted", "Unstaged", "Untracked", "Staged"].map(String::from)
        );
        set_language(Language::Es);
        let spanish: Vec<String> = WipSection::ALL.iter().map(|s| s.title()).collect();
        assert_eq!(spanish[1], "Sin preparar");
        assert_ne!(english, spanish);
    }

    #[test]
    fn issue_334_dom_ids_do_not_depend_on_the_language() {
        set_language(Language::En);
        let english: Vec<&str> = WipSection::ALL.iter().map(|s| s.dom_id()).collect();
        set_language(Language::Es);
        let spanish: Vec<&str> = WipSection::ALL.iter().map(|s| s.dom_id()).collect();
        assert_eq!(english, spanish);
    }
}
