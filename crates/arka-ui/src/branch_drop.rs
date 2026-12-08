//! F-02.6: arrastrar una rama del grafo y soltarla sobre otra rama o commit.
//!
//! Como en los clientes de escritorio, al soltar se abre un menú con las operaciones
//! posibles (fast-forward, merge, rebase, reset). Git integra siempre en la rama actual,
//! así que cada opción indica si se puede hacer ya o qué rama hay que tener en checkout.
//! Sin DOM: el grafo solo traduce el gesto a [`DragRef`] + [`DropTarget`] y pinta esto.

/// Rama que se arrastra (la etiqueta de la columna «Rama / Tag»).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragRef {
    pub name: String,
    /// Commit al que apunta la rama.
    pub hash: String,
    /// Rama remota (`origin/main`): se puede integrar, pero no mover.
    pub remote: bool,
}

/// Fila sobre la que se suelta: su commit y, si tiene, la primera rama local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropTarget {
    pub hash: String,
    pub branch: Option<String>,
}

/// Operación que ofrece el menú de soltar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropOp {
    /// `git merge --ff-only source` estando en `branch`.
    FastForward { branch: String, to: String },
    /// `git merge source` estando en `into`.
    Merge { source: String, into: String },
    /// Rebase de `branch` (la actual) sobre `onto` (rama o commit).
    Rebase { branch: String, onto: String },
    /// Reset de `branch` (la actual) al commit `to`.
    Reset { branch: String, to: String },
}

/// Opción del menú: la operación y, si hoy no se puede, la rama que hay que tener en checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropOption {
    pub op: DropOp,
    pub needs_checkout: Option<String>,
}

impl DropOption {
    pub fn enabled(&self) -> bool {
        self.needs_checkout.is_none()
    }
}

fn option(op: DropOp, branch: &str, current: Option<&str>) -> DropOption {
    DropOption {
        op,
        needs_checkout: (current != Some(branch)).then(|| branch.to_string()),
    }
}

/// Opciones al soltar `source` sobre `target` con `current` en checkout.
/// Vacío si se suelta sobre sí misma o sobre su propio commit sin otra rama.
pub fn drop_options(
    source: &DragRef,
    target: &DropTarget,
    current: Option<&str>,
) -> Vec<DropOption> {
    if target.branch.as_deref() == Some(source.name.as_str()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(branch) = &target.branch {
        if target.hash != source.hash {
            out.push(option(
                DropOp::FastForward {
                    branch: branch.clone(),
                    to: source.name.clone(),
                },
                branch,
                current,
            ));
        }
        out.push(option(
            DropOp::Merge {
                source: source.name.clone(),
                into: branch.clone(),
            },
            branch,
            current,
        ));
    }
    if !source.remote && target.hash != source.hash {
        let onto = target.branch.clone().unwrap_or_else(|| target.hash.clone());
        out.push(option(
            DropOp::Rebase {
                branch: source.name.clone(),
                onto,
            },
            &source.name,
            current,
        ));
        out.push(option(
            DropOp::Reset {
                branch: source.name.clone(),
                to: target.hash.clone(),
            },
            &source.name,
            current,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(name: &str, hash: &str) -> DragRef {
        DragRef {
            name: name.into(),
            hash: hash.into(),
            remote: false,
        }
    }

    fn onto(hash: &str, branch: Option<&str>) -> DropTarget {
        DropTarget {
            hash: hash.into(),
            branch: branch.map(Into::into),
        }
    }

    fn ops(options: &[DropOption]) -> Vec<(DropOp, bool)> {
        options
            .iter()
            .map(|o| (o.op.clone(), o.enabled()))
            .collect()
    }

    #[test]
    fn soltar_la_rama_actual_sobre_otra_ofrece_las_cuatro_operaciones() {
        let options = drop_options(
            &local("main", "aaa"),
            &onto("bbb", Some("feature/arka-db")),
            Some("main"),
        );
        assert_eq!(
            ops(&options),
            vec![
                (
                    DropOp::FastForward {
                        branch: "feature/arka-db".into(),
                        to: "main".into()
                    },
                    false
                ),
                (
                    DropOp::Merge {
                        source: "main".into(),
                        into: "feature/arka-db".into()
                    },
                    false
                ),
                (
                    DropOp::Rebase {
                        branch: "main".into(),
                        onto: "feature/arka-db".into()
                    },
                    true
                ),
                (
                    DropOp::Reset {
                        branch: "main".into(),
                        to: "bbb".into()
                    },
                    true
                ),
            ]
        );
    }

    #[test]
    fn integrar_en_otra_rama_pide_hacer_checkout_de_ella() {
        let options = drop_options(
            &local("main", "aaa"),
            &onto("bbb", Some("feature/arka-db")),
            Some("main"),
        );
        assert_eq!(
            options[1].needs_checkout.as_deref(),
            Some("feature/arka-db")
        );
    }

    #[test]
    fn soltar_otra_rama_sobre_la_actual_permite_merge_y_fast_forward() {
        let options = drop_options(
            &local("feature/arka-db", "bbb"),
            &onto("aaa", Some("main")),
            Some("main"),
        );
        let enabled: Vec<bool> = options.iter().map(DropOption::enabled).collect();
        assert_eq!(enabled, vec![true, true, false, false]);
        assert_eq!(
            options[2].needs_checkout.as_deref(),
            Some("feature/arka-db")
        );
    }

    #[test]
    fn soltar_sobre_un_commit_sin_rama_solo_ofrece_rebase_y_reset() {
        let options = drop_options(&local("main", "aaa"), &onto("ccc", None), Some("main"));
        assert_eq!(
            ops(&options),
            vec![
                (
                    DropOp::Rebase {
                        branch: "main".into(),
                        onto: "ccc".into()
                    },
                    true
                ),
                (
                    DropOp::Reset {
                        branch: "main".into(),
                        to: "ccc".into()
                    },
                    true
                ),
            ]
        );
    }

    #[test]
    fn una_rama_remota_se_integra_pero_no_se_mueve() {
        let source = DragRef {
            name: "origin/main".into(),
            hash: "aaa".into(),
            remote: true,
        };
        let options = drop_options(&source, &onto("bbb", Some("main")), Some("main"));
        assert!(
            options
                .iter()
                .all(|o| matches!(o.op, DropOp::FastForward { .. } | DropOp::Merge { .. }))
        );
        assert_eq!(options.len(), 2);
    }

    #[test]
    fn soltar_sobre_si_misma_no_hace_nada() {
        let options = drop_options(
            &local("main", "aaa"),
            &onto("aaa", Some("main")),
            Some("main"),
        );
        assert!(options.is_empty());
    }

    #[test]
    fn dos_ramas_en_el_mismo_commit_solo_ofrecen_merge() {
        let options = drop_options(
            &local("main", "aaa"),
            &onto("aaa", Some("develop")),
            Some("develop"),
        );
        assert_eq!(
            ops(&options),
            vec![(
                DropOp::Merge {
                    source: "main".into(),
                    into: "develop".into()
                },
                true
            )]
        );
    }
}
