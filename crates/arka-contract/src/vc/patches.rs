//! Parches (F-36).

use crate::OperationOutcomeDto;
use serde::{Deserialize, Serialize};

/// F-36.1: qué commits se exportan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PatchRangeDto {
    /// Un solo commit (`git format-patch -1 <rev>`).
    Commit { rev: String },
    /// Los commits de `to` que no están en `from` (`from..to`); una rama es `base..rama`.
    Range { from: String, to: String },
}

/// F-36: archivo tocado por un parche, con líneas añadidas y quitadas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchFileDto {
    pub path: String,
    pub additions: u32,
    pub deletions: u32,
    #[serde(default)]
    pub binary: bool,
}

/// F-36: commit de un parche (al exportar lleva `hash`; al importar sale de las cabeceras del correo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchCommitDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    pub subject: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601 al exportar; la cabecera `Date:` tal cual al importar.
    pub date: String,
    pub files: Vec<PatchFileDto>,
}

/// F-36.1: commits que se exportarían.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcPatchExportPreview {
    pub repo: String,
    pub range: PatchRangeDto,
}
message!(
    VcPatchExportPreview,
    "vc.patchExportPreview",
    Query,
    Vec<PatchCommitDto>
);

/// F-36.1: archivos escritos por la exportación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchExportDto {
    pub files: Vec<String>,
    pub commits: u32,
}

/// F-36.1: exporta con `git format-patch` a una carpeta (un `.patch` único o serie numerada).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcExportPatches {
    pub repo: String,
    pub range: PatchRangeDto,
    pub out_dir: String,
    pub single_file: bool,
    /// Nombre del archivo único (sin carpeta); si falta se deduce del primer commit.
    #[serde(default)]
    pub file_name: Option<String>,
}
message!(VcExportPatches, "vc.exportPatches", Command, PatchExportDto);

/// F-36.2: de dónde sale el parche que se importa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PatchSourceDto {
    /// Archivos `.patch`/`.mbox`/`.diff` elegidos con el diálogo nativo.
    Files { paths: Vec<String> },
    /// Texto pegado desde el portapapeles.
    Text { content: String },
}

/// F-36.3: cómo se aplica.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatchApplyModeDto {
    /// `git am --3way`: crea los commits conservando el autor original.
    Am,
    /// `git apply`: solo cambia el árbol de trabajo.
    Apply,
}

/// F-36.2: previsualización de un parche antes de aplicarlo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchPreviewDto {
    /// Commits con cabeceras de correo (vacío si es un diff sin cabeceras).
    pub commits: Vec<PatchCommitDto>,
    /// Archivos de todo el parche (agregados).
    pub files: Vec<PatchFileDto>,
    /// Tiene cabeceras `From:`/`Subject:`: se puede aplicar con `git am`.
    pub is_mailbox: bool,
    /// `git apply --check` no encontró problemas.
    pub applies: bool,
    /// Archivos que `git apply --check` señala como conflictivos.
    pub conflicting_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_message: Option<String>,
}

/// F-36.2: lee y comprueba un parche sin tocar el repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcPreviewPatch {
    pub repo: String,
    pub source: PatchSourceDto,
}
message!(VcPreviewPatch, "vc.previewPatch", Query, PatchPreviewDto);

/// F-36.3: aplica un parche; con `am` puede quedar en curso por conflictos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcApplyPatch {
    pub repo: String,
    pub source: PatchSourceDto,
    pub mode: PatchApplyModeDto,
}
message!(VcApplyPatch, "vc.applyPatch", Command, OperationOutcomeDto);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_36_parches_serializan_en_camel_case() {
        let export: VcExportPatches = serde_json::from_str(
            r#"{"repo":"/r","range":{"kind":"range","from":"main","to":"feature/x"},"outDir":"/tmp/p","singleFile":true,"fileName":"x.patch"}"#,
        )
        .unwrap();
        assert_eq!(
            export.range,
            PatchRangeDto::Range {
                from: "main".into(),
                to: "feature/x".into()
            }
        );
        assert!(export.single_file);
        let commit: PatchRangeDto =
            serde_json::from_str(r#"{"kind":"commit","rev":"abc1234"}"#).unwrap();
        assert_eq!(
            commit,
            PatchRangeDto::Commit {
                rev: "abc1234".into()
            }
        );
        let source: PatchSourceDto =
            serde_json::from_str(r#"{"kind":"text","content":"diff --git"}"#).unwrap();
        assert_eq!(
            source,
            PatchSourceDto::Text {
                content: "diff --git".into()
            }
        );
        let apply: VcApplyPatch = serde_json::from_str(
            r#"{"repo":"/r","source":{"kind":"files","paths":["/a.patch"]},"mode":"am"}"#,
        )
        .unwrap();
        assert_eq!(apply.mode, PatchApplyModeDto::Am);
        let preview = PatchPreviewDto {
            commits: vec![PatchCommitDto {
                hash: None,
                subject: "feat: x".into(),
                author_name: "Ana".into(),
                author_email: "ana@x".into(),
                date: "Mon, 1 Jan 2026 10:00:00 +0100".into(),
                files: vec![PatchFileDto {
                    path: "a.txt".into(),
                    additions: 1,
                    deletions: 0,
                    binary: false,
                }],
            }],
            files: vec![],
            is_mailbox: true,
            applies: false,
            conflicting_files: vec!["a.txt".into()],
            check_message: Some("error: patch failed".into()),
        };
        let json = serde_json::to_value(&preview).unwrap();
        assert_eq!(json["isMailbox"], true);
        assert_eq!(json["conflictingFiles"][0], "a.txt");
        assert_eq!(json["commits"][0]["authorName"], "Ana");
        assert!(json["commits"][0].get("hash").is_none());
        assert_eq!(VcExportPatches::KIND, MessageKind::Command);
        assert_eq!(VcPreviewPatch::KIND, MessageKind::Query);
        assert_eq!(PickPatchFiles::TYPE, "shell.pickPatchFiles");
        assert_eq!(
            serde_json::to_value(RepoOperation::Am).unwrap(),
            serde_json::json!("am")
        );
    }
}
