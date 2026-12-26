//! Reflog y deshacer (F-25).

use crate::{CommitFileDto, LostCommitDto, OperationOutcomeDto, ResetKindDto};
use serde::{Deserialize, Serialize};

/// F-25.1: acción de una entrada del reflog, deducida de su mensaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReflogActionDto {
    Commit,
    Amend,
    Checkout,
    Reset,
    Rebase,
    Merge,
    Pull,
    CherryPick,
    Revert,
    Branch,
    Clone,
    Other,
}

/// F-25.1: una entrada de `git reflog`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflogEntryDto {
    /// Selector estable de git, p. ej. `HEAD@{3}`.
    pub selector: String,
    pub hash: String,
    pub short_hash: String,
    pub action: ReflogActionDto,
    /// Mensaje sin el prefijo de la acción (p. ej. `moving from main to dev`).
    pub message: String,
    /// ISO 8601.
    pub date: String,
}

/// F-25.1: reflog de una referencia (por defecto `HEAD`), más reciente primero.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcReflog {
    pub repo: String,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}
message!(VcReflog, "vc.reflog", Query, Vec<ReflogEntryDto>);

/// F-25.1: lleva HEAD (`reset --keep`) o una rama que no es la actual (`branch -f`) a `target`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreRef {
    pub repo: String,
    pub target: String,
    /// Rama a mover; `None` o la rama actual = HEAD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}
message!(RestoreRef, "vc.restoreRef", Command, ());

/// F-25.3: diff de una entrada del reflog o de un commit perdido.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefDiffDto {
    pub target: String,
    /// Diff unificado (`git diff HEAD <target>` o `git show <target>`).
    pub patch: String,
    /// El diff era más largo y se ha recortado.
    #[serde(default)]
    pub truncated: bool,
}

/// F-25.3: diff entre el estado actual (HEAD) y `target`, o solo los cambios del propio commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRefDiff {
    pub repo: String,
    pub target: String,
    /// `true` = cambios que introduce el commit (`git show`); `false` = de HEAD a `target`.
    #[serde(default)]
    pub own_changes: bool,
}
message!(VcRefDiff, "vc.refDiff", Query, RefDiffDto);

/// F-25.4: commits que ya no alcanza ninguna rama ni tag (`git fsck`), más recientes primero.
/// Reutiliza `LostCommitDto` (F-08).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLostCommits {
    pub repo: String,
}
message!(VcLostCommits, "vc.lostCommits", Query, Vec<LostCommitDto>);

/// F-25.5: `git reflog expire --all` con la antigüedad indicada (`0` = todo).
///
/// `confirm` debe ser el nombre de la carpeta del repositorio (confirmación escrita).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpireReflog {
    pub repo: String,
    pub days: u32,
    pub confirm: String,
}
message!(ExpireReflog, "vc.reflog.expire", Command, ());

/// F-25.7: una regla de caducidad del reflog (`gc.reflogExpire` o `gc.reflogExpireUnreachable`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflogExpiryRuleDto {
    /// Valor efectivo tal como lo entiende git (`90.days`, `never`…).
    pub value: String,
    /// Días que se conservan las entradas; `None` si nunca caducan o no se puede interpretar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
    /// `never`/`false`: las entradas no caducan.
    #[serde(default)]
    pub never: bool,
    /// No está configurada: es el valor por defecto de git.
    #[serde(default)]
    pub is_default: bool,
}

/// F-25.7: política de caducidad del reflog del repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflogExpiryDto {
    /// Entradas alcanzables desde alguna referencia (por defecto 90 días).
    pub reachable: ReflogExpiryRuleDto,
    /// Entradas que ya no alcanza ninguna rama (por defecto 30 días).
    pub unreachable: ReflogExpiryRuleDto,
}

/// F-25.7: lee `gc.reflogExpire` y `gc.reflogExpireUnreachable` (no muta nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcReflogExpiry {
    pub repo: String,
}
message!(VcReflogExpiry, "vc.reflog.expiry", Query, ReflogExpiryDto);

/// F-25.8: commit que entra o sale de la rama al recuperar un estado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601.
    pub date: String,
}

