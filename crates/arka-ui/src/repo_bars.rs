//! #281: densidad de las barras del repositorio y su navegación.
//!
//! Lógica pura (sin Leptos) para que `cargo test -p arka-ui` la pruebe en nativo:
//!
//! - **Vistas**: orden de las pestañas, con cuatro principales (Historial · Cambios ·
//!   GitHub · Salud) y el resto en el menú «Herramientas».
//! - **Barra de herramientas**: grupos de acciones (Sincronizar · Rama · Stash · Integrar ·
//!   Paneles) en lugar de una fila de doce botones sueltos.
//! - **Remotos de la barra lateral**: cada remoto aparece una sola vez, con sus ramas
//!   debajo de su configuración (antes «origin» salía dos veces).
//! - **Worktrees**: qué worktree está activo para el selector de la barra del repositorio.

use crate::repo_view::RepoView;

/// Orden de las pestañas del repositorio. Las [`PRIMARY_VIEWS`] primeras van siempre en la
/// barra; el resto vive en el menú «Herramientas» (salvo la activa, que se muestra tras ellas).
pub const VIEW_ORDER: [RepoView; 12] = [
    RepoView::Graph,
    RepoView::Changes,
    RepoView::GitHub,
    RepoView::Health,
    RepoView::Activity,
    RepoView::Memory,
    RepoView::Reflog,
    RepoView::Submodules,
    RepoView::Hooks,
    RepoView::Compare,
    RepoView::Review,
    RepoView::Notes,
];

/// Número de vistas principales (siempre a la vista si caben).
pub const PRIMARY_VIEWS: usize = 4;

/// Las vistas principales: Historial, Cambios, GitHub y Salud.
pub fn primary_views() -> &'static [RepoView] {
    &VIEW_ORDER[..PRIMARY_VIEWS]
}

/// Las vistas que van al menú «Herramientas».
pub fn tool_views() -> &'static [RepoView] {
    &VIEW_ORDER[PRIMARY_VIEWS..]
}

/// Grupo de acciones de la barra de herramientas del repositorio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarGroup {
    /// Traer, Actualizar y Publicar.
    Sync,
    /// Nueva rama.
    Branch,
    /// Guardar en el stash y recuperar el último.
    Stash,
    /// Fusión, rebase, reset y parches.
    Integrate,
    /// Asistente, Auditoría, Terminal y carpeta.
    Panels,
}

/// Orden de los grupos en la barra, de izquierda a derecha.
pub const TOOLBAR_GROUPS: [ToolbarGroup; 5] = [
    ToolbarGroup::Sync,
    ToolbarGroup::Branch,
    ToolbarGroup::Stash,
    ToolbarGroup::Integrate,
    ToolbarGroup::Panels,
];

impl ToolbarGroup {
    /// Controles de primer nivel que ocupa el grupo en la barra (un botón dividido cuenta
    /// como uno). Los paneles son iconos sin texto, así que pesan menos que un botón.
    pub fn controls(self) -> usize {
        match self {
            ToolbarGroup::Sync => 3,
            ToolbarGroup::Branch | ToolbarGroup::Stash | ToolbarGroup::Integrate => 1,
            ToolbarGroup::Panels => 4,
        }
    }

    /// Si el grupo muestra iconos sin etiqueta visible (con nombre accesible y tooltip).
    pub fn icon_only(self) -> bool {
        matches!(self, ToolbarGroup::Panels)
    }
}

/// Botones con texto visible en la barra (los grupos de solo iconos no cuentan).
pub fn labelled_toolbar_controls() -> usize {
    TOOLBAR_GROUPS
        .iter()
        .filter(|g| !g.icon_only())
        .map(|g| g.controls())
        .sum()
}

/// Ramas remotas agrupadas por remoto: un grupo por nombre, sin repetir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGroup {
    /// Nombre del remoto (`origin`).
    pub name: String,
    /// Si el remoto está configurado (tiene fila con URLs y acciones). Si no, sus ramas
    /// son referencias huérfanas y el grupo lleva su propia cabecera.
    pub configured: bool,
    /// Índices de sus ramas en la lista original, en orden.
    pub branches: Vec<usize>,
}

/// Agrupa las ramas remotas (`remote_of[i]` es el remoto de la rama `i`) bajo los remotos
/// configurados, en el orden de `configured`. Los remotos que solo aparecen en las ramas
/// (referencias de un remoto ya borrado) van al final, en orden de aparición.
pub fn group_remote_branches(configured: &[&str], remote_of: &[&str]) -> Vec<RemoteGroup> {
    let mut groups: Vec<RemoteGroup> = Vec::new();
    for name in configured {
        if !groups.iter().any(|g| g.name == *name) {
            groups.push(RemoteGroup {
                name: (*name).to_string(),
                configured: true,
                branches: Vec::new(),
            });
        }
    }
    for (i, remote) in remote_of.iter().enumerate() {
        match groups.iter_mut().find(|g| g.name == *remote) {
            Some(group) => group.branches.push(i),
            None => groups.push(RemoteGroup {
                name: (*remote).to_string(),
                configured: false,
                branches: vec![i],
            }),
        }
    }
    groups
}

