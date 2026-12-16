//! F-07.6: reglas puras del Conflict Wizard (paso de la operación y significado de los lados).

use arka_contract::RepoOperation;

/// Posición del commit que se aplica dentro de una operación de varios pasos («commit 3/7»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationStep {
    current: u32,
    total: u32,
}

impl OperationStep {
    /// Solo es válido un paso `1 ≤ current ≤ total`; lo demás (marcadores a medio escribir,
    /// contadores corruptos) se descarta en vez de mostrar un «commit 0/0».
    pub fn new(current: u32, total: u32) -> Option<Self> {
        (current >= 1 && current <= total).then_some(Self { current, total })
    }

    /// Lee los contadores tal como git los deja en `.git` (`msgnum`/`end`, `next`/`last`).
    pub fn parse(current: &str, total: &str) -> Option<Self> {
        Self::new(current.trim().parse().ok()?, total.trim().parse().ok()?)
    }

    pub fn current(self) -> u32 {
        self.current
    }

    pub fn total(self) -> u32 {
        self.total
    }
}

/// En un rebase git reaplica tus commits sobre la base nueva: `HEAD` («ours») es la base y el
/// commit que entra («theirs») es el tuyo, al revés que en un merge, cherry-pick, revert o am.
pub fn sides_swapped(operation: Option<RepoOperation>) -> bool {
    matches!(operation, Some(RepoOperation::Rebase))
}

/// Operaciones que admiten «Saltar» el commit en conflicto (igual que el banner, F-07.1).
pub fn can_skip(operation: Option<RepoOperation>) -> bool {
    matches!(operation, Some(RepoOperation::Rebase | RepoOperation::Am))
}

/// Rama legible a partir de `head-name` (`refs/heads/x` → `x`); `detached HEAD` no es rama.
pub fn branch_from_head_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let name = name.strip_prefix("refs/heads/").unwrap_or(name);
    (!name.is_empty() && name != "detached HEAD").then(|| name.to_string())
}

/// Rama que entra en un merge según la primera línea de `MERGE_MSG`
/// (`Merge branch 'x'`, `Merge remote-tracking branch 'origin/x'`, `Merge tag 'v1'`…).
pub fn merge_source_from_message(message: &str) -> Option<String> {
    let first = message.lines().next()?.trim();
    let rest = first.strip_prefix("Merge ")?;
    let start = rest.find('\'')? + 1;
    let len = rest[start..].find('\'')?;
    let name = &rest[start..start + len];
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_07_6_el_paso_solo_es_valido_dentro_del_rango() {
        let step = OperationStep::new(3, 7).unwrap();
        assert_eq!((step.current(), step.total()), (3, 7));
        assert_eq!(OperationStep::new(7, 7).map(|s| s.current()), Some(7));
        assert!(OperationStep::new(0, 7).is_none());
        assert!(OperationStep::new(8, 7).is_none());
        assert!(OperationStep::new(0, 0).is_none());
    }

    #[test]
    fn f_07_6_el_paso_se_lee_de_los_contadores_de_git() {
        assert_eq!(
            OperationStep::parse("3\n", " 7\n"),
            OperationStep::new(3, 7)
        );
        assert!(OperationStep::parse("x", "7").is_none());
        assert!(OperationStep::parse("", "").is_none());
    }

    #[test]
    fn f_07_6_solo_el_rebase_invierte_nuestro_y_suyo() {
        assert!(sides_swapped(Some(RepoOperation::Rebase)));
        for op in [
            RepoOperation::Merge,
            RepoOperation::CherryPick,
            RepoOperation::Revert,
            RepoOperation::Am,
        ] {
            assert!(!sides_swapped(Some(op)), "{op:?}");
        }
        assert!(!sides_swapped(None));
    }

    #[test]
    fn f_07_6_saltar_solo_en_rebase_y_am() {
        assert!(can_skip(Some(RepoOperation::Rebase)));
        assert!(can_skip(Some(RepoOperation::Am)));
        assert!(!can_skip(Some(RepoOperation::Merge)));
        assert!(!can_skip(None));
    }

    #[test]
    fn f_07_6_la_rama_sale_de_head_name() {
        assert_eq!(
            branch_from_head_name("refs/heads/feature/x\n").as_deref(),
            Some("feature/x")
        );
        assert_eq!(branch_from_head_name("detached HEAD"), None);
        assert_eq!(branch_from_head_name(""), None);
    }

    #[test]
    fn f_07_6_la_rama_que_entra_sale_de_merge_msg() {
        assert_eq!(
            merge_source_from_message("Merge branch 'feature'\n\n# Conflicts:\n").as_deref(),
            Some("feature")
        );
        assert_eq!(
            merge_source_from_message("Merge remote-tracking branch 'origin/dev' into main")
                .as_deref(),
            Some("origin/dev")
        );
        assert_eq!(
            merge_source_from_message("Merge tag 'v1.0'").as_deref(),
            Some("v1.0")
        );
        assert_eq!(
            merge_source_from_message("Merge commit 'abc'").as_deref(),
            Some("abc")
        );
        assert_eq!(merge_source_from_message("feat: algo"), None);
        assert_eq!(merge_source_from_message(""), None);
    }
}
