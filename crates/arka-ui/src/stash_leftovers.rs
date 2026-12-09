//! F-09: lo que `git stash` deja fuera.
//!
//! `git stash push -u` no puede guardar repositorios ni worktrees anidados (avisa con
//! «Ignoring path …» y termina con éxito), así que tras el stash siguen apareciendo como
//! cambios sin commit. Esta lógica pura detecta esos restos para avisar al usuario.

use arka_contract::StatusDto;

/// Rutas que siguen con cambios tras crear el stash (sin duplicados, en orden).
pub fn stash_leftovers(status: &StatusDto) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for change in status
        .staged
        .iter()
        .chain(&status.unstaged)
        .chain(&status.conflicted)
    {
        if !paths.contains(&change.path) {
            paths.push(change.path.clone());
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{FileChangeDto, FileState};

    fn change(path: &str, worktree: FileState) -> FileChangeDto {
        FileChangeDto {
            path: path.into(),
            original_path: None,
            index: FileState::Unmodified,
            worktree,
        }
    }

    fn status(unstaged: Vec<FileChangeDto>) -> StatusDto {
        StatusDto {
            branch: Some("main".into()),
            detached: false,
            head: None,
            upstream: None,
            ahead: 0,
            behind: 0,
            staged: vec![],
            unstaged,
            conflicted: vec![],
            operation: None,
            can_commit: false,
            submodules: Default::default(),
        }
    }

    #[test]
    fn f09_sin_restos_tras_el_stash_no_hay_aviso() {
        assert!(stash_leftovers(&status(vec![])).is_empty());
    }

    #[test]
    fn f09_lista_lo_que_git_no_pudo_guardar_en_el_stash() {
        // `git stash -u` ignora repositorios/worktrees anidados: siguen como untracked.
        let s = status(vec![change(".claude/worktrees/", FileState::Untracked)]);
        assert_eq!(stash_leftovers(&s), vec![".claude/worktrees/".to_string()]);
    }
}
