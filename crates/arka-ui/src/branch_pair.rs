//! #369 (F-05/F-06): arrastrar una rama sobre otra (o «Merge en… / Rebase sobre…» con el
//! teclado) y qué acciones admite el par (origen, destino).
//!
//! Lógica pura, sin DOM. Ninguna acción se ejecuta al soltar: cada una abre su wizard
//! existente ya rellenado. Git rebasa la rama en checkout, así que el rebase de una rama que
//! no es la actual aparece deshabilitado con «Haz checkout de X primero» (como F-02.6).

/// Rama local (`develop`) o remota (`origin/develop`, con `remote = Some("origin")`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchRef {
    /// Nombre corto tal como se muestra.
    pub name: String,
    pub remote: Option<String>,
}

impl BranchRef {
    pub fn local(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            remote: None,
        }
    }

    pub fn remote(remote: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            remote: Some(remote.into()),
        }
    }

    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    /// Nombre de la rama sin el prefijo del remoto (`origin/x` → `x`), para crear una PR.
    pub fn plain_name(&self) -> &str {
        match &self.remote {
            Some(remote) => self
                .name
                .strip_prefix(remote.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
                .unwrap_or(&self.name),
            None => &self.name,
        }
    }
}

/// Acción del menú al soltar `origen` sobre `destino`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairAction {
    /// Merge del origen en el destino.
    Merge,
    /// Rebase del origen sobre el destino.
    Rebase,
    /// Rebase interactivo del origen sobre el destino.
    InteractiveRebase,
    /// PR del origen al destino (si hay forja conectada).
    CreatePr,
    /// Comparar (F-30).
    Compare,
}

/// Motivo por el que una acción no admite el par.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairBlocker {
    /// Origen y destino son la misma rama.
    SameBranch,
    /// No se integra en una rama remota ni se rebasa sobre ella.
    RemoteTarget,
    /// Una rama remota no se puede mover (rebase).
    RemoteSource,
    /// El rebase mueve la rama en checkout: hay que cambiar antes a esta.
    NeedsCheckout(String),
    /// Sin forja conectada no se puede crear una PR.
    NoForge,
}

/// Todas las acciones del menú, en orden.
pub const PAIR_ACTIONS: [PairAction; 5] = [
    PairAction::Merge,
    PairAction::Rebase,
    PairAction::InteractiveRebase,
    PairAction::CreatePr,
    PairAction::Compare,
];

/// Si `action` admite el par y, si no, por qué.
pub fn check(
    action: PairAction,
    source: &BranchRef,
    target: &BranchRef,
    current: Option<&str>,
    forge: bool,
) -> Option<PairBlocker> {
    if source.name == target.name {
        return Some(PairBlocker::SameBranch);
    }
    match action {
        PairAction::Merge => target.is_remote().then_some(PairBlocker::RemoteTarget),
        PairAction::Rebase | PairAction::InteractiveRebase => {
            if target.is_remote() {
                Some(PairBlocker::RemoteTarget)
            } else {
                source_blocker(action, source, current)
            }
        }
        PairAction::CreatePr => (!forge).then_some(PairBlocker::NoForge),
        PairAction::Compare => None,
    }
}

