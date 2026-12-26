//! F-25.2: diario de operaciones de Arka y decisión pura de cómo deshacer la última.
//!
//! El diario guarda el estado de las referencias **antes y después** de cada operación de
//! historia lanzada desde Arka. Así deshacer no depende de adivinar a partir del reflog:
//! basta comparar el estado actual con el `después` registrado y volver al `antes`.

use arka_contract::{
    JournalEntryDto, JournalOperationDto, UndoActionDto, UndoBlockDto, UndoPlanDto, UndoWarningDto,
};
use serde::{Deserialize, Serialize};

use super::ResetKind;

/// Entradas que se conservan como máximo (entre todos los repositorios).
pub const JOURNAL_CAPACITY: usize = 200;

/// Operación registrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JournalOperation {
    Commit,
    Amend,
    Reset,
    Rebase,
    Merge,
    Checkout,
    DeleteBranch,
    Restore,
}

impl JournalOperation {
    pub fn to_dto(self) -> JournalOperationDto {
        match self {
            Self::Commit => JournalOperationDto::Commit,
            Self::Amend => JournalOperationDto::Amend,
            Self::Reset => JournalOperationDto::Reset,
            Self::Rebase => JournalOperationDto::Rebase,
            Self::Merge => JournalOperationDto::Merge,
            Self::Checkout => JournalOperationDto::Checkout,
            Self::DeleteBranch => JournalOperationDto::DeleteBranch,
            Self::Restore => JournalOperationDto::Restore,
        }
    }
}

/// F-05 (#407): hash de una rama seguida en un borrado en lote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchTip {
    pub name: String,
    /// Hash de la rama; `None` si no existe en ese instante.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// Estado de las referencias en un instante: rama actual, HEAD y, opcionalmente, una rama
/// concreta afectada por la operación (destino del merge, rama borrada…) o varias (lote).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefSnapshot {
    /// Rama actual; `None` con HEAD separado.
    #[serde(default)]
    pub branch: Option<String>,
    /// Hash de HEAD; `None` en un repositorio sin commits.
    #[serde(default)]
    pub head: Option<String>,
    /// Hash de la rama seguida; `None` si no existe.
    #[serde(default)]
    pub tracked: Option<String>,
    /// F-05 (#407): ramas afectadas por un borrado en lote (nombre y hash antes/después).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracked_branches: Vec<BranchTip>,
}

/// Una operación del diario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub id: u64,
    pub repo: String,
    pub operation: JournalOperation,
    /// ISO 8601.
    pub at: String,
    pub description: String,
    /// Rama seguida además de HEAD (merge, borrado de rama, restauración de una rama).
    #[serde(default)]
    pub tracked_branch: Option<String>,
    pub before: RefSnapshot,
    pub after: RefSnapshot,
    /// Tipo de reset, que decide cómo se deshace; `None` en otras operaciones y en entradas de
    /// versiones anteriores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset: Option<ResetKind>,
    #[serde(default)]
    pub undone: bool,
}

impl JournalEntry {
    /// `true` si la operación cambió alguna referencia (si no, no merece registro).
    pub fn changed_refs(&self) -> bool {
        self.before != self.after
    }

    pub fn to_dto(&self) -> JournalEntryDto {
        let batch =
            !self.before.tracked_branches.is_empty() || !self.after.tracked_branches.is_empty();
        let (branch, before, after) = if batch {
            (None, None, None)
        } else {
            match &self.tracked_branch {
                Some(b) => (
                    Some(b.clone()),
                    self.before.tracked.clone(),
                    self.after.tracked.clone(),
                ),
                None => (
                    self.after.branch.clone().or(self.before.branch.clone()),
                    self.before.head.clone(),
                    self.after.head.clone(),
                ),
            }
        };
        JournalEntryDto {
            id: self.id,
            operation: self.operation.to_dto(),
            at: self.at.clone(),
            description: self.description.clone(),
            branch,
            before,
            after,
        }
    }
}

/// Diario persistente (un documento JSON para todos los repositorios).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationJournal {
    #[serde(default)]
    pub entries: Vec<JournalEntry>,
    #[serde(default)]
    pub next_id: u64,
}

