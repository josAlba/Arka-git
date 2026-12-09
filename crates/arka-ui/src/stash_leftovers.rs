//! F-09.1: lo que `git stash` deja fuera.
//!
//! `git stash push -u` no puede guardar repositorios ni worktrees anidados (avisa con
//! «Ignoring path …» y termina con éxito), así que tras el stash siguen apareciendo como
//! cambios sin commit. Esta lógica pura detecta esos restos para avisar al usuario.
//! Sin `-u`, los untracked se quedan donde estaban a propósito y no cuentan como restos.

use arka_contract::{FileState, StatusDto};

/// Cuántas rutas se muestran en el aviso antes de resumir con «(+N)».
const SHOWN: usize = 3;

/// Rutas que siguen con cambios tras crear el stash (sin duplicados, en orden).
///
/// Si el stash no incluía untracked (`include_untracked == false`), estos se excluyen.
pub fn stash_leftovers(status: &StatusDto, include_untracked: bool) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for change in status
        .staged
        .iter()
        .chain(&status.unstaged)
        .chain(&status.conflicted)
    {
        let untracked =
            change.worktree == FileState::Untracked || change.index == FileState::Untracked;
        if untracked && !include_untracked {
            continue;
        }
        if !paths.contains(&change.path) {
            paths.push(change.path.clone());
        }
    }
    paths
}

/// Texto del aviso: las 3 primeras rutas separadas por comas y «(+N)» si hay más.
/// `None` si no hay restos (no hay que avisar).
pub fn leftovers_summary(leftovers: &[String]) -> Option<String> {
    if leftovers.is_empty() {
        return None;
    }
    let mut list = leftovers
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if leftovers.len() > SHOWN {
        list.push_str(&format!(" (+{})", leftovers.len() - SHOWN));
    }
    Some(list)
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
    fn f_09_1_sin_restos_tras_el_stash_no_hay_aviso() {
        assert!(stash_leftovers(&status(vec![]), true).is_empty());
    }

    #[test]
    fn f_09_1_lista_lo_que_git_no_pudo_guardar_en_el_stash() {
        // `git stash -u` ignora repositorios/worktrees anidados: siguen como untracked.
        let s = status(vec![change(".claude/worktrees/", FileState::Untracked)]);
        assert_eq!(
            stash_leftovers(&s, true),
            vec![".claude/worktrees/".to_string()]
        );
    }

    #[test]
    fn f_09_1_sin_untracked_no_avisa_de_untracked() {
        // Sin `-u` los untracked se quedan donde estaban: es lo esperado, no un resto.
        let s = status(vec![
            change("nuevo.txt", FileState::Untracked),
            change("src/lib.rs", FileState::Modified),
        ]);
        assert_eq!(stash_leftovers(&s, false), vec!["src/lib.rs".to_string()]);
    }

    #[test]
    fn f_09_1_resumen_vacio_no_avisa() {
        assert_eq!(leftovers_summary(&[]), None);
    }

    #[test]
    fn f_09_1_resumen_con_hasta_tres_rutas_las_lista_todas() {
        let paths = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(leftovers_summary(&paths), Some("a, b, c".to_string()));
    }

    #[test]
    fn f_09_1_resumen_con_mas_de_tres_rutas_resume_el_resto() {
        let paths: Vec<String> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(leftovers_summary(&paths), Some("a, b, c (+2)".to_string()));
    }
}
