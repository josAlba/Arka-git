//! Integración de ramas (F-06): estrategias, reset, plan de rebase y parser de `merge-tree`.
//!
//! Todo el razonamiento es puro: la UI valida con las mismas reglas que ejecuta el backend.

use arka_contract::{MergeStrategyDto, RebaseActionDto, ResetKindDto};
use serde::{Deserialize, Serialize};

use crate::shared::{AppResult, fail};

/// Estrategia de merge (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeStrategy {
    FfOnly,
    NoFf,
    Squash,
}

impl MergeStrategy {
    pub fn from_dto(dto: MergeStrategyDto) -> Self {
        match dto {
            MergeStrategyDto::FfOnly => Self::FfOnly,
            MergeStrategyDto::NoFf => Self::NoFf,
            MergeStrategyDto::Squash => Self::Squash,
        }
    }

    pub fn to_dto(self) -> MergeStrategyDto {
        match self {
            Self::FfOnly => MergeStrategyDto::FfOnly,
            Self::NoFf => MergeStrategyDto::NoFf,
            Self::Squash => MergeStrategyDto::Squash,
        }
    }

    pub fn flag(self) -> &'static str {
        match self {
            Self::FfOnly => "--ff-only",
            Self::NoFf => "--no-ff",
            Self::Squash => "--squash",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FfOnly => "Solo avance rápido (--ff-only)",
            Self::NoFf => "Crear commit de merge (--no-ff)",
            Self::Squash => "Aplanar en un commit (--squash)",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::FfOnly => {
                "Si la rama destino no puede avanzar en línea recta, git lo rechaza. Historial lineal."
            }
            Self::NoFf => {
                "Crea siempre un commit de merge, aunque el avance rápido sea posible. Conserva el contexto."
            }
            Self::Squash => {
                "Junta todos los commits del origen en un único cambio sin commit; revisa y confirma tú."
            }
        }
    }
}

/// Tipo de reset (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResetKind {
    Soft,
    Mixed,
    Hard,
}

impl ResetKind {
    pub fn from_dto(dto: ResetKindDto) -> Self {
        match dto {
            ResetKindDto::Soft => Self::Soft,
            ResetKindDto::Mixed => Self::Mixed,
            ResetKindDto::Hard => Self::Hard,
        }
    }

    pub fn flag(self) -> &'static str {
        match self {
            Self::Soft => "--soft",
            Self::Mixed => "--mixed",
            Self::Hard => "--hard",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Soft => "Soft",
            Self::Mixed => "Mixed",
            Self::Hard => "Hard",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::Soft => "Mueve HEAD y deja todos los cambios en el índice (staged).",
            Self::Mixed => {
                "Mueve HEAD y deja los cambios sin preparar (unestaged). Es el modo por defecto."
            }
            Self::Hard => {
                "Mueve HEAD y descarta el índice y los cambios del árbol de trabajo. Es irreversible."
            }
        }
    }

    pub fn moves_head(self) -> bool {
        true
    }

    pub fn keeps_index(self) -> bool {
        matches!(self, Self::Soft)
    }

    pub fn keeps_worktree(self) -> bool {
        !matches!(self, Self::Hard)
    }

    pub fn is_destructive(self) -> bool {
        matches!(self, Self::Hard)
    }
}

/// Acción de un commit dentro del rebase interactivo (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebaseAction {
    Pick,
    Reword,
    Squash,
    Fixup,
    Drop,
}

impl RebaseAction {
    pub fn from_dto(dto: RebaseActionDto) -> Self {
        match dto {
            RebaseActionDto::Pick => Self::Pick,
            RebaseActionDto::Reword => Self::Reword,
            RebaseActionDto::Squash => Self::Squash,
            RebaseActionDto::Fixup => Self::Fixup,
            RebaseActionDto::Drop => Self::Drop,
        }
    }

    pub fn to_dto(self) -> RebaseActionDto {
        match self {
            Self::Pick => RebaseActionDto::Pick,
            Self::Reword => RebaseActionDto::Reword,
            Self::Squash => RebaseActionDto::Squash,
            Self::Fixup => RebaseActionDto::Fixup,
            Self::Drop => RebaseActionDto::Drop,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pick => "Pick",
            Self::Reword => "Reword",
            Self::Squash => "Squash",
            Self::Fixup => "Fixup",
            Self::Drop => "Drop",
        }
    }

    /// Squash y fixup se funden en el commit anterior.
    pub fn absorbs_into_previous(self) -> bool {
        matches!(self, Self::Squash | Self::Fixup)
    }

    pub fn is_drop(self) -> bool {
        matches!(self, Self::Drop)
    }
}

