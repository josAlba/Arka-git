//! F-05 (#407): planificación pura del borrado de varias ramas locales.
//!
//! La rama actual y las que están extraídas en un worktree nunca se borran: se omiten con su
//! motivo. Las no fusionadas se marcan para que la interfaz pida confirmación explícita.

/// Estado de una rama local relevante para decidir si se puede borrar en lote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchDeleteState {
    pub name: String,
    pub exists: bool,
    pub is_current: bool,
    pub merged: bool,
    pub head: String,
    pub ahead: u32,
    pub upstream: Option<String>,
    pub worktree_paths: Vec<String>,
}

/// Motivo por el que una rama no se puede borrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchDeleteSkip {
    Current,
    Worktree,
    NotFound,
}

/// Rama con su decisión de borrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchDeletePlanEntry {
    pub state: BranchDeleteState,
    pub skip: Option<BranchDeleteSkip>,
}

impl BranchDeletePlanEntry {
    /// Se puede intentar borrar (no está omitida).
    pub fn deletable(&self) -> bool {
        self.skip.is_none()
    }

    /// Está sin fusionar y se puede borrar: hace falta marcar «forzar» para no perderla.
    pub fn needs_force(&self) -> bool {
        self.deletable() && !self.state.merged
    }
}

/// Quita espacios, descarta vacíos y deduplica conservando el orden de la selección.
pub fn dedupe_branch_names(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in names {
        let name = raw.trim();
        if !name.is_empty() && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// Motivo de omisión según el estado de la rama (la rama actual tiene prioridad).
pub fn branch_delete_skip(state: &BranchDeleteState) -> Option<BranchDeleteSkip> {
    if state.is_current {
        Some(BranchDeleteSkip::Current)
    } else if !state.worktree_paths.is_empty() {
        Some(BranchDeleteSkip::Worktree)
    } else if !state.exists {
        Some(BranchDeleteSkip::NotFound)
    } else {
        None
    }
}

/// Planifica el borrado en el mismo orden de la selección.
pub fn plan_branch_delete(states: Vec<BranchDeleteState>) -> Vec<BranchDeletePlanEntry> {
    states
        .into_iter()
        .map(|state| {
            let skip = branch_delete_skip(&state);
            BranchDeletePlanEntry { state, skip }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(name: &str) -> BranchDeleteState {
        BranchDeleteState {
            name: name.into(),
            exists: true,
            is_current: false,
            merged: true,
            head: String::new(),
            ahead: 0,
            upstream: None,
            worktree_paths: vec![],
        }
    }

    #[test]
    fn f_05_deduplica_y_limpia_la_seleccion_en_orden() {
        let names = vec![
            " feature/a ".to_string(),
            "main".to_string(),
            "feature/a".to_string(),
            "   ".to_string(),
            "feature/b".to_string(),
        ];
        assert_eq!(
            dedupe_branch_names(&names),
            ["feature/a", "main", "feature/b"]
        );
    }

    #[test]
    fn f_05_omite_actual_worktree_e_inexistente() {
        let mut current = state("main");
        current.is_current = true;
        current.worktree_paths = vec!["/r".into()];
        let mut worktree = state("feature/wt");
        worktree.worktree_paths = vec!["/r.wt".into()];
        let mut missing = state("feature/no");
        missing.exists = false;
        let merged = state("feature/ok");
        let mut unmerged = state("feature/wip");
        unmerged.merged = false;

        let plan = plan_branch_delete(vec![current, worktree, missing, merged, unmerged]);
        assert_eq!(plan[0].skip, Some(BranchDeleteSkip::Current));
        assert_eq!(plan[1].skip, Some(BranchDeleteSkip::Worktree));
        assert_eq!(plan[2].skip, Some(BranchDeleteSkip::NotFound));
        assert!(!plan[0].deletable());
        assert!(!plan[1].deletable());
        assert!(!plan[2].deletable());
        assert!(plan[3].deletable());
        assert!(!plan[3].needs_force());
        assert!(plan[4].deletable());
        assert!(plan[4].needs_force());
    }

    #[test]
    fn f_05_una_rama_actual_no_se_marca_para_forzar() {
        let mut current = state("main");
        current.is_current = true;
        current.merged = false;
        let plan = plan_branch_delete(vec![current]);
        assert!(!plan[0].deletable());
        assert!(!plan[0].needs_force());
    }
}