impl OperationJournal {
    /// Añade la entrada con un id nuevo y recorta las más antiguas. Devuelve el id.
    pub fn record(&mut self, mut entry: JournalEntry) -> u64 {
        self.next_id += 1;
        entry.id = self.next_id;
        self.entries.push(entry);
        if self.entries.len() > JOURNAL_CAPACITY {
            let extra = self.entries.len() - JOURNAL_CAPACITY;
            self.entries.drain(..extra);
        }
        self.next_id
    }

    /// Última operación sin deshacer del repositorio.
    pub fn last_for(&self, repo: &str) -> Option<&JournalEntry> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.repo == repo && !e.undone)
    }

    pub fn mark_undone(&mut self, id: u64) -> bool {
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(e) => {
                e.undone = true;
                true
            }
            None => false,
        }
    }
}

/// Estado del árbol de trabajo relevante para decidir si es seguro deshacer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorkState {
    pub dirty: bool,
    pub in_progress: bool,
    pub conflicts: bool,
}

/// Acción concreta que deshace la operación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoAction {
    ResetSoft { to: String },
    ResetMixed { to: String },
    ResetKeep { to: String },
    Checkout { reference: String },
    RecreateBranch { name: String, at: String },
    RecreateBranches { branches: Vec<(String, String)> },
    MoveBranch { name: String, to: String },
}

fn short(hash: &str) -> &str {
    hash.get(..7).unwrap_or(hash)
}

impl UndoAction {
    pub fn to_dto(&self) -> UndoActionDto {
        match self {
            Self::ResetSoft { .. } => UndoActionDto::ResetSoft,
            Self::ResetMixed { .. } | Self::ResetKeep { .. } => UndoActionDto::ResetKeep,
            Self::Checkout { .. } => UndoActionDto::Checkout,
            Self::RecreateBranch { .. } => UndoActionDto::RecreateBranch,
            Self::RecreateBranches { .. } => UndoActionDto::RecreateBranches,
            Self::MoveBranch { .. } => UndoActionDto::MoveBranch,
        }
    }

    pub fn target(&self) -> Option<&str> {
        match self {
            Self::ResetSoft { to }
            | Self::ResetMixed { to }
            | Self::ResetKeep { to }
            | Self::MoveBranch { to, .. } => Some(to),
            Self::Checkout { reference } => Some(reference),
            Self::RecreateBranch { at, .. } => Some(at),
            Self::RecreateBranches { .. } => None,
        }
    }

