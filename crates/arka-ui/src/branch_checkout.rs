//! F-02.7: acciones de rama y de cambios pendientes desde los menús contextuales.
//!
//! Sin DOM: qué ramas ofrece «Cambiar a la rama» al pulsar con el botón derecho un commit del
//! Historial y qué archivos toca «Descartar cambios» desde la fila «Cambios sin commit».

use arka_contract::{FileChangeDto, RefKind, RefLabelDto, StatusDto};

/// Ramas de un commit a las que se puede cambiar: las locales que no son la actual y las
/// remotas sin rama local (al cambiar, git crea la local que la sigue). Sin etiquetas ni HEAD.
pub fn checkout_targets(refs: &[RefLabelDto]) -> Vec<String> {
    let locals = refs
        .iter()
        .filter(|r| r.kind == RefKind::Local && !r.is_current);
    let remotes = refs.iter().filter(|r| r.kind == RefKind::Remote);
    locals.chain(remotes).map(|r| r.name.clone()).collect()
}

/// La rama de la barra lateral se ofrece para cambiar si no es la actual.
pub fn can_switch_to(name: &str, current: Option<&str>) -> bool {
    current != Some(name)
}

/// Qué hace «Descartar cambios» con todo lo pendiente del working tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscardPlan {
    /// Rutas preparadas que primero se sacan del índice (`git reset -- …`).
    pub unstage: Vec<String>,
    /// Rutas que después se restauran o se borran si son nuevas (`git checkout`/`git clean`).
    pub discard: Vec<String>,
    /// Archivos en conflicto: no se tocan (se resuelven o se aborta la operación).
    pub conflicted: usize,
}

impl DiscardPlan {
    pub fn is_empty(&self) -> bool {
        self.discard.is_empty()
    }
}

fn paths_of(file: &FileChangeDto) -> impl Iterator<Item = String> + '_ {
    std::iter::once(file.path.clone()).chain(file.original_path.clone())
}

fn push_unique(list: &mut Vec<String>, path: String) {
    if !list.contains(&path) {
        list.push(path);
    }
}

/// Plan para descartar todo lo pendiente (preparado, sin preparar y archivos nuevos). En un
/// renombrado preparado entran las dos rutas: se recupera la original y se borra la nueva.
pub fn discard_plan(status: &StatusDto) -> DiscardPlan {
    let mut plan = DiscardPlan {
        conflicted: status.conflicted.len(),
        ..DiscardPlan::default()
    };
    for path in status.staged.iter().flat_map(paths_of) {
        push_unique(&mut plan.unstage, path.clone());
        push_unique(&mut plan.discard, path);
    }
    for path in status.unstaged.iter().flat_map(paths_of) {
        push_unique(&mut plan.discard, path);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{FileState, RefLocation};

    fn label(name: &str, kind: RefKind, current: bool) -> RefLabelDto {
        RefLabelDto {
            name: name.into(),
            kind,
            location: Some(RefLocation::Local),
            is_current: current,
        }
    }

    fn change(path: &str, index: FileState, worktree: FileState) -> FileChangeDto {
        FileChangeDto {
            path: path.into(),
            original_path: None,
            index,
            worktree,
        }
    }

    fn status() -> StatusDto {
        StatusDto {
            branch: Some("main".into()),
            detached: false,
            head: None,
            upstream: None,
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

    #[test]
    fn ofrece_las_ramas_locales_que_no_son_la_actual() {
        let refs = [
            label("main", RefKind::Local, true),
            label("feature/x", RefKind::Local, false),
        ];
        assert_eq!(checkout_targets(&refs), vec!["feature/x".to_string()]);
    }

    #[test]
    fn ofrece_las_remotas_sin_local_y_omite_etiquetas_y_head() {
        let refs = [
            label("HEAD", RefKind::Head, false),
            label("origin/solo-remota", RefKind::Remote, false),
            label("v1.0", RefKind::Tag, false),
            label("dev", RefKind::Local, false),
        ];
        assert_eq!(
            checkout_targets(&refs),
            vec!["dev".to_string(), "origin/solo-remota".to_string()]
        );
    }

    #[test]
    fn la_rama_actual_no_se_ofrece_para_cambiar() {
        assert!(!can_switch_to("main", Some("main")));
        assert!(can_switch_to("dev", Some("main")));
        assert!(can_switch_to("main", None));
    }

    #[test]
    fn descartar_todo_saca_del_indice_lo_preparado_y_restaura_todo() {
        let mut s = status();
        s.staged = vec![change("a.rs", FileState::Modified, FileState::Unmodified)];
        s.unstaged = vec![
            change("a.rs", FileState::Modified, FileState::Modified),
            change("nuevo.txt", FileState::Untracked, FileState::Untracked),
        ];
        let plan = discard_plan(&s);
        assert_eq!(plan.unstage, vec!["a.rs".to_string()]);
        assert_eq!(
            plan.discard,
            vec!["a.rs".to_string(), "nuevo.txt".to_string()]
        );
        assert_eq!(plan.conflicted, 0);
        assert!(!plan.is_empty());
    }

    #[test]
    fn un_renombrado_preparado_recupera_la_ruta_original() {
        let mut s = status();
        let mut renamed = change("nuevo.rs", FileState::Renamed, FileState::Unmodified);
        renamed.original_path = Some("viejo.rs".into());
        s.staged = vec![renamed];
        let plan = discard_plan(&s);
        assert_eq!(
            plan.unstage,
            vec!["nuevo.rs".to_string(), "viejo.rs".to_string()]
        );
        assert_eq!(plan.discard, plan.unstage);
    }

    #[test]
    fn los_conflictos_no_se_descartan() {
        let mut s = status();
        s.conflicted = vec![change("c.rs", FileState::Conflicted, FileState::Conflicted)];
        let plan = discard_plan(&s);
        assert!(plan.is_empty());
        assert_eq!(plan.conflicted, 1);
    }
}
