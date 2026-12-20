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
    /// F-44.1: memoria de agentes en Engram.
    Engram,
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

    /// #375 / S13: la pestaña no se muestra (Cambios sin cambios, GitHub sin `gh`,
    /// Dependencias sin submódulos ni Git LFS).
    ///
    /// Mientras no se conoce el dato (`None`) no se oculta, para no hacerla parpadear.
    pub fn is_hidden(self, ctx: ViewContext) -> bool {
        match self {
            RepoView::Changes => ctx.has_changes == Some(false),
            RepoView::GitHub => ctx.gh_installed == Some(false),
            RepoView::Submodules => ctx.has_dependencies == Some(false),
            _ => false,
        }
    }

    /// #375 / #288: la pestaña se ve y se puede elegir (clic, flechas, menú, paleta).
    pub fn is_enabled(self, ctx: ViewContext) -> bool {
        !self.is_hidden(ctx) && self.is_available(ctx.has_remote.unwrap_or(true))
    }
}

/// #375: lo que se sabe del repositorio para decidir qué pestañas se muestran. `None` es
/// «todavía no se sabe» (cargando o con error): entonces no se oculta ni se redirige nada.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ViewContext {
    pub has_remote: Option<bool>,
    pub has_changes: Option<bool>,
    pub gh_installed: Option<bool>,
    /// S13: el repositorio tiene submódulos o usa Git LFS.
    pub has_dependencies: Option<bool>,
}

/// #375: vista a la que ir si `view` no se puede mostrar (restaurada de la sesión, pedida por
/// atajo o paleta, o porque desaparecieron los cambios). `None` si puede quedarse.
pub fn fallback_view(view: RepoView, ctx: ViewContext) -> Option<RepoView> {
    (!view.is_enabled(ctx)).then_some(RepoView::Graph)
}

#[cfg(test)]
mod tests {
    use super::{RepoView, ViewContext, fallback_view};

    fn known(has_changes: bool, gh_installed: bool) -> ViewContext {
        ViewContext {
            has_remote: Some(true),
            has_changes: Some(has_changes),
            gh_installed: Some(gh_installed),
            has_dependencies: Some(true),
        }
    }

    fn deps(has_dependencies: bool) -> ViewContext {
        ViewContext {
            has_dependencies: Some(has_dependencies),
            ..known(true, true)
        }
    }

    #[test]
    fn i375_cambios_se_oculta_en_un_repositorio_limpio() {
        assert!(RepoView::Changes.is_hidden(known(false, true)));
        assert!(!RepoView::Changes.is_hidden(known(true, true)));
        assert!(!RepoView::Changes.is_enabled(known(false, true)));
    }

    #[test]
    fn i375_github_se_oculta_sin_gh() {
        assert!(RepoView::GitHub.is_hidden(known(true, false)));
        assert!(!RepoView::GitHub.is_hidden(known(true, true)));
    }

    #[test]
    fn s13_dependencias_se_oculta_sin_submodulos_ni_lfs() {
        assert!(RepoView::Submodules.is_hidden(deps(false)));
        assert!(!RepoView::Submodules.is_hidden(deps(true)));
        assert!(!RepoView::Submodules.is_enabled(deps(false)));
        assert!(RepoView::Submodules.is_enabled(deps(true)));
    }

    #[test]
    fn s13_mientras_no_se_sabe_si_hay_dependencias_no_se_oculta_ni_se_redirige() {
        let unknown = ViewContext::default();
        assert!(!RepoView::Submodules.is_hidden(unknown));
        assert_eq!(fallback_view(RepoView::Submodules, unknown), None);
    }

    #[test]
    fn s13_una_vista_dependencias_oculta_vuelve_al_historial() {
        assert_eq!(
            fallback_view(RepoView::Submodules, deps(false)),
            Some(RepoView::Graph)
        );
        assert_eq!(fallback_view(RepoView::Submodules, deps(true)), None);
    }

    #[test]
    fn i375_mientras_no_se_sabe_no_se_oculta_ni_se_redirige() {
        let unknown = ViewContext::default();
        for v in [RepoView::Changes, RepoView::GitHub] {
            assert!(!v.is_hidden(unknown), "{v:?}");
            assert_eq!(fallback_view(v, unknown), None, "{v:?}");
        }
    }

    #[test]
    fn i375_una_vista_oculta_vuelve_al_historial() {
        assert_eq!(
            fallback_view(RepoView::Changes, known(false, true)),
            Some(RepoView::Graph)
        );
        assert_eq!(
            fallback_view(RepoView::GitHub, known(true, false)),
            Some(RepoView::Graph)
        );
        assert_eq!(fallback_view(RepoView::Changes, known(true, true)), None);
        assert_eq!(fallback_view(RepoView::Health, known(false, false)), None);
    }

    #[test]
    fn i375_github_con_gh_y_sin_remoto_sigue_visible_pero_deshabilitado() {
        let ctx = ViewContext {
            has_remote: Some(false),
            ..known(true, true)
        };
        assert!(!RepoView::GitHub.is_hidden(ctx));
        assert!(!RepoView::GitHub.is_enabled(ctx));
        assert_eq!(fallback_view(RepoView::GitHub, ctx), Some(RepoView::Graph));
    }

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
            RepoView::Engram,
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