    pub fn branch(&self) -> Option<&str> {
        match self {
            Self::RecreateBranch { name, .. } | Self::MoveBranch { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Comando git equivalente para la vista previa del wizard.
    pub fn command(&self) -> String {
        match self {
            Self::ResetSoft { to } => format!("git reset --soft {}", short(to)),
            Self::ResetMixed { to } => format!("git reset --mixed {}", short(to)),
            Self::ResetKeep { to } => format!("git reset --keep {}", short(to)),
            Self::Checkout { reference } => format!("git checkout {reference}"),
            Self::RecreateBranch { name, at } => format!("git branch {name} {}", short(at)),
            Self::RecreateBranches { branches } => branches
                .iter()
                .map(|(name, at)| format!("git branch {name} {}", short(at)))
                .collect::<Vec<_>>()
                .join("\n"),
            Self::MoveBranch { name, to } => format!("git branch -f {name} {}", short(to)),
        }
    }
}

/// Plan para deshacer: acción y avisos, o el motivo del bloqueo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoPlan {
    pub action: Option<UndoAction>,
    pub warnings: Vec<UndoWarningDto>,
    pub blocked: Option<UndoBlockDto>,
}

impl UndoPlan {
    fn blocked(reason: UndoBlockDto) -> Self {
        Self {
            action: None,
            warnings: Vec::new(),
            blocked: Some(reason),
        }
    }

    fn act(action: UndoAction, warnings: Vec<UndoWarningDto>) -> Self {
        Self {
            action: Some(action),
            warnings,
            blocked: None,
        }
    }

    pub fn to_dto(&self, entry: Option<&JournalEntry>) -> UndoPlanDto {
        UndoPlanDto {
            entry: entry.map(JournalEntry::to_dto),
            action: self.action.as_ref().map(UndoAction::to_dto),
            target: self
                .action
                .as_ref()
                .and_then(|a| a.target())
                .map(str::to_string),
            branch: self
                .action
                .as_ref()
                .and_then(|a| a.branch().map(str::to_string)),
            command: self.action.as_ref().map(UndoAction::command),
            warnings: self.warnings.clone(),
            blocked: self.blocked,
        }
    }
}

/// Decide cómo deshacer `entry` a la vista del estado actual (`current` sigue la misma rama
/// que la entrada). Nunca propone `--hard`: los commits usan `--soft`, los reset soft y mixed su
/// inverso y el resto `--keep`.
pub fn plan_undo(entry: Option<&JournalEntry>, current: &RefSnapshot, work: WorkState) -> UndoPlan {
    let Some(entry) = entry else {
        return UndoPlan::blocked(UndoBlockDto::NothingToUndo);
    };
    if work.conflicts {
        return UndoPlan::blocked(UndoBlockDto::Conflicts);
    }
    if work.in_progress {
        return UndoPlan::blocked(UndoBlockDto::OperationInProgress);
    }
    let dirty = if work.dirty {
        vec![UndoWarningDto::DirtyTree]
    } else {
        Vec::new()
    };
    let head_unchanged = current.head == entry.after.head && current.branch == entry.after.branch;

    match entry.operation {
        JournalOperation::Commit | JournalOperation::Amend => {
            let Some(before) = entry.before.head.clone() else {
                return UndoPlan::blocked(UndoBlockDto::InitialCommit);
            };
            if !head_unchanged {
                return UndoPlan::blocked(UndoBlockDto::HeadMoved);
            }
            // `--soft` devuelve los cambios del commit al índice: nada se pierde.
            UndoPlan::act(UndoAction::ResetSoft { to: before }, Vec::new())
        }
        JournalOperation::Checkout => {
            if !head_unchanged {
                return UndoPlan::blocked(UndoBlockDto::HeadMoved);
            }
            let reference = entry
                .before
                .branch
                .clone()
                .or_else(|| entry.before.head.clone());
            match reference {
                Some(reference) => UndoPlan::act(UndoAction::Checkout { reference }, dirty),
                None => UndoPlan::blocked(UndoBlockDto::NothingToUndo),
            }
        }
        JournalOperation::DeleteBranch => {
            let batch = !entry.before.tracked_branches.is_empty()
                || !entry.after.tracked_branches.is_empty();
            if batch {
                let mut branches = Vec::new();
                for before in &entry.before.tracked_branches {
                    let Some(at) = before.hash.as_deref() else {
                        continue;
                    };
                    let after = entry
                        .after
                        .tracked_branches
                        .iter()
                        .find(|b| b.name == before.name)
                        .and_then(|b| b.hash.as_deref());
                    if after.is_some() {
                        continue;
                    }
                    if let Some(existing) = current
                        .tracked_branches
                        .iter()
                        .find(|c| c.name == before.name)
                        && existing.hash.is_some()
                    {
                        if existing.hash.as_deref() == Some(at) {
                            continue;
                        }
                        return UndoPlan::blocked(UndoBlockDto::BranchExists);
                    }
                    branches.push((before.name.clone(), at.to_string()));
                }
                if branches.is_empty() {
                    return UndoPlan::blocked(UndoBlockDto::NothingToUndo);
                }
                return UndoPlan::act(UndoAction::RecreateBranches { branches }, Vec::new());
            }
            let (Some(name), Some(at)) =
                (entry.tracked_branch.clone(), entry.before.tracked.clone())
            else {
                return UndoPlan::blocked(UndoBlockDto::NothingToUndo);
            };
            if current.tracked.is_some() {
                return UndoPlan::blocked(UndoBlockDto::BranchExists);
            }
            UndoPlan::act(UndoAction::RecreateBranch { name, at }, Vec::new())
        }
        JournalOperation::Reset
        | JournalOperation::Rebase
        | JournalOperation::Merge
        | JournalOperation::Restore => match &entry.tracked_branch {
            // La operación movió una rama concreta (merge sobre un destino, restaurar una rama).
            Some(name) => {
                let Some(before) = entry.before.tracked.clone() else {
                    return UndoPlan::blocked(UndoBlockDto::NothingToUndo);
                };
                if current.tracked != entry.after.tracked {
                    return UndoPlan::blocked(UndoBlockDto::HeadMoved);
                }
                let mut warnings = Vec::new();
                if entry.operation == JournalOperation::Merge
                    && entry.before.branch.as_deref() != Some(name.as_str())
                {
                    warnings.push(UndoWarningDto::BranchSwitchKept);
                }
                if current.branch.as_deref() == Some(name.as_str()) {
                    warnings.extend(dirty);
                    UndoPlan::act(UndoAction::ResetKeep { to: before }, warnings)
                } else {
                    UndoPlan::act(
                        UndoAction::MoveBranch {
                            name: name.clone(),
                            to: before,
                        },
                        warnings,
                    )
                }
            }
            None => {
                let Some(before) = entry.before.head.clone() else {
                    return UndoPlan::blocked(UndoBlockDto::InitialCommit);
                };
                if !head_unchanged {
                    return UndoPlan::blocked(UndoBlockDto::HeadMoved);
                }
                // Soft y mixed no tocaron el árbol: su inverso tampoco. `--keep` fallaría tras un
                // mixed, porque el árbol ya no coincide con el índice.
                match entry.reset {
                    Some(ResetKind::Soft) => {
                        UndoPlan::act(UndoAction::ResetSoft { to: before }, Vec::new())
                    }
                    Some(ResetKind::Mixed) => {
                        UndoPlan::act(UndoAction::ResetMixed { to: before }, Vec::new())
                    }
                    Some(ResetKind::Hard) | None => {
                        UndoPlan::act(UndoAction::ResetKeep { to: before }, dirty)
                    }
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(branch: Option<&str>, head: Option<&str>, tracked: Option<&str>) -> RefSnapshot {
        RefSnapshot {
            branch: branch.map(Into::into),
            head: head.map(Into::into),
            tracked: tracked.map(Into::into),
            tracked_branches: Vec::new(),
        }
    }

    fn entry(op: JournalOperation, before: RefSnapshot, after: RefSnapshot) -> JournalEntry {
        JournalEntry {
            id: 1,
            repo: "/r".into(),
            operation: op,
            at: "2026-12-08T10:00:00.000Z".into(),
            description: String::new(),
            tracked_branch: None,
            before,
            after,
            reset: None,
            undone: false,
        }
    }

    const CLEAN: WorkState = WorkState {
        dirty: false,
        in_progress: false,
        conflicts: false,
    };

    #[test]
    fn f_25_sin_operaciones_no_hay_nada_que_deshacer() {
        let plan = plan_undo(None, &RefSnapshot::default(), CLEAN);
        assert_eq!(plan.blocked, Some(UndoBlockDto::NothingToUndo));
        assert_eq!(plan.action, None);
    }

    #[test]
    fn f_25_un_commit_se_deshace_con_reset_soft_al_hash_anterior() {
        let e = entry(
            JournalOperation::Commit,
            snap(Some("main"), Some("aaa1111"), None),
            snap(Some("main"), Some("bbb2222"), None),
        );
        let plan = plan_undo(Some(&e), &e.after, CLEAN);
        assert_eq!(
            plan.action,
            Some(UndoAction::ResetSoft {
                to: "aaa1111".into()
            })
        );
        assert_eq!(plan.action.unwrap().command(), "git reset --soft aaa1111");
    }

    #[test]
    fn f_25_un_reset_se_deshace_segun_su_tipo() {
        let mut e = entry(
            JournalOperation::Reset,
            snap(Some("main"), Some("aaa1111"), None),
            snap(Some("main"), Some("bbb2222"), None),
        );
        let dirty = WorkState {
            dirty: true,
            ..CLEAN
        };
        for (kind, command, warnings) in [
            (Some(ResetKind::Soft), "git reset --soft aaa1111", vec![]),
            (Some(ResetKind::Mixed), "git reset --mixed aaa1111", vec![]),
            (
                Some(ResetKind::Hard),
                "git reset --keep aaa1111",
                vec![UndoWarningDto::DirtyTree],
            ),
            (
                None,
                "git reset --keep aaa1111",
                vec![UndoWarningDto::DirtyTree],
            ),
        ] {
            e.reset = kind;
            let plan = plan_undo(Some(&e), &e.after, dirty);
            assert_eq!(plan.action.unwrap().command(), command);
            assert_eq!(plan.warnings, warnings);
        }
    }

    #[test]
    fn f_25_una_entrada_sin_tipo_de_reset_sigue_leyendose() {
        let e = entry(
            JournalOperation::Reset,
            RefSnapshot::default(),
            RefSnapshot::default(),
        );
        let raw = serde_json::to_string(&e).unwrap();
        assert!(!raw.contains("reset\":n"), "{raw}");
        assert_eq!(serde_json::from_str::<JournalEntry>(&raw).unwrap(), e);
    }

    #[test]
    fn f_25_un_commit_con_cambios_sin_commit_no_avisa_porque_soft_no_toca_el_arbol() {
        let e = entry(
            JournalOperation::Amend,
            snap(Some("main"), Some("aaa"), None),
            snap(Some("main"), Some("bbb"), None),
        );
        let plan = plan_undo(
            Some(&e),
            &e.after,
            WorkState {
                dirty: true,
                ..CLEAN
            },
        );
        assert!(plan.warnings.is_empty());
        assert!(matches!(plan.action, Some(UndoAction::ResetSoft { .. })));
    }

    #[test]
    fn f_25_el_primer_commit_no_se_puede_deshacer() {
        let e = entry(
            JournalOperation::Commit,
            snap(Some("main"), None, None),
            snap(Some("main"), Some("bbb"), None),
        );
        assert_eq!(
            plan_undo(Some(&e), &e.after, CLEAN).blocked,
            Some(UndoBlockDto::InitialCommit)
        );
    }

    #[test]
    fn f_25_si_head_se_movio_despues_se_bloquea() {
        let e = entry(
            JournalOperation::Reset,
            snap(Some("main"), Some("aaa"), None),
            snap(Some("main"), Some("bbb"), None),
        );
        let now = snap(Some("main"), Some("ccc"), None);
        assert_eq!(
            plan_undo(Some(&e), &now, CLEAN).blocked,
            Some(UndoBlockDto::HeadMoved)
        );
        let other_branch = snap(Some("dev"), Some("bbb"), None);
        assert_eq!(
            plan_undo(Some(&e), &other_branch, CLEAN).blocked,
            Some(UndoBlockDto::HeadMoved)
        );
    }

    #[test]
    fn f_25_reset_y_rebase_vuelven_con_keep_y_avisan_si_hay_cambios() {
        for op in [JournalOperation::Reset, JournalOperation::Rebase] {
            let e = entry(
                op,
                snap(Some("main"), Some("aaa"), None),
                snap(Some("main"), Some("bbb"), None),
            );
            let clean = plan_undo(Some(&e), &e.after, CLEAN);
            assert_eq!(
                clean.action,
                Some(UndoAction::ResetKeep { to: "aaa".into() })
            );
            assert!(clean.warnings.is_empty());
            let dirty = plan_undo(
                Some(&e),
                &e.after,
                WorkState {
                    dirty: true,
                    ..CLEAN
                },
            );
            assert_eq!(dirty.warnings, vec![UndoWarningDto::DirtyTree]);
            assert_eq!(
                dirty.action.unwrap().command(),
                "git reset --keep aaa",
                "nunca --hard"
            );
        }
    }

    #[test]
    fn f_25_con_una_operacion_en_curso_o_conflictos_se_bloquea() {
        let e = entry(
            JournalOperation::Reset,
            snap(Some("main"), Some("aaa"), None),
            snap(Some("main"), Some("bbb"), None),
        );
        let busy = WorkState {
            in_progress: true,
            ..CLEAN
        };
        assert_eq!(
            plan_undo(Some(&e), &e.after, busy).blocked,
            Some(UndoBlockDto::OperationInProgress)
        );
        let conflicts = WorkState {
            in_progress: true,
            conflicts: true,
            ..CLEAN
        };
        assert_eq!(
            plan_undo(Some(&e), &e.after, conflicts).blocked,
            Some(UndoBlockDto::Conflicts)
        );
    }

    #[test]
    fn f_25_un_checkout_vuelve_a_la_rama_anterior_o_al_hash_si_estaba_separado() {
        let e = entry(
            JournalOperation::Checkout,
            snap(Some("main"), Some("aaa"), None),
            snap(Some("dev"), Some("bbb"), None),
        );
        assert_eq!(
            plan_undo(Some(&e), &e.after, CLEAN).action,
            Some(UndoAction::Checkout {
                reference: "main".into()
            })
        );
        let detached = entry(
            JournalOperation::Checkout,
            snap(None, Some("aaa"), None),
            snap(Some("dev"), Some("bbb"), None),
        );
        assert_eq!(
            plan_undo(Some(&detached), &detached.after, CLEAN)
                .action
                .unwrap()
                .command(),
            "git checkout aaa"
        );
    }

    #[test]
    fn f_25_una_rama_borrada_se_recrea_en_su_ultimo_hash() {
        let mut e = entry(
            JournalOperation::DeleteBranch,
            snap(Some("main"), Some("aaa"), Some("fff9999")),
            snap(Some("main"), Some("aaa"), None),
        );
        e.tracked_branch = Some("feature/x".into());
        let plan = plan_undo(Some(&e), &e.after, CLEAN);
        assert_eq!(
            plan.action,
            Some(UndoAction::RecreateBranch {
                name: "feature/x".into(),
                at: "fff9999".into()
            })
        );
        assert_eq!(
            plan.action.unwrap().command(),
            "git branch feature/x fff9999"
        );
        let recreated = snap(Some("main"), Some("aaa"), Some("eee"));
        assert_eq!(
            plan_undo(Some(&e), &recreated, CLEAN).blocked,
            Some(UndoBlockDto::BranchExists)
        );
    }

    #[test]
    fn f_05_un_borrado_en_lote_recrea_solo_las_ramas_que_borro() {
        let before = RefSnapshot {
            branch: Some("main".into()),
            head: Some("aaa".into()),
            tracked: None,
            tracked_branches: vec![
                BranchTip {
                    name: "feature/a".into(),
                    hash: Some("a11".into()),
                },
                BranchTip {
                    name: "feature/b".into(),
                    hash: Some("b22".into()),
                },
                BranchTip {
                    name: "feature/c".into(),
                    hash: None,
                },
            ],
        };
        let after = RefSnapshot {
            branch: Some("main".into()),
            head: Some("aaa".into()),
            tracked: None,
            tracked_branches: vec![
                BranchTip {
                    name: "feature/a".into(),
                    hash: None,
                },
                BranchTip {
                    name: "feature/b".into(),
                    hash: Some("b22".into()),
                },
                BranchTip {
                    name: "feature/c".into(),
                    hash: None,
                },
            ],
        };
        let e = entry(JournalOperation::DeleteBranch, before, after);
        let current = RefSnapshot {
            branch: Some("main".into()),
            head: Some("aaa".into()),
            tracked: None,
            tracked_branches: vec![
                BranchTip {
                    name: "feature/a".into(),
                    hash: None,
                },
                BranchTip {
                    name: "feature/b".into(),
                    hash: Some("b22".into()),
                },
            ],
        };
        let plan = plan_undo(Some(&e), &current, CLEAN);
        assert_eq!(
            plan.action,
            Some(UndoAction::RecreateBranches {
                branches: vec![("feature/a".into(), "a11".into())]
            })
        );
        assert_eq!(plan.action.unwrap().command(), "git branch feature/a a11");
        assert_eq!(e.to_dto().before, None);

        let existing = RefSnapshot {
            tracked_branches: vec![BranchTip {
                name: "feature/a".into(),
                hash: Some("eee".into()),
            }],
            ..current
        };
        assert_eq!(
            plan_undo(Some(&e), &existing, CLEAN).blocked,
            Some(UndoBlockDto::BranchExists)
        );
    }

    #[test]
    fn f_25_un_merge_sobre_otra_rama_vuelve_el_destino_y_avisa_del_cambio_de_rama() {
        let mut e = entry(
            JournalOperation::Merge,
            snap(Some("feature"), Some("f00"), Some("aaa")),
            snap(Some("main"), Some("bbb"), Some("bbb")),
        );
        e.tracked_branch = Some("main".into());
        let plan = plan_undo(Some(&e), &e.after, CLEAN);
        assert_eq!(
            plan.action,
            Some(UndoAction::ResetKeep { to: "aaa".into() })
        );
        assert_eq!(plan.warnings, vec![UndoWarningDto::BranchSwitchKept]);
    }

    #[test]
    fn f_25_restaurar_una_rama_que_no_es_la_actual_se_deshace_con_branch_f() {
        let mut e = entry(
            JournalOperation::Restore,
            snap(Some("main"), Some("aaa"), Some("old")),
            snap(Some("main"), Some("aaa"), Some("new")),
        );
        e.tracked_branch = Some("dev".into());
        let plan = plan_undo(Some(&e), &e.after, CLEAN);
        assert_eq!(
            plan.action,
            Some(UndoAction::MoveBranch {
                name: "dev".into(),
                to: "old".into()
            })
        );
        let moved = snap(Some("main"), Some("aaa"), Some("other"));
        assert_eq!(
            plan_undo(Some(&e), &moved, CLEAN).blocked,
            Some(UndoBlockDto::HeadMoved)
        );
    }

    #[test]
    fn f_05_ref_snapshot_legacy_sin_tracked_branches_se_lee_y_no_se_reescribe() {
        let legacy = r#"{"branch":"main","head":"aaa","tracked":"fff"}"#;
        let snap: RefSnapshot = serde_json::from_str(legacy).expect("legacy");
        assert!(snap.tracked_branches.is_empty());
        let again = serde_json::to_string(&snap).expect("serialize");
        assert!(!again.contains("trackedBranches"), "{again}");
        assert_eq!(
            serde_json::from_str::<RefSnapshot>(&again).expect("roundtrip"),
            snap
        );
    }

    #[test]
    fn f_25_el_diario_numera_recorta_y_salta_lo_deshecho() {
        let mut journal = OperationJournal::default();
        let base = entry(
            JournalOperation::Commit,
            snap(Some("main"), Some("a"), None),
            snap(Some("main"), Some("b"), None),
        );
        let first = journal.record(base.clone());
        let second = journal.record(base.clone());
        assert_eq!((first, second), (1, 2));
        assert_eq!(journal.last_for("/r").map(|e| e.id), Some(2));
        assert!(journal.mark_undone(2));
        assert_eq!(journal.last_for("/r").map(|e| e.id), Some(1));
        assert_eq!(journal.last_for("/otro"), None);
        for _ in 0..JOURNAL_CAPACITY + 5 {
            journal.record(base.clone());
        }
        assert_eq!(journal.entries.len(), JOURNAL_CAPACITY);
        assert_eq!(journal.next_id as usize, JOURNAL_CAPACITY + 7);
    }

    #[test]
    fn f_25_solo_se_registra_lo_que_cambia_referencias() {
        let same = entry(
            JournalOperation::Checkout,
            snap(Some("main"), Some("a"), None),
            snap(Some("main"), Some("a"), None),
        );
        assert!(!same.changed_refs());
    }

    #[test]
    fn f_25_el_dto_expone_la_rama_seguida_o_head() {
        let mut e = entry(
            JournalOperation::DeleteBranch,
            snap(Some("main"), Some("aaa"), Some("fff")),
            snap(Some("main"), Some("aaa"), None),
        );
        e.tracked_branch = Some("x".into());
        let dto = e.to_dto();
        assert_eq!(dto.branch.as_deref(), Some("x"));
        assert_eq!(dto.before.as_deref(), Some("fff"));
        assert_eq!(dto.after, None);
        let plan = plan_undo(Some(&e), &e.after, CLEAN).to_dto(Some(&e));
        assert_eq!(plan.action, Some(UndoActionDto::RecreateBranch));
        assert_eq!(plan.branch.as_deref(), Some("x"));
        assert_eq!(plan.command.as_deref(), Some("git branch x fff"));
    }
}
