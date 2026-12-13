//! #361: punto de estado de una pestaña de repositorio.

use arka_contract::StatusDto;

/// Estado que resume la pestaña, de mayor a menor prioridad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabDot {
    /// Conflictos u operación a medias (merge, rebase, cherry-pick…).
    Attention,
    /// Hay commits para traer (último fetch conocido).
    Behind(u32),
    /// Hay commits por publicar.
    Ahead(u32),
    /// Cambios sin commit.
    Dirty,
    /// Limpio y al día.
    Clean,
}

impl TabDot {
    /// Clase CSS del punto (`tab-dot <clase>`).
    pub const fn class(self) -> &'static str {
        match self {
            TabDot::Attention => "tab-dot attention",
            TabDot::Behind(_) => "tab-dot behind",
            TabDot::Ahead(_) => "tab-dot ahead",
            TabDot::Dirty => "tab-dot dirty",
            TabDot::Clean => "tab-dot clean",
        }
    }
}

pub fn tab_dot(status: &StatusDto) -> TabDot {
    if !status.conflicted.is_empty() || status.operation.is_some() {
        TabDot::Attention
    } else if status.behind > 0 {
        TabDot::Behind(status.behind)
    } else if status.ahead > 0 {
        TabDot::Ahead(status.ahead)
    } else if !status.staged.is_empty() || !status.unstaged.is_empty() {
        TabDot::Dirty
    } else {
        TabDot::Clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{FileChangeDto, FileState, RepoOperation};

    fn status() -> StatusDto {
        StatusDto {
            branch: Some("main".into()),
            detached: false,
            head: Some("abc".into()),
            upstream: Some("origin/main".into()),
            ahead: 0,
            behind: 0,
            staged: Vec::new(),
            unstaged: Vec::new(),
            conflicted: Vec::new(),
            operation: None,
            can_commit: false,
            submodules: Vec::new(),
        }
    }

    fn change() -> FileChangeDto {
        FileChangeDto {
            path: "a".into(),
            original_path: None,
            index: FileState::Modified,
            worktree: FileState::Unmodified,
        }
    }

    #[test]
    fn i361_clean_and_up_to_date() {
        assert_eq!(tab_dot(&status()), TabDot::Clean);
    }

    #[test]
    fn i361_behind_wins_over_ahead_and_changes() {
        let mut s = status();
        s.behind = 3;
        s.ahead = 2;
        s.unstaged = vec![change()];
        assert_eq!(tab_dot(&s), TabDot::Behind(3));
    }

    #[test]
    fn i361_ahead_then_dirty() {
        let mut s = status();
        s.ahead = 2;
        assert_eq!(tab_dot(&s), TabDot::Ahead(2));
        let mut s = status();
        s.staged = vec![change()];
        assert_eq!(tab_dot(&s), TabDot::Dirty);
    }

    #[test]
    fn i361_conflicts_or_operation_need_attention_first() {
        let mut s = status();
        s.behind = 5;
        s.conflicted = vec![change()];
        assert_eq!(tab_dot(&s), TabDot::Attention);
        let mut s = status();
        s.operation = Some(RepoOperation::Rebase);
        assert_eq!(tab_dot(&s), TabDot::Attention);
    }
}
