//! F-03 / F-04: lógica pura del modal de revisión a pantalla completa (sin DOM).

use std::collections::HashSet;

use arka_contract::{FileChangeDto, StatusDto};

use crate::file_stage::{StageKey, stage_key};

/// Qué se revisa en el modal abierto desde un commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewTab {
    /// Archivos del commit elegido en el Historial.
    #[default]
    Commit,
    /// Cambios sin commit: preparar, descartar y hacer commit.
    Pending,
}

/// Acción de una tecla dentro del modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewKey {
    Close,
    /// `Esc` en un campo: sale del campo sin cerrar (no se pierde el mensaje del commit).
    LeaveField,
    Previous,
    Next,
    ToggleMode,
    ToggleViewed,
}

/// Tecla → acción. Los atajos de archivo solo existen en la vista del commit.
pub fn review_key(key: &str, tab: ReviewTab, in_field: bool, modifier: bool) -> Option<ReviewKey> {
    if modifier {
        return None;
    }
    if key == "Escape" {
        return Some(if in_field {
            ReviewKey::LeaveField
        } else {
            ReviewKey::Close
        });
    }
    if in_field || tab == ReviewTab::Pending {
        return None;
    }
    if key.eq_ignore_ascii_case("v") {
        return Some(ReviewKey::ToggleViewed);
    }
    match stage_key(key)? {
        StageKey::Close => Some(ReviewKey::Close),
        StageKey::Previous => Some(ReviewKey::Previous),
        StageKey::Next => Some(ReviewKey::Next),
        StageKey::ToggleMode => Some(ReviewKey::ToggleMode),
    }
}

/// Siguiente archivo sin ver después de `current`; al llegar al final sigue por el principio.
pub fn next_unviewed(files: &[String], current: &str, viewed: &HashSet<String>) -> Option<String> {
    let start = files.iter().position(|f| f == current).map_or(0, |i| i + 1);
    files[start..]
        .iter()
        .chain(&files[..start])
        .find(|f| f.as_str() != current && !viewed.contains(*f))
        .cloned()
}

/// Archivos vistos de los que tiene el commit.
pub fn viewed_count(files: &[String], viewed: &HashSet<String>) -> usize {
    files.iter().filter(|f| viewed.contains(*f)).count()
}

/// Total de cambios pendientes, tal como los cuenta la lista de Cambios.
pub fn pending_count(status: &StatusDto) -> usize {
    status.conflicted.len() + status.unstaged.len() + status.staged.len()
}

/// Archivo pendiente que se muestra (ruta, preparado): el actual si sigue en su lista y, si no,
/// el primero que queda (conflictos, sin preparar, preparados).
pub fn pending_selection(
    status: &StatusDto,
    current: Option<&(String, bool)>,
) -> Option<(String, bool)> {
    let has = |files: &[FileChangeDto], path: &str| files.iter().any(|f| f.path == path);
    if let Some((path, staged)) = current {
        let listed = if *staged {
            has(&status.staged, path)
        } else {
            has(&status.unstaged, path) || has(&status.conflicted, path)
        };
        if listed {
            return current.cloned();
        }
    }
    let first = |files: &[FileChangeDto], staged| files.first().map(|f| (f.path.clone(), staged));
    first(&status.conflicted, false)
        .or_else(|| first(&status.unstaged, false))
        .or_else(|| first(&status.staged, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::FileState;

    fn files() -> Vec<String> {
        ["a.rs", "b.rs", "c.rs"].map(String::from).to_vec()
    }

    fn set(paths: &[&str]) -> HashSet<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    fn changes(paths: &[&str]) -> Vec<FileChangeDto> {
        paths
            .iter()
            .map(|p| FileChangeDto {
                path: p.to_string(),
                original_path: None,
                index: FileState::Modified,
                worktree: FileState::Modified,
            })
            .collect()
    }

    fn status(conflicted: &[&str], unstaged: &[&str], staged: &[&str]) -> StatusDto {
        StatusDto {
            branch: None,
            detached: false,
            head: None,
            upstream: None,
            ahead: 0,
            behind: 0,
            staged: changes(staged),
            unstaged: changes(unstaged),
            conflicted: changes(conflicted),
            operation: None,
            can_commit: false,
            submodules: Vec::new(),
        }
    }

    #[test]
    fn f03_review_keys_in_the_commit_tab() {
        let key = |k| review_key(k, ReviewTab::Commit, false, false);
        assert_eq!(key("Escape"), Some(ReviewKey::Close));
        assert_eq!(key("["), Some(ReviewKey::Previous));
        assert_eq!(key("]"), Some(ReviewKey::Next));
        assert_eq!(key("s"), Some(ReviewKey::ToggleMode));
        assert_eq!(key("v"), Some(ReviewKey::ToggleViewed));
        assert_eq!(key("V"), Some(ReviewKey::ToggleViewed));
        assert_eq!(key("ArrowDown"), None);
    }

    #[test]
    fn f04_review_escape_in_a_field_does_not_close() {
        for tab in [ReviewTab::Commit, ReviewTab::Pending] {
            assert_eq!(
                review_key("Escape", tab, true, false),
                Some(ReviewKey::LeaveField)
            );
            assert_eq!(review_key("v", tab, true, false), None);
        }
    }

    #[test]
    fn f04_review_file_keys_are_off_in_pending_and_with_modifiers() {
        assert_eq!(review_key("]", ReviewTab::Pending, false, false), None);
        assert_eq!(
            review_key("Escape", ReviewTab::Pending, false, false),
            Some(ReviewKey::Close)
        );
        assert_eq!(review_key("v", ReviewTab::Commit, false, true), None);
    }

    #[test]
    fn f03_next_unviewed_skips_viewed_and_wraps() {
        assert_eq!(
            next_unviewed(&files(), "a.rs", &set(&["a.rs", "b.rs"])).as_deref(),
            Some("c.rs")
        );
        assert_eq!(
            next_unviewed(&files(), "c.rs", &set(&["c.rs"])).as_deref(),
            Some("a.rs")
        );
        assert_eq!(
            next_unviewed(&files(), "b.rs", &set(&["a.rs", "b.rs", "c.rs"])),
            None
        );
        assert_eq!(next_unviewed(&[], "a.rs", &set(&[])), None);
    }

    #[test]
    fn f03_viewed_count_ignores_foreign_paths() {
        assert_eq!(viewed_count(&files(), &set(&["a.rs", "z.rs"])), 1);
    }

    #[test]
    fn f04_pending_selection_keeps_a_listed_file() {
        let s = status(&[], &["a.rs", "b.rs"], &["b.rs"]);
        for current in [("b.rs".to_string(), false), ("b.rs".to_string(), true)] {
            assert_eq!(pending_selection(&s, Some(&current)), Some(current));
        }
    }

    #[test]
    fn f04_pending_selection_moves_on_when_the_file_is_staged() {
        let current = ("a.rs".to_string(), false);
        assert_eq!(
            pending_selection(&status(&[], &["b.rs"], &["a.rs"]), Some(&current)),
            Some(("b.rs".into(), false))
        );
        assert_eq!(
            pending_selection(&status(&[], &[], &["a.rs"]), Some(&current)),
            Some(("a.rs".into(), true))
        );
        assert_eq!(
            pending_selection(&status(&[], &[], &[]), Some(&current)),
            None
        );
    }

    #[test]
    fn f04_pending_selection_starts_with_conflicts() {
        let s = status(&["x.rs"], &["a.rs"], &["b.rs"]);
        assert_eq!(pending_selection(&s, None), Some(("x.rs".into(), false)));
        assert_eq!(pending_count(&s), 3);
    }
}
