//! F-16.8: reglas puras del wizard «Borrar todos los worktrees» (testeables fuera de WASM).

use arka_contract::WorktreeDto;

/// Por qué se omite un worktree al borrarlos todos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    Locked,
    Offline,
    Dirty,
    /// No se pudo leer `git status`: el backend exige forzar.
    StatusUnknown,
}

/// Por qué un worktree no se borrará, o `None` si se borrará.
/// Refleja las reglas de `RemoveAllWorktreesHandler` para que el resumen no engañe.
pub fn skip_reason(w: &WorktreeDto, force: bool) -> Option<SkipReason> {
    if w.is_locked {
        Some(SkipReason::Locked)
    } else if w.is_offline {
        Some(SkipReason::Offline)
    } else if force {
        None
    } else if w.dirty_count > 0 {
        Some(SkipReason::Dirty)
    } else if w.status_unknown {
        Some(SkipReason::StatusUnknown)
    } else {
        None
    }
}

/// Si forzar cambiaría el resultado de este worktree (cambios sin commit o estado ilegible):
/// decide si el wizard muestra el toggle de forzar.
pub fn needs_force(w: &WorktreeDto) -> bool {
    !w.is_locked && !w.is_offline && (w.dirty_count > 0 || w.status_unknown)
}

/// Worktrees secundarios (el principal nunca se borra).
pub fn secondary(items: &[WorktreeDto]) -> Vec<WorktreeDto> {
    items.iter().filter(|w| !w.is_main).cloned().collect()
}

/// Si el worktree activo ya no está en la lista tras el borrado (hay que volver al principal).
pub fn active_was_removed(active: Option<&str>, remaining: &[WorktreeDto]) -> bool {
    let trim = |p: &str| p.trim_end_matches(['/', '\\']).to_string();
    active.is_some_and(|a| !remaining.iter().any(|w| trim(&w.path) == trim(a)))
}

/// Nombre que hay que escribir para confirmar: la carpeta del repositorio.
pub fn confirm_name(repo: &str) -> String {
    repo.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(repo)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wt(path: &str, main: bool) -> WorktreeDto {
        WorktreeDto {
            path: path.into(),
            head: "abc1234".into(),
            branch: Some("feature/x".into()),
            is_main: main,
            is_locked: false,
            lock_reason: None,
            is_prunable: false,
            prunable_reason: None,
            is_detached: false,
            dirty_count: 0,
            status_unknown: false,
            is_offline: false,
            color: 0,
            color_persisted: true,
        }
    }

    #[test]
    fn f_16_8_el_resumen_nunca_incluye_el_principal() {
        let list = secondary(&[wt("/repo", true), wt("/repo-a", false)]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, "/repo-a");
    }

    #[test]
    fn f_16_8_explica_por_que_se_omite_cada_worktree() {
        let mut locked = wt("/l", false);
        locked.is_locked = true;
        let mut offline = wt("/o", false);
        offline.is_offline = true;
        let mut dirty = wt("/d", false);
        dirty.dirty_count = 3;
        assert_eq!(skip_reason(&wt("/ok", false), false), None);
        assert_eq!(skip_reason(&locked, true), Some(SkipReason::Locked));
        assert_eq!(skip_reason(&offline, true), Some(SkipReason::Offline));
        assert_eq!(skip_reason(&dirty, false), Some(SkipReason::Dirty));
        assert_eq!(skip_reason(&dirty, true), None);
    }

    #[test]
    fn f_16_8_sin_estado_legible_se_omite_salvo_que_se_fuerce() {
        let mut unknown = wt("/u", false);
        unknown.status_unknown = true;
        assert_eq!(
            skip_reason(&unknown, false),
            Some(SkipReason::StatusUnknown)
        );
        assert_eq!(skip_reason(&unknown, true), None);
        unknown.is_locked = true;
        assert_eq!(skip_reason(&unknown, true), Some(SkipReason::Locked));
    }

    #[test]
    fn f_16_8_ofrece_forzar_si_hay_cambios_o_estado_desconocido() {
        let mut dirty = wt("/d", false);
        dirty.dirty_count = 1;
        let mut unknown = wt("/u", false);
        unknown.status_unknown = true;
        let mut locked_unknown = unknown.clone();
        locked_unknown.is_locked = true;
        let mut offline_dirty = dirty.clone();
        offline_dirty.is_offline = true;
        assert!(needs_force(&dirty));
        assert!(needs_force(&unknown));
        assert!(!needs_force(&wt("/ok", false)));
        assert!(!needs_force(&locked_unknown));
        assert!(!needs_force(&offline_dirty));
    }

    #[test]
    fn f_16_8_vuelve_al_principal_si_el_worktree_activo_ya_no_existe() {
        let remaining = [wt("/repo", true), wt("/repo-b", false)];
        assert!(active_was_removed(Some("/repo-a"), &remaining));
        assert!(!active_was_removed(Some("/repo-b/"), &remaining));
        assert!(!active_was_removed(Some("/repo"), &remaining));
        assert!(!active_was_removed(None, &remaining));
    }

    #[test]
    fn f_16_8_se_confirma_escribiendo_la_carpeta_del_repo() {
        assert_eq!(confirm_name("/home/ana/arka-git"), "arka-git");
        assert_eq!(confirm_name("/home/ana/arka-git/"), "arka-git");
        assert_eq!(confirm_name("C:\\code\\arka"), "arka");
    }
}
