//! F-09: a qué stash apunta una confirmación pendiente.
//!
//! La pila se renumera cuando entra o sale un stash (`stash@{0}` pasa a ser `stash@{1}`), así que
//! un wizard abierto no puede fiarse del índice que capturó: identifica el stash por su commit y
//! busca su índice vigente justo antes de ejecutar.

use arka_contract::StashDto;

/// Índice actual del stash `commit` en la lista vigente; `None` si ya no está.
pub fn current_stash_index(stashes: &[StashDto], commit: &str) -> Option<u32> {
    if commit.is_empty() {
        return None;
    }
    stashes.iter().find(|s| s.commit == commit).map(|s| s.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stash(index: u32, commit: &str) -> StashDto {
        StashDto {
            index,
            commit: commit.into(),
            message: format!("m{index}"),
            branch: None,
            date: "2026-12-09T10:00:00Z".into(),
            base: None,
        }
    }

    #[test]
    fn f_09_el_indice_vigente_se_busca_por_commit_tras_renumerar() {
        // Se abrió el wizard sobre `stash@{0}` (commit aaa); entra un stash nuevo y pasa a `stash@{1}`.
        let now = vec![stash(0, "nuevo"), stash(1, "aaa"), stash(2, "bbb")];
        assert_eq!(current_stash_index(&now, "aaa"), Some(1));
        assert_eq!(current_stash_index(&now, "bbb"), Some(2));
    }

    #[test]
    fn f_09_sin_el_commit_en_la_lista_no_hay_indice() {
        let now = vec![stash(0, "nuevo")];
        assert_eq!(current_stash_index(&now, "aaa"), None);
        assert_eq!(current_stash_index(&[], "aaa"), None);
        assert_eq!(current_stash_index(&[stash(0, "")], ""), None);
    }
}