/// F-25.8: qué cambiaría al llevar HEAD a otro estado del reflog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverPreviewDto {
    /// Hash completo del estado que se recupera.
    pub target: String,
    pub short_target: String,
    /// Hash actual de HEAD.
    pub head: String,
    /// Rama actual; `None` con HEAD separado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// El estado ya es el actual: no hay nada que recuperar.
    #[serde(default)]
    pub same_as_head: bool,
    /// Archivos que difieren entre HEAD y el estado recuperado (`+/−`).
    #[serde(default)]
    pub files: Vec<CommitFileDto>,
    #[serde(default)]
    pub files_more: bool,
    /// Commits que dejarían de estar en la rama (en HEAD pero no en el estado).
    #[serde(default)]
    pub leaving: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub leaving_more: bool,
    /// Commits que vuelven a la rama (en el estado pero no en HEAD).
    #[serde(default)]
    pub returning: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub returning_more: bool,
    /// Archivos con cambios sin commit (preparados o no).
    #[serde(default)]
    pub dirty: Vec<String>,
    /// Hay un rebase, merge… a medias: no se puede recuperar.
    #[serde(default)]
    pub in_progress: bool,
    /// Nombre libre propuesto para la rama de seguridad.
    pub suggested_backup: String,
}

/// F-25.8: vista previa de «Recuperar estado».
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRecoverPreview {
    pub repo: String,
    pub target: String,
}
message!(
    VcRecoverPreview,
    "vc.recoverPreview",
    Query,
    RecoverPreviewDto
);

/// F-25.8: crea (opcional) una rama de seguridad en HEAD y hace `git reset --<tipo> <target>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverState {
    pub repo: String,
    pub target: String,
    pub kind: ResetKindDto,
    /// Rama que se crea en el HEAD actual antes del reset; `None` = sin rama de seguridad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_branch: Option<String>,
}
message!(
    RecoverState,
    "vc.recoverState",
    Command,
    OperationOutcomeDto
);

/// F-25.2: operación de historia hecha desde Arka y registrada en el diario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JournalOperationDto {
    Commit,
    Amend,
    Reset,
    Rebase,
    Merge,
    Checkout,
    DeleteBranch,
    Restore,
}

/// F-25.2: entrada del diario de operaciones con el estado previo de la referencia afectada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntryDto {
    pub id: u64,
    pub operation: JournalOperationDto,
    /// ISO 8601.
    pub at: String,
    /// Detalle legible (destino del reset, rama borrada…).
    pub description: String,
    /// Rama afectada, si la hay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// F-25.2: cómo se deshace la operación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndoActionDto {
    /// `git reset --soft <antes>`: deshace un commit/amend conservando los cambios preparados.
    ResetSoft,
    /// `git reset --keep <antes>`: conserva los cambios locales y aborta si chocarían. Tras un reset
    /// mixed es `--mixed`, que también los conserva; `UndoPlanDto::command` lleva el exacto.
    ResetKeep,
    /// `git checkout <ref anterior>`.
    Checkout,
    /// `git branch <rama> <último hash>`.
    RecreateBranch,
    /// F-05 (#407): recrea varias ramas borradas en un lote, cada una en su último hash.
    RecreateBranches,
    /// `git branch -f <rama> <antes>` (rama que no es la actual).
    MoveBranch,
}

/// F-25.2: motivo por el que no es seguro deshacer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndoBlockDto {
    NothingToUndo,
    OperationInProgress,
    Conflicts,
    /// HEAD o la rama han cambiado después de la operación.
    HeadMoved,
    BranchExists,
    InitialCommit,
}

/// F-25.2: aviso que el wizard muestra antes de confirmar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndoWarningDto {
    /// Hay cambios sin commit: `--keep` los conserva, pero git abortará si chocan.
    DirtyTree,
    /// El merge cambió de rama antes de integrar; deshacer no vuelve a la rama de origen.
    BranchSwitchKept,
}

/// F-25.2: plan calculado por el dominio para deshacer la última operación.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoPlanDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<JournalEntryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<UndoActionDto>,
    /// Hash o referencia a la que se vuelve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Comando git equivalente, para la vista previa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub warnings: Vec<UndoWarningDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<UndoBlockDto>,
}