/// Lo que impide la acción por el origen, sea cual sea el destino (el selector de rama lo
/// explica antes de elegir): un rebase mueve la rama en checkout y una remota no se mueve.
pub fn source_blocker(
    action: PairAction,
    source: &BranchRef,
    current: Option<&str>,
) -> Option<PairBlocker> {
    match action {
        PairAction::Rebase | PairAction::InteractiveRebase => {
            if source.is_remote() {
                Some(PairBlocker::RemoteSource)
            } else if current != Some(source.name.as_str()) {
                Some(PairBlocker::NeedsCheckout(source.name.clone()))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Acciones del menú con su motivo si no se admiten.
pub fn pair_actions(
    source: &BranchRef,
    target: &BranchRef,
    current: Option<&str>,
    forge: bool,
) -> Vec<(PairAction, Option<PairBlocker>)> {
    PAIR_ACTIONS
        .iter()
        .map(|&a| (a, check(a, source, target, current, forge)))
        .collect()
}

/// Indicador durante el arrastre sobre `target`: si se puede soltar (alguna acción
/// disponible) y el motivo más relevante de lo que no se podrá hacer (merge o rebase).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropHint {
    pub valid: bool,
    pub reason: Option<PairBlocker>,
}

pub fn drop_hint(
    source: &BranchRef,
    target: &BranchRef,
    current: Option<&str>,
    forge: bool,
) -> DropHint {
    let actions = pair_actions(source, target, current, forge);
    let valid = actions.iter().any(|(_, b)| b.is_none());
    let reason = actions
        .iter()
        .filter(|(a, _)| matches!(a, PairAction::Merge | PairAction::Rebase))
        .find_map(|(_, b)| b.clone());
    DropHint { valid, reason }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature() -> BranchRef {
        BranchRef::local("feature/x")
    }

    fn develop() -> BranchRef {
        BranchRef::local("develop")
    }

    #[test]
    fn i369_misma_rama_no_admite_nada() {
        let all = pair_actions(&develop(), &develop(), Some("develop"), true);
        assert!(all.iter().all(|(_, b)| *b == Some(PairBlocker::SameBranch)));
        let hint = drop_hint(&develop(), &develop(), Some("develop"), true);
        assert!(!hint.valid);
        assert_eq!(hint.reason, Some(PairBlocker::SameBranch));
    }

    #[test]
    fn i369_rama_actual_sobre_otra_local_admite_todo_con_forja() {
        let all = pair_actions(&feature(), &develop(), Some("feature/x"), true);
        assert_eq!(
            all,
            vec![
                (PairAction::Merge, None),
                (PairAction::Rebase, None),
                (PairAction::InteractiveRebase, None),
                (PairAction::CreatePr, None),
                (PairAction::Compare, None),
            ]
        );
        assert_eq!(
            drop_hint(&feature(), &develop(), Some("feature/x"), true),
            DropHint {
                valid: true,
                reason: None
            }
        );
    }

    #[test]
    fn i369_rebase_de_una_rama_que_no_es_la_actual_pide_checkout() {
        let all = pair_actions(&feature(), &develop(), Some("develop"), false);
        assert_eq!(all[0], (PairAction::Merge, None));
        let checkout = Some(PairBlocker::NeedsCheckout("feature/x".into()));
        assert_eq!(all[1], (PairAction::Rebase, checkout.clone()));
        assert_eq!(all[2], (PairAction::InteractiveRebase, checkout));
        assert_eq!(all[3], (PairAction::CreatePr, Some(PairBlocker::NoForge)));
        assert_eq!(all[4], (PairAction::Compare, None));
    }

    #[test]
    fn i369_una_remota_no_es_destino_de_rebase_ni_de_merge() {
        let target = BranchRef::remote("origin", "origin/develop");
        let all = pair_actions(&feature(), &target, Some("feature/x"), true);
        assert_eq!(all[0], (PairAction::Merge, Some(PairBlocker::RemoteTarget)));
        assert_eq!(
            all[1],
            (PairAction::Rebase, Some(PairBlocker::RemoteTarget))
        );
        assert_eq!(all[3], (PairAction::CreatePr, None));
        assert_eq!(all[4], (PairAction::Compare, None));
        let hint = drop_hint(&feature(), &target, Some("feature/x"), true);
        assert!(hint.valid, "comparar o crear PR siguen disponibles");
        assert_eq!(hint.reason, Some(PairBlocker::RemoteTarget));
    }

    #[test]
    fn i369_una_remota_se_puede_integrar_pero_no_mover() {
        let source = BranchRef::remote("origin", "origin/feature/x");
        let all = pair_actions(&source, &develop(), Some("develop"), false);
        assert_eq!(all[0], (PairAction::Merge, None));
        assert_eq!(
            all[1],
            (PairAction::Rebase, Some(PairBlocker::RemoteSource))
        );
    }

    #[test]
    fn i369_el_selector_explica_antes_de_elegir_lo_que_depende_del_origen() {
        assert_eq!(
            source_blocker(PairAction::Rebase, &feature(), Some("develop")),
            Some(PairBlocker::NeedsCheckout("feature/x".into()))
        );
        assert_eq!(
            source_blocker(PairAction::Rebase, &feature(), Some("feature/x")),
            None
        );
        assert_eq!(
            source_blocker(PairAction::Merge, &feature(), Some("develop")),
            None
        );
        let remote = BranchRef::remote("origin", "origin/x");
        assert_eq!(
            source_blocker(PairAction::InteractiveRebase, &remote, None),
            Some(PairBlocker::RemoteSource)
        );
    }

    #[test]
    fn i369_nombre_sin_remoto_para_la_pr() {
        assert_eq!(
            BranchRef::remote("origin", "origin/feature/x").plain_name(),
            "feature/x"
        );
        assert_eq!(feature().plain_name(), "feature/x");
        assert_eq!(
            BranchRef::remote("upstream", "otro/x").plain_name(),
            "otro/x"
        );
    }
}
