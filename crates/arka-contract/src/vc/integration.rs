//! Integración de ramas: merge, rebase, cherry-pick, revert y reset (F-06).

use super::branches::BranchDeleteResultDto;
use crate::{RecoverCommitDto, RepoOperation, ValidationDto};
use serde::{Deserialize, Serialize};

/// Estrategia de merge que el usuario elige en el wizard (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MergeStrategyDto {
    FfOnly,
    NoFf,
    Squash,
}

/// Tipo de reset: qué se conserva (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResetKindDto {
    Soft,
    Mixed,
    Hard,
}

/// Acción de un commit en el rebase interactivo visual (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RebaseActionDto {
    Pick,
    Reword,
    Squash,
    Fixup,
    Drop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
}

/// Previsualización de un merge: commits que entran y conflictos previstos (F-06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePreviewDto {
    pub source: String,
    pub target: String,
    pub commits: Vec<MergeCommitDto>,
    pub conflicted_files: Vec<String>,
    /// El destino es ancestro del origen: `--ff-only` funcionaría.
    pub fast_forward: bool,
    /// El origen ya está contenido en el destino.
    pub already_up_to_date: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebaseCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601
    pub date: String,
    /// Mensaje completo, prefijado para el campo de reword.
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebasePlanStepDto {
    pub hash: String,
    pub action: RebaseActionDto,
    /// Nuevo mensaje para `reword`; si falta, se conserva el original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Commits `upstream..HEAD` que se pueden reordenar y reescribir (F-06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebasePreviewDto {
    pub upstream: String,
    pub commits: Vec<RebaseCommitDto>,
}

/// Estado de una operación que puede quedar en curso por conflictos (F-06/F-07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationOutcomeDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<RepoOperation>,
    pub in_progress: bool,
    pub conflicted_files: Vec<String>,
    /// Mensaje legible para el toast (p. ej. «Merge completado» o «Conflicto en 2 archivos»).
    pub message: String,
    /// F-05 (#407): resultado por rama de un borrado en lote.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branch_results: Vec<BranchDeleteResultDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcMergePreview {
    pub repo: String,
    pub source: String,
    pub target: String,
}
message!(VcMergePreview, "vc.mergePreview", Query, MergePreviewDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Merge {
    pub repo: String,
    pub source: String,
    pub target: String,
    pub strategy: MergeStrategyDto,
}
message!(Merge, "vc.merge", Command, OperationOutcomeDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRebasePreview {
    pub repo: String,
    pub upstream: String,
}
message!(VcRebasePreview, "vc.rebasePreview", Query, RebasePreviewDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rebase {
    pub repo: String,
    pub upstream: String,
    pub plan: Vec<RebasePlanStepDto>,
}
message!(Rebase, "vc.rebase", Command, OperationOutcomeDto);

/// Validación del plan de rebase con las mismas reglas de dominio que la ejecución (F-06).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcValidateRebasePlan {
    pub plan: Vec<RebasePlanStepDto>,
}
message!(
    VcValidateRebasePlan,
    "vc.validateRebasePlan",
    Query,
    ValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CherryPick {
    pub repo: String,
    pub hashes: Vec<String>,
    /// Aplica los cambios sin crear commit.
    #[serde(default)]
    pub no_commit: bool,
}
message!(CherryPick, "vc.cherryPick", Command, OperationOutcomeDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revert {
    pub repo: String,
    pub hashes: Vec<String>,
    #[serde(default)]
    pub no_commit: bool,
    /// Mensaje personalizado (solo si se crea el commit en un único paso).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
message!(Revert, "vc.revert", Command, OperationOutcomeDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reset {
    pub repo: String,
    pub target: String,
    pub kind: ResetKindDto,
    /// Auditoría #414 («lease»): HEAD que mostró la vista previa. Si HEAD cambió desde entonces,
    /// el reset se rechaza en lugar de mover la rama a ciegas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_head: Option<String>,
}
message!(Reset, "vc.reset", Command, OperationOutcomeDto);

/// F-06 (#279): qué cambiaría al hacer `git reset` a un destino, antes de confirmarlo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetPreviewDto {
    /// Hash completo al que se resuelve el destino.
    pub target: String,
    pub short_target: String,
    /// Asunto del commit destino.
    #[serde(default)]
    pub target_summary: String,
    /// Hash actual de HEAD.
    pub head: String,
    /// Rama actual; `None` con HEAD separado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// El destino ya es HEAD: el reset no mueve la rama.
    #[serde(default)]
    pub same_as_head: bool,
    /// Commits que salen de la rama (en HEAD pero no en el destino).
    #[serde(default)]
    pub leaving: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub leaving_more: bool,
    /// Commits que entran en la rama (en el destino pero no en HEAD).
    #[serde(default)]
    pub entering: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub entering_more: bool,
    /// Archivos con cambios sin commit (preparados o no); `--hard` los descarta.
    #[serde(default)]
    pub uncommitted: Vec<String>,
    /// Hay un rebase, merge… a medias: no se puede hacer reset.
    #[serde(default)]
    pub in_progress: bool,
}

/// F-06 (#279): vista previa del wizard de reset (no muta nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcResetPreview {
    pub repo: String,
    pub target: String,
}
message!(VcResetPreview, "vc.resetPreview", Query, ResetPreviewDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContinueOperation {
    pub repo: String,
}
message!(
    ContinueOperation,
    "vc.operation.continue",
    Command,
    OperationOutcomeDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbortOperation {
    pub repo: String,
}
message!(
    AbortOperation,
    "vc.operation.abort",
    Command,
    OperationOutcomeDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkipOperation {
    pub repo: String,
}
message!(
    SkipOperation,
    "vc.operation.skip",
    Command,
    OperationOutcomeDto
);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn audit_5_reset_lleva_el_head_esperado_opcional() {
        let r: Reset =
            serde_json::from_str(r#"{"repo":"/r","target":"HEAD~1","kind":"hard"}"#).unwrap();
        assert_eq!(r.expected_head, None);
        let json = serde_json::to_string(&Reset {
            expected_head: Some("abc".into()),
            ..r
        })
        .unwrap();
        assert!(json.contains(r#""expectedHead":"abc""#), "{json}");
    }
}