/// Un paso del plan tal y como llega del usuario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebaseStep {
    pub hash: String,
    pub action: RebaseAction,
    /// Nuevo mensaje para `reword`; si falta, se conserva el original.
    pub message: Option<String>,
}

impl RebaseStep {
    pub fn new(hash: impl Into<String>, action: RebaseAction) -> Self {
        Self {
            hash: hash.into(),
            action,
            message: None,
        }
    }

    pub fn reword(hash: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            hash: hash.into(),
            action: RebaseAction::Reword,
            message: Some(message.into()),
        }
    }
}

/// Plan de rebase ya validado: orden de aplicación y acciones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebasePlan {
    steps: Vec<RebaseStep>,
}

fn valid_hash(raw: &str) -> bool {
    let h = raw.trim();
    !h.is_empty() && !h.starts_with('-') && !h.chars().any(char::is_whitespace)
}

impl RebasePlan {
    /// Valida el plan. La UI y el backend comparten estas reglas (una sola fuente de verdad).
    pub fn new(steps: Vec<RebaseStep>) -> AppResult<Self> {
        if steps.is_empty() {
            return fail(
                "rebase.empty-plan",
                "El plan de rebase no puede estar vacío.",
            );
        }
        let mut has_absorbing_commit = false;
        for (index, step) in steps.iter().enumerate() {
            if !valid_hash(&step.hash) {
                return fail(
                    "rebase.invalid-hash",
                    format!(
                        "Commit no válido en la posición {}: {}",
                        index + 1,
                        step.hash
                    ),
                );
            }
            if step.action.absorbs_into_previous() && !has_absorbing_commit {
                return fail(
                    "rebase.no-previous",
                    format!(
                        "«{}» no tiene un commit anterior que lo absorba: el primero debe ser pick, reword o drop de otro commit.",
                        step.action.label()
                    ),
                );
            }
            if !step.action.is_drop() {
                has_absorbing_commit = true;
            }
        }
        if !has_absorbing_commit {
            return fail(
                "rebase.all-dropped",
                "No puedes descartar todos los commits: el rebase dejaría la rama sin cambios propios.",
            );
        }
        Ok(Self { steps })
    }

    pub fn steps(&self) -> &[RebaseStep] {
        &self.steps
    }

    /// Pasos que de verdad se aplican (sin los `drop`), en orden.
    pub fn effective(&self) -> impl Iterator<Item = &RebaseStep> {
        self.steps.iter().filter(|s| !s.action.is_drop())
    }

    pub fn effective_len(&self) -> usize {
        self.effective().count()
    }
}

/// Archivos en conflicto previstos por `git merge-tree --write-tree --name-only`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeTreePreview {
    pub conflicted_files: Vec<String>,
}

