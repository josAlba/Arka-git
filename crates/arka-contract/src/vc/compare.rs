//! Comparar refs (F-30).

use crate::CommitFileDto;
use serde::{Deserialize, Serialize};

/// F-30: relación entre la ref «base» y la «comparada».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompareStateDto {
    /// Apuntan al mismo commit.
    Identical,
    /// La base es ancestro de la comparada: `merge --ff-only` de la comparada en la base funciona.
    FastForward,
    /// La comparada ya está contenida en la base (solo la base tiene commits propios).
    Behind,
    /// Las dos tienen commits que la otra no tiene.
    Diverged,
}

/// F-30: commit exclusivo de uno de los lados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601.
    pub date: String,
    /// Rutas que tocó el commit (para filtrar el diff por autor).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// F-30: resumen de la comparación y diff agregado (`base...comparada`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefsComparisonDto {
    pub base: String,
    pub compared: String,
    pub base_hash: String,
    pub compared_hash: String,
    /// `None` si las historias no tienen ancestro común.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_base: Option<String>,
    /// Commits de la comparada que no están en la base.
    pub ahead: u32,
    /// Commits de la base que no están en la comparada.
    pub behind: u32,
    pub state: CompareStateDto,
    pub ahead_commits: Vec<CompareCommitDto>,
    pub behind_commits: Vec<CompareCommitDto>,
    /// Diff agregado desde el merge base hasta la comparada.
    pub files: Vec<CommitFileDto>,
    /// Rutas que cambió la base desde el merge base («cambiados en ambos lados»).
    #[serde(default)]
    pub base_paths: Vec<String>,
    /// Las listas de commits se recortaron al límite.
    #[serde(default)]
    pub truncated: bool,
}

/// F-30: compara dos ramas, tags o commits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCompareRefs {
    pub repo: String,
    pub base: String,
    pub compared: String,
}
message!(VcCompareRefs, "vc.compareRefs", Query, RefsComparisonDto);

/// F-30: diff unificado de un archivo en la comparación (`git diff base...comparada -- ruta`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCompareFileDiff {
    pub repo: String,
    pub base: String,
    pub compared: String,
    pub path: String,
}
message!(VcCompareFileDiff, "vc.compareFileDiff", Query, String);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_30_comparar_refs_serializa_en_camel_case() {
        let q: VcCompareRefs =
            serde_json::from_str(r#"{"repo":"/r","base":"main","compared":"feature/x"}"#).unwrap();
        assert_eq!(q.compared, "feature/x");
        assert_eq!(VcCompareRefs::TYPE, "vc.compareRefs");
        assert_eq!(VcCompareFileDiff::TYPE, "vc.compareFileDiff");
        let dto = RefsComparisonDto {
            base: "main".into(),
            compared: "feature/x".into(),
            base_hash: "a".into(),
            compared_hash: "b".into(),
            merge_base: Some("c".into()),
            ahead: 2,
            behind: 1,
            state: CompareStateDto::FastForward,
            ahead_commits: vec![],
            behind_commits: vec![],
            files: vec![],
            base_paths: vec!["src/a.rs".into()],
            truncated: false,
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["state"], "fast-forward");
        assert_eq!(json["mergeBase"], "c");
        assert_eq!(json["basePaths"][0], "src/a.rs");
        assert_eq!(json["aheadCommits"], serde_json::json!([]));
        assert_eq!(
            serde_json::to_value(CompareStateDto::Diverged).unwrap(),
            "diverged"
        );
        let commit = CompareCommitDto {
            hash: "h".into(),
            short_hash: "h".into(),
            summary: "s".into(),
            author_name: "Ana".into(),
            author_email: "ana@x".into(),
            date: "2026-01-01T00:00:00+00:00".into(),
            files: vec!["a.rs".into()],
        };
        assert_eq!(serde_json::to_value(&commit).unwrap()["authorName"], "Ana");
    }
}
