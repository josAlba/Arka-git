//! Agregado de lectura `WorkingTreeStatus` (F-04.1, F-04.5).

use arka_contract::{FileChangeDto, FileState};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkingTreeStatus {
    files: Vec<FileChangeDto>,
}

fn is_conflict(f: &FileChangeDto) -> bool {
    f.index == FileState::Conflicted || f.worktree == FileState::Conflicted
}

impl WorkingTreeStatus {
    pub fn new(files: Vec<FileChangeDto>) -> Self {
        Self { files }
    }

    pub fn files(&self) -> &[FileChangeDto] {
        &self.files
    }

    fn select(&self, keep: impl Fn(&FileChangeDto) -> bool) -> Vec<FileChangeDto> {
        self.files.iter().filter(|f| keep(f)).cloned().collect()
    }

    pub fn conflicted(&self) -> Vec<FileChangeDto> {
        self.select(is_conflict)
    }

    pub fn staged(&self) -> Vec<FileChangeDto> {
        self.select(|f| {
            !is_conflict(f)
                && !matches!(
                    f.index,
                    FileState::Unmodified | FileState::Untracked | FileState::Ignored
                )
        })
    }

    pub fn unstaged(&self) -> Vec<FileChangeDto> {
        self.select(|f| {
            !is_conflict(f) && !matches!(f.worktree, FileState::Unmodified | FileState::Ignored)
        })
    }

    pub fn is_clean(&self) -> bool {
        self.files.is_empty()
    }

    /// ¿`git stash push` guardaría algo con esta configuración? (F-06, #92)
    ///
    /// Los archivos sin seguimiento solo cuentan cuando se piden con `include_untracked`;
    /// los ignorados nunca se guardan. Los conflictos cuentan como cambios (git decidirá).
    pub fn has_stashable_changes(&self, include_untracked: bool) -> bool {
        let tracked_change = |s: FileState| {
            !matches!(
                s,
                FileState::Unmodified | FileState::Untracked | FileState::Ignored
            )
        };
        self.files.iter().any(|f| {
            is_conflict(f)
                || tracked_change(f.index)
                || tracked_change(f.worktree)
                || (include_untracked
                    && (f.index == FileState::Untracked || f.worktree == FileState::Untracked))
        })
    }

    pub fn has_conflicts(&self) -> bool {
        self.files.iter().any(is_conflict)
    }

    pub fn can_commit(&self, amend: bool) -> bool {
        !self.has_conflicts() && (amend || !self.staged().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FileState::*;

    fn f(path: &str, index: FileState, worktree: FileState) -> FileChangeDto {
        FileChangeDto {
            path: path.into(),
            original_path: None,
            index,
            worktree,
        }
    }

    fn status() -> WorkingTreeStatus {
        WorkingTreeStatus::new(vec![
            f("a.ts", Modified, Unmodified),
            f("b.ts", Unmodified, Modified),
            f("c.ts", Added, Modified),
            f("d.ts", Untracked, Untracked),
            f("e.ts", Conflicted, Conflicted),
        ])
    }

    fn paths(v: Vec<FileChangeDto>) -> Vec<String> {
        v.into_iter().map(|x| x.path).collect()
    }

    #[test]
    fn f_04_1_separa_staged_y_unstaged() {
        assert_eq!(paths(status().staged()), ["a.ts", "c.ts"]);
        assert_eq!(paths(status().unstaged()), ["b.ts", "c.ts", "d.ts"]);
    }

    #[test]
    fn f_04_1_detecta_conflictos() {
        assert_eq!(paths(status().conflicted()), ["e.ts"]);
    }

    #[test]
    fn f_04_1_is_clean_solo_si_no_hay_cambios() {
        assert!(!status().is_clean());
        assert!(WorkingTreeStatus::new(vec![]).is_clean());
    }

    #[test]
    fn f_06_solo_hay_stash_si_git_guardaria_algo() {
        let clean = WorkingTreeStatus::new(vec![]);
        assert!(!clean.has_stashable_changes(false));
        assert!(!clean.has_stashable_changes(true));

        let staged = WorkingTreeStatus::new(vec![f("a", Added, Unmodified)]);
        assert!(staged.has_stashable_changes(false));

        let modified = WorkingTreeStatus::new(vec![f("b", Unmodified, Modified)]);
        assert!(modified.has_stashable_changes(false));

        let untracked = WorkingTreeStatus::new(vec![f("c", Untracked, Untracked)]);
        assert!(!untracked.has_stashable_changes(false));
        assert!(untracked.has_stashable_changes(true));

        let ignored = WorkingTreeStatus::new(vec![f("d", Ignored, Ignored)]);
        assert!(!ignored.has_stashable_changes(true));
    }

    #[test]
    fn f_04_5_can_commit_exige_staged_o_amend_y_ningun_conflicto() {
        assert!(!status().can_commit(false));
        assert!(WorkingTreeStatus::new(vec![f("a", Modified, Unmodified)]).can_commit(false));
        assert!(!WorkingTreeStatus::new(vec![]).can_commit(false));
        assert!(WorkingTreeStatus::new(vec![]).can_commit(true));
    }
}
