//! Conflictos (F-07).

use crate::RepoOperation;
use serde::{Deserialize, Serialize};

/// Tipo de segmento del archivo con conflictos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictSegmentKindDto {
    Text,
    Conflict,
}

/// Segmento del archivo: texto de contexto o una referencia a un bloque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSegmentDto {
    pub kind: ConflictSegmentKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
}

/// Un bloque en conflicto listo para el editor de tres paneles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictBlockDto {
    pub index: u32,
    pub start_line: u32,
    pub end_line: u32,
    pub ours: String,
    pub theirs: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub ours_label: String,
    pub theirs_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_label: Option<String>,
    /// Texto original del bloque con sus marcadores.
    pub raw: String,
}

/// Archivo con conflictos parseado desde el árbol de trabajo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFileDto {
    pub path: String,
    pub diff3: bool,
    /// Quedan marcadores `<<<<<<<`/`=======`/`>>>>>>>` (o `|||||||` en diff3).
    pub has_markers: bool,
    /// Huella del contenido leído; evita guardar sobre un archivo que cambió.
    pub fingerprint: String,
    pub blocks: Vec<ConflictBlockDto>,
    pub segments: Vec<ConflictSegmentDto>,
}

/// Elección de resolución de un bloque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictChoiceKindDto {
    Ours,
    Theirs,
    BothOursFirst,
    BothTheirsFirst,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictChoiceDto {
    pub kind: ConflictChoiceKindDto,
    /// Obligatorio solo para `custom`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictBlockResolutionDto {
    pub block: u32,
    pub choice: ConflictChoiceDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcConflictFile {
    pub repo: String,
    pub path: String,
}
message!(VcConflictFile, "vc.conflictFile", Query, ConflictFileDto);

/// Guarda bloques resueltos o un contenido completo propuesto (F-07.2/F-07.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveConflictResolution {
    pub repo: String,
    pub path: String,
    pub fingerprint: String,
    /// Resoluciones por bloque; los bloques ausentes conservan sus marcadores.
    #[serde(default)]
    pub resolutions: Vec<ConflictBlockResolutionDto>,
    /// Contenido completo ya resuelto (p. ej. propuesta de IA para el archivo entero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_content: Option<String>,
}
message!(SaveConflictResolution, "vc.conflict.save", Command, ());

/// `git add` solo si ya no quedan marcadores (F-07.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkConflictResolved {
    pub repo: String,
    pub path: String,
}
message!(
    MarkConflictResolved,
    "vc.conflict.markResolved",
    Command,
    ()
);

/// F-07.6: posición del commit que se aplica en una operación de varios pasos («commit 3/7»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationStepDto {
    pub current: u32,
    pub total: u32,
}

/// F-07.6: archivo pendiente del Conflict Wizard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSessionFileDto {
    pub path: String,
    /// Bloques `<<<<<<<`…`>>>>>>>` que quedan en el árbol de trabajo.
    pub blocks: u32,
    /// Quedan marcadores; mientras sea `true` no se puede marcar resuelto (F-07.5).
    pub has_markers: bool,
}

/// F-07.6: resumen de la operación detenida por conflictos para el Conflict Wizard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSessionDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<RepoOperation>,
    /// Rama actual o, en un rebase, la rama que se está reescribiendo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Lado «nuestro» (`HEAD`): la rama actual o, en un rebase, la base nueva.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ours: Option<String>,
    /// Lado «suyo»: la rama que entra en un merge o el commit que se aplica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theirs: Option<String>,
    /// Asunto del commit que se aplica (rebase, cherry-pick, revert, am).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<OperationStepDto>,
    /// En un rebase «nuestro» es la base y «suyo» tu commit: al revés que en un merge.
    pub sides_swapped: bool,
    /// La operación admite «Saltar» este commit.
    pub can_skip: bool,
    pub files: Vec<ConflictSessionFileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcConflictSession {
    pub repo: String,
}
message!(
    VcConflictSession,
    "vc.conflictSession",
    Query,
    ConflictSessionDto
);

/// F-07.6: diff de `HEAD` al resultado del árbol de trabajo para revisar antes de marcar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcConflictResultDiff {
    pub repo: String,
    pub path: String,
}
message!(VcConflictResultDiff, "vc.conflictResultDiff", Query, String);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_07_6_la_sesion_de_conflictos_serializa_en_camel_case() {
        let dto = ConflictSessionDto {
            operation: Some(RepoOperation::Rebase),
            branch: Some("feature".into()),
            step: Some(OperationStepDto {
                current: 3,
                total: 7,
            }),
            commit_summary: Some("feat: x".into()),
            sides_swapped: true,
            can_skip: true,
            files: vec![ConflictSessionFileDto {
                path: "a.txt".into(),
                blocks: 2,
                has_markers: true,
            }],
            ..Default::default()
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["operation"], "rebase");
        assert_eq!(json["step"]["current"], 3);
        assert_eq!(json["step"]["total"], 7);
        assert_eq!(json["commitSummary"], "feat: x");
        assert_eq!(json["sidesSwapped"], true);
        assert_eq!(json["canSkip"], true);
        assert_eq!(json["files"][0]["hasMarkers"], true);
        assert!(json.get("ours").is_none());
        let back: ConflictSessionDto = serde_json::from_value(json).unwrap();
        assert_eq!(back, dto);
        assert_eq!(VcConflictSession::TYPE, "vc.conflictSession");
        assert_eq!(VcConflictResultDiff::TYPE, "vc.conflictResultDiff");
    }
}
