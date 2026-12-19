//! Archivar y notas (F-38).

use serde::{Deserialize, Serialize};

/// F-38.1: formato del comprimido de `git archive`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArchiveFormatDto {
    #[default]
    Zip,
    TarGz,
}

/// F-38.1: exporta el árbol de una rama, tag o commit con `git archive` (nunca incluye `.git`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveRef {
    pub repo: String,
    /// Rama, tag o commit.
    pub reference: String,
    pub format: ArchiveFormatDto,
    /// Carpeta raíz dentro del comprimido (vacía = sin prefijo).
    #[serde(default)]
    pub prefix: String,
    /// Carpeta de destino elegida con el diálogo nativo.
    pub directory: String,
    /// Nombre del archivo (sin carpetas).
    pub file_name: String,
    /// Patrones a excluir (pathspec `:(exclude)`).
    #[serde(default)]
    pub excludes: Vec<String>,
    /// Sobrescribir si el archivo ya existe.
    #[serde(default)]
    pub overwrite: bool,
}

/// F-38.1: resultado del archivado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveResultDto {
    pub path: String,
    pub size_bytes: u64,
}
message!(ArchiveRef, "vc.archive", Command, ArchiveResultDto);

/// F-38.2: nota de un commit en `refs/notes/commits` (`None` si no tiene).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitNote {
    pub repo: String,
    pub hash: String,
}
message!(VcCommitNote, "vc.notes.show", Query, Option<String>);

/// F-38.3: añade o reemplaza la nota de un commit (no crea commits en la rama).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetCommitNote {
    pub repo: String,
    pub hash: String,
    pub text: String,
}
message!(SetCommitNote, "vc.notes.set", Command, ());

/// F-38.3: elimina la nota de un commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveCommitNote {
    pub repo: String,
    pub hash: String,
}
message!(RemoveCommitNote, "vc.notes.remove", Command, ());

/// F-38.4: commit con nota.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitNoteDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601 (fecha de autor del commit).
    pub date: String,
    pub note: String,
}

/// F-38.4: commits con nota en `refs/notes/commits`, del más reciente al más antiguo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcNotes {
    pub repo: String,
}
message!(VcNotes, "vc.notes.list", Query, Vec<CommitNoteDto>);

/// F-38.5: publica las notas (`git push <remoto> refs/notes/*:refs/notes/*`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushNotes {
    pub repo: String,
    pub remote: String,
}
message!(PushNotes, "vc.notes.push", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_38_archivar_y_notas_serializan_en_camel_case() {
        let cmd: ArchiveRef = serde_json::from_str(
            r#"{"repo":"/r","reference":"main","format":"tar-gz","directory":"/tmp","fileName":"a.tar.gz"}"#,
        )
        .unwrap();
        assert_eq!(cmd.format, ArchiveFormatDto::TarGz);
        assert!(cmd.prefix.is_empty() && cmd.excludes.is_empty() && !cmd.overwrite);
        assert_eq!(serde_json::to_value(ArchiveFormatDto::Zip).unwrap(), "zip");
        let out = ArchiveResultDto {
            path: "/tmp/a.zip".into(),
            size_bytes: 42,
        };
        assert_eq!(serde_json::to_value(&out).unwrap()["sizeBytes"], 42);
        assert_eq!(ArchiveRef::KIND, MessageKind::Command);
        assert_eq!(VcCommitNote::KIND, MessageKind::Query);
        assert_eq!(VcNotes::TYPE, "vc.notes.list");
        assert_eq!(PushNotes::KIND, MessageKind::Command);
        let note = CommitNoteDto {
            hash: "h".into(),
            short_hash: "h".into(),
            summary: "s".into(),
            author_name: "Ana".into(),
            date: "2026-01-01T00:00:00+00:00".into(),
            note: "revisado".into(),
        };
        let json = serde_json::to_value(&note).unwrap();
        assert_eq!(json["shortHash"], "h");
        assert_eq!(json["authorName"], "Ana");
    }
}
