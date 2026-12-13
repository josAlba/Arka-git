//! Secciones del panel WIP del Historial (#334, #338).
//!
//! Cada sección tiene un id DOM estable que no depende del idioma y su propio estado de
//! carpetas contraídas (#338): contraer `src/` en «Sin preparar» no la contrae en
//! «Preparados».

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

    /// Posición en [`Self::ALL`]: índice de su estado de carpetas contraídas.
    pub fn index(self) -> usize {
        match self {
            Self::Conflicted => 0,
            Self::Unstaged => 1,
            Self::Untracked => 2,
            Self::Staged => 3,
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

    #[test]
    fn issue_338_each_section_owns_its_collapse_state() {
        let indices: Vec<usize> = WipSection::ALL.iter().map(|s| s.index()).collect();
        assert_eq!(indices, [0, 1, 2, 3]);
        assert!(WipSection::Staged.is_staged() && !WipSection::Unstaged.is_staged());
        assert!(WipSection::Conflicted.is_conflicted() && !WipSection::Untracked.is_conflicted());
    }
}