/// Nombre de la rama remota sin el prefijo del remoto (`origin/main` → `main`).
pub fn remote_branch_label<'a>(remote: &str, short_name: &'a str) -> &'a str {
    short_name
        .strip_prefix(remote)
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(short_name)
}

/// Si el worktree `path` es el activo: el elegido o, sin elección, el principal.
pub fn is_active_worktree(active: Option<&str>, path: &str, is_main: bool) -> bool {
    active.map_or(is_main, |current| current == path)
}

/// Índice del worktree activo en la lista (`(ruta, es_principal)`), si está.
pub fn active_worktree_index(active: Option<&str>, worktrees: &[(&str, bool)]) -> Option<usize> {
    worktrees
        .iter()
        .position(|(path, main)| is_active_worktree(active, path, *main))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_281_las_vistas_principales_son_historial_cambios_github_y_salud() {
        assert_eq!(
            primary_views(),
            &[
                RepoView::Graph,
                RepoView::Changes,
                RepoView::GitHub,
                RepoView::Health
            ]
        );
    }

    #[test]
    fn issue_281_el_resto_de_vistas_va_a_herramientas_sin_repetir_ninguna() {
        let tools = tool_views();
        assert_eq!(tools.len(), VIEW_ORDER.len() - PRIMARY_VIEWS);
        assert!(tools.contains(&RepoView::Activity));
        assert!(tools.contains(&RepoView::Notes));
        for (i, v) in VIEW_ORDER.iter().enumerate() {
            assert!(
                !VIEW_ORDER[i + 1..].contains(v),
                "{v:?} aparece dos veces en las pestañas"
            );
        }
    }

    #[test]
    fn issue_281_la_barra_de_herramientas_agrupa_las_acciones() {
        assert_eq!(
            TOOLBAR_GROUPS,
            [
                ToolbarGroup::Sync,
                ToolbarGroup::Branch,
                ToolbarGroup::Stash,
                ToolbarGroup::Integrate,
                ToolbarGroup::Panels,
            ]
        );
        // Antes había doce botones con texto; ahora seis (Traer, Actualizar, Publicar,
        // Rama, Stash e Integrar) y los paneles son iconos.
        assert_eq!(labelled_toolbar_controls(), 6);
        assert!(ToolbarGroup::Panels.icon_only());
        assert!(!ToolbarGroup::Sync.icon_only());
    }

    #[test]
    fn issue_281_cada_remoto_aparece_una_sola_vez_con_sus_ramas() {
        let groups = group_remote_branches(&["origin"], &["origin", "origin"]);
        assert_eq!(
            groups,
            vec![RemoteGroup {
                name: "origin".into(),
                configured: true,
                branches: vec![0, 1],
            }]
        );
    }

    #[test]
    fn issue_281_los_remotos_siguen_el_orden_configurado_aunque_no_tengan_ramas() {
        let groups = group_remote_branches(&["upstream", "origin"], &["origin", "origin"]);
        let names: Vec<_> = groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["upstream", "origin"]);
        assert!(groups[0].branches.is_empty());
        assert_eq!(groups[1].branches, vec![0, 1]);
    }

    #[test]
    fn issue_281_las_ramas_de_un_remoto_borrado_van_al_final_con_su_cabecera() {
        let groups = group_remote_branches(&["origin", "origin"], &["viejo", "origin", "viejo"]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "origin");
        assert_eq!(groups[0].branches, vec![1]);
        assert_eq!(groups[1].name, "viejo");
        assert!(!groups[1].configured);
        assert_eq!(groups[1].branches, vec![0, 2]);
    }

    #[test]
    fn issue_281_la_rama_remota_se_muestra_sin_el_prefijo_del_remoto() {
        assert_eq!(remote_branch_label("origin", "origin/main"), "main");
        assert_eq!(
            remote_branch_label("origin", "origin/feature/x"),
            "feature/x"
        );
        // Un remoto que es prefijo de otro no recorta de más.
        assert_eq!(remote_branch_label("ori", "origin/main"), "origin/main");
        assert_eq!(remote_branch_label("origin", "origin/"), "origin/");
    }

    #[test]
    fn issue_281_el_selector_de_worktrees_marca_el_activo_o_el_principal() {
        let list = [("/repo", true), ("/repo.worktrees/x", false)];
        assert_eq!(active_worktree_index(None, &list), Some(0));
        assert_eq!(
            active_worktree_index(Some("/repo.worktrees/x"), &list),
            Some(1)
        );
        assert_eq!(active_worktree_index(Some("/otro"), &list), None);
        assert!(is_active_worktree(None, "/repo", true));
        assert!(!is_active_worktree(
            Some("/repo.worktrees/x"),
            "/repo",
            true
        ));
    }
}