impl MergeTreePreview {
    /// El primer registro es el árbol resultante; los siguientes, rutas en conflicto.
    /// Con `--no-messages` git no imprime nada más. Se deduplican conservando el orden.
    ///
    /// Con `-z` (#415) los registros terminan en `NUL` y las rutas llegan tal cual (espacios,
    /// comillas, tildes o saltos de línea); sin `-z`, una por línea.
    pub fn parse(output: &str) -> Self {
        let records: Vec<&str> = if output.contains('\0') {
            output.split('\0').collect()
        } else {
            output.lines().map(str::trim).collect()
        };
        let mut conflicted_files: Vec<String> = Vec::new();
        for path in records.into_iter().skip(1) {
            if path.is_empty() || conflicted_files.iter().any(|p| p == path) {
                continue;
            }
            conflicted_files.push(path.to_string());
        }
        Self { conflicted_files }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(hash: &str) -> RebaseStep {
        RebaseStep::new(hash, RebaseAction::Pick)
    }

    #[test]
    fn f_06_las_estrategias_de_merge_explican_su_efecto_y_su_flag() {
        assert_eq!(MergeStrategy::FfOnly.flag(), "--ff-only");
        assert_eq!(MergeStrategy::NoFf.flag(), "--no-ff");
        assert_eq!(MergeStrategy::Squash.flag(), "--squash");
        for strategy in [
            MergeStrategy::FfOnly,
            MergeStrategy::NoFf,
            MergeStrategy::Squash,
        ] {
            assert!(!strategy.explanation().is_empty());
            assert_eq!(MergeStrategy::from_dto(strategy.to_dto()), strategy);
        }
    }

    #[test]
    fn f_06_reset_explica_que_conserva_cada_modo() {
        assert!(ResetKind::Soft.keeps_index());
        assert!(ResetKind::Soft.keeps_worktree());
        assert!(!ResetKind::Mixed.keeps_index());
        assert!(ResetKind::Mixed.keeps_worktree());
        assert!(!ResetKind::Hard.keeps_index());
        assert!(!ResetKind::Hard.keeps_worktree());
        assert!(ResetKind::Hard.is_destructive());
        assert!(!ResetKind::Soft.is_destructive());
        assert_eq!(ResetKind::Hard.flag(), "--hard");
    }

    #[test]
    fn f_06_un_plan_valido_conserva_el_orden_y_descarta_los_drop() {
        let plan = RebasePlan::new(vec![
            pick("a"),
            RebaseStep::new("b", RebaseAction::Drop),
            RebaseStep::new("c", RebaseAction::Squash),
            RebaseStep::reword("d", "nuevo mensaje"),
            RebaseStep::new("e", RebaseAction::Fixup),
        ])
        .unwrap();
        assert_eq!(plan.steps().len(), 5);
        assert_eq!(plan.effective_len(), 4);
        assert_eq!(
            plan.effective()
                .map(|s| s.hash.as_str())
                .collect::<Vec<_>>(),
            ["a", "c", "d", "e"]
        );
        assert_eq!(plan.steps()[3].message.as_deref(), Some("nuevo mensaje"));
    }

    #[test]
    fn f_06_un_plan_vacio_falla() {
        let e = RebasePlan::new(vec![]).unwrap_err();
        assert_eq!(e.code, "rebase.empty-plan");
    }

    #[test]
    fn f_06_el_primer_paso_no_puede_ser_squash_ni_fixup() {
        for action in [RebaseAction::Squash, RebaseAction::Fixup] {
            let e = RebasePlan::new(vec![
                RebaseStep::new("a", action),
                RebaseStep::new("b", RebaseAction::Pick),
            ])
            .unwrap_err();
            assert_eq!(e.code, "rebase.no-previous");
        }
    }

    #[test]
    fn f_06_squash_tras_un_drop_tampoco_tiene_commit_que_lo_absorba() {
        let e = RebasePlan::new(vec![
            RebaseStep::new("a", RebaseAction::Drop),
            RebaseStep::new("b", RebaseAction::Squash),
        ])
        .unwrap_err();
        assert_eq!(e.code, "rebase.no-previous");
        // Con un pick antes del drop sí hay commit que absorbe.
        assert!(
            RebasePlan::new(vec![
                pick("a"),
                RebaseStep::new("b", RebaseAction::Drop),
                RebaseStep::new("c", RebaseAction::Squash),
            ])
            .is_ok()
        );
    }

    #[test]
    fn f_06_no_se_puede_descartar_todo_el_plan() {
        let e = RebasePlan::new(vec![
            RebaseStep::new("a", RebaseAction::Drop),
            RebaseStep::new("b", RebaseAction::Drop),
        ])
        .unwrap_err();
        assert_eq!(e.code, "rebase.all-dropped");
    }

    #[test]
    fn f_06_los_hashes_invalidos_se_rechazan() {
        for bad in ["", "  ", "-x", "a b"] {
            let e = RebasePlan::new(vec![pick(bad)]).unwrap_err();
            assert_eq!(e.code, "rebase.invalid-hash", "{bad:?}");
        }
    }

    #[test]
    fn f_06_parsea_los_conflictos_de_merge_tree() {
        let output = "2a1675367548fe49ffde80d55e0a18dd4a065be3\na.txt\nsrc/b.rs\na.txt\n";
        let preview = MergeTreePreview::parse(output);
        assert_eq!(preview.conflicted_files, ["a.txt", "src/b.rs"]);
        // Un merge limpio solo imprime el árbol.
        assert!(
            MergeTreePreview::parse("4b25785\n")
                .conflicted_files
                .is_empty()
        );
        assert!(MergeTreePreview::parse("").conflicted_files.is_empty());
    }

    /// #415 (auditoría, hallazgo 4): `merge-tree -z` con rutas raras, sin recortes ni comillas.
    #[test]
    fn audit_415_parsea_merge_tree_con_z() {
        let output = "2a1675367548fe49ffde80d55e0a18dd4a065be3\0 lead.txt \0comillas \"x\".rs\0tildes ñ.md\0salto\nlinea.rs\0 lead.txt \0";
        assert_eq!(
            MergeTreePreview::parse(output).conflicted_files,
            [
                " lead.txt ",
                "comillas \"x\".rs",
                "tildes ñ.md",
                "salto\nlinea.rs"
            ]
        );
        assert!(
            MergeTreePreview::parse("4b25785\0")
                .conflicted_files
                .is_empty()
        );
    }
}