/// F-25.2: qué se desharía ahora (no muta nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcUndoPreview {
    pub repo: String,
}
message!(VcUndoPreview, "vc.undoPreview", Query, UndoPlanDto);

/// F-25.2: deshace la entrada `entry_id`, que debe seguir siendo la última sin deshacer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoLastOperation {
    pub repo: String,
    pub entry_id: u64,
}
message!(UndoLastOperation, "vc.undo", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_25_reflog_y_deshacer_serializan_en_camel_case() {
        let q: VcReflog = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(q.reference, None);
        assert_eq!(
            serde_json::to_string(&VcReflog {
                repo: "/r".into(),
                reference: Some("main".into()),
                limit: None,
            })
            .unwrap(),
            r#"{"repo":"/r","ref":"main"}"#
        );
        let undo = UndoLastOperation {
            repo: "/r".into(),
            entry_id: 3,
        };
        assert_eq!(
            serde_json::to_string(&undo).unwrap(),
            r#"{"repo":"/r","entryId":3}"#
        );
        let plan = UndoPlanDto {
            action: Some(UndoActionDto::ResetKeep),
            blocked: Some(UndoBlockDto::HeadMoved),
            warnings: vec![UndoWarningDto::DirtyTree],
            ..Default::default()
        };
        let json = serde_json::to_value(&plan).unwrap();
        assert_eq!(json["action"], "reset-keep");
        assert_eq!(json["blocked"], "head-moved");
        assert_eq!(json["warnings"][0], "dirty-tree");
        assert_eq!(
            serde_json::to_value(JournalOperationDto::DeleteBranch).unwrap(),
            "delete-branch"
        );
        assert_eq!(
            serde_json::to_value(ReflogActionDto::CherryPick).unwrap(),
            "cherry-pick"
        );
    }

    #[test]
    fn f_25_diff_perdidos_y_limpieza_serializan_en_camel_case() {
        let q: VcRefDiff = serde_json::from_str(r#"{"repo":"/r","target":"abc"}"#).unwrap();
        assert!(!q.own_changes);
        let q: VcRefDiff =
            serde_json::from_str(r#"{"repo":"/r","target":"abc","ownChanges":true}"#).unwrap();
        assert!(q.own_changes);
        let lost = LostCommitDto {
            hash: "abcdef0".into(),
            short_hash: "abcdef0".into(),
            summary: "wip".into(),
            author_name: "Ana".into(),
            date: "2026-12-08T10:00:00+01:00".into(),
        };
        assert_eq!(serde_json::to_value(&lost).unwrap()["shortHash"], "abcdef0");
        let e: ExpireReflog =
            serde_json::from_str(r#"{"repo":"/r","days":30,"confirm":"r"}"#).unwrap();
        assert_eq!(e.days, 30);
        assert_eq!(ExpireReflog::TYPE, "vc.reflog.expire");
    }

    #[test]
    fn f_25_7_y_f_25_8_caducidad_y_recuperar_estado_en_camel_case() {
        let rule = ReflogExpiryRuleDto {
            value: "90.days".into(),
            days: Some(90),
            never: false,
            is_default: true,
        };
        let json = serde_json::to_value(&rule).unwrap();
        assert_eq!(json["isDefault"], true);
        assert_eq!(json["days"], 90);
        let msg: RecoverState = serde_json::from_str(
            r#"{"repo":"/r","target":"abc","kind":"hard","backupBranch":"respaldo/x"}"#,
        )
        .unwrap();
        assert_eq!(msg.kind, ResetKindDto::Hard);
        assert_eq!(msg.backup_branch.as_deref(), Some("respaldo/x"));
        let no_backup: RecoverState =
            serde_json::from_str(r#"{"repo":"/r","target":"abc","kind":"soft"}"#).unwrap();
        assert!(no_backup.backup_branch.is_none());
        let preview = RecoverPreviewDto {
            same_as_head: true,
            suggested_backup: "respaldo/main".into(),
            ..Default::default()
        };
        let json = serde_json::to_value(&preview).unwrap();
        assert_eq!(json["sameAsHead"], true);
        assert_eq!(json["suggestedBackup"], "respaldo/main");
        assert_eq!(RecoverState::TYPE, "vc.recoverState");
        assert_eq!(VcReflogExpiry::TYPE, "vc.reflog.expiry");
    }
}
