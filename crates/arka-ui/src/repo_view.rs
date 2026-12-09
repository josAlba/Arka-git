//! Vista central de un repositorio (pestañas de la barra) y qué necesita cada una.
//!
//! Lógica pura, sin Leptos: compila también fuera de WASM para que `cargo test -p arka-ui`
//! la pruebe. `store` la reexporta.

/// Vista central de un repositorio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoView {
    Graph,
    Changes,
    Activity,
    GitHub,
    /// F-21: índice de contexto (memoria) y servidor MCP.
    Memory,
    /// F-17: salud, fsck y mantenimiento del repositorio.
    Health,
    /// F-25: reflog con restauración y «Deshacer».
    Reflog,
    /// F-26: submódulos y Git LFS.
    Submodules,
    /// F-29: hooks de git.
    Hooks,
    /// F-30: comparar dos ramas, tags o commits.
    Compare,
    /// F-33: revisión de código de una PR o una rama.
    Review,
    /// F-38: notas de commit.
    Notes,
}

impl RepoView {
    /// #288: la vista solo tiene sentido si el repositorio tiene algún remoto.
    pub fn requires_remote(self) -> bool {
        matches!(self, RepoView::GitHub)
    }

    /// Si la pestaña se puede abrir sabiendo si hay remoto.
    pub fn is_available(self, has_remote: bool) -> bool {
        has_remote || !self.requires_remote()
    }
}

#[cfg(test)]
mod tests {
    use super::RepoView;

    #[test]
    fn f13_7_la_pestana_github_necesita_un_remoto() {
        assert!(RepoView::GitHub.requires_remote());
        assert!(!RepoView::GitHub.is_available(false));
        assert!(RepoView::GitHub.is_available(true));
    }

    #[test]
    fn f13_7_las_vistas_locales_no_dependen_del_remoto() {
        for v in [
            RepoView::Graph,
            RepoView::Changes,
            RepoView::Activity,
            RepoView::Memory,
            RepoView::Health,
            RepoView::Reflog,
            RepoView::Submodules,
            RepoView::Hooks,
            RepoView::Compare,
            RepoView::Review,
            RepoView::Notes,
        ] {
            assert!(!v.requires_remote(), "{v:?}");
            assert!(v.is_available(false), "{v:?}");
        }
    }
}
