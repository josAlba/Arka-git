//! F-16 (#328): repositorio activo de una pestaña (lógica pura, testeable en nativo).
//!
//! `RepoScreen` deriva de aquí un `Memo<String>` con la ruta sobre la que operan las vistas y
//! los paneles. Cambiar de worktree solo cambia ese valor: la pantalla, el asistente y la
//! terminal no se recrean; el asistente sigue guardando su conversación con el repo base.

/// Ruta sobre la que se ejecutan los comandos git: el worktree activo o, sin él, el repo base.
pub fn active_repo(base: &str, worktree: Option<&str>) -> String {
    match worktree {
        Some(path) if !path.trim().is_empty() => path.to_string(),
        _ => base.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_worktree_activo_se_usa_el_repo_base() {
        assert_eq!(active_repo("/r/app", None), "/r/app");
    }

    #[test]
    fn con_worktree_activo_se_usa_su_ruta() {
        assert_eq!(active_repo("/r/app", Some("/r/app-wt")), "/r/app-wt");
    }

    #[test]
    fn una_ruta_de_worktree_vacia_no_deja_la_pestana_sin_repo() {
        assert_eq!(active_repo("/r/app", Some("")), "/r/app");
        assert_eq!(active_repo("/r/app", Some("   ")), "/r/app");
    }
}
