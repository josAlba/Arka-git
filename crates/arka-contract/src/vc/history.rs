//! Historial, detalle de commit, historial de archivo y blame (F-02).

use crate::WorktreeChipDto;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MergesFilter {
    #[default]
    All,
    Only,
    Exclude,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryFilterDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<String>,
    /// AAAA-MM-DD
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// AAAA-MM-DD
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default)]
    pub merges: MergesFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterKey {
    Text,
    Author,
    Branches,
    Since,
    Until,
    Path,
    Hash,
    Merges,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterChipDto {
    pub key: FilterKey,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    Local,
    Remote,
    Tag,
    Head,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefLocation {
    Local,
    Remote,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefLabelDto {
    pub name: String,
    pub kind: RefKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<RefLocation>,
    #[serde(default)]
    pub is_current: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    Straight,
    Merge,
    Fork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdgeDto {
    pub from: u32,
    pub to: u32,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphRowDto {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    pub date: String,
    pub refs: Vec<RefLabelDto>,
    pub lane: u32,
    pub color: u32,
    pub edges: Vec<GraphEdgeDto>,
    pub width: u32,
    /// Worktrees cuyo HEAD es este commit, con su color estable (F-16.6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worktrees: Vec<WorktreeChipDto>,
    /// Commit local aún no subido al upstream.
    pub unpushed: bool,
    /// Commit del remoto aún no integrado en local.
    pub remote_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphPageDto {
    pub rows: Vec<GraphRowDto>,
    pub has_more: bool,
    pub chips: Vec<FilterChipDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitFileDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    /// A, M, D, R, C, T o U
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetailDto {
    pub hash: String,
    pub parents: Vec<String>,
    pub summary: String,
    pub body: String,
    pub author_name: String,
    pub author_email: String,
    pub author_date: String,
    pub committer_name: String,
    pub committer_date: String,
    pub files: Vec<CommitFileDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorDto {
    pub name: String,
    pub email: String,
    pub commits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcHistory {
    pub repo: String,
    pub filter: HistoryFilterDto,
    pub skip: u32,
    pub limit: u32,
}
message!(VcHistory, "vc.history", Query, GraphPageDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitDetail {
    pub repo: String,
    pub hash: String,
    /// #94: padre contra el que calcular el diff en merges; `None` = primer padre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}
message!(VcCommitDetail, "vc.commit", Query, CommitDetailDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitFileDiff {
    pub repo: String,
    pub hash: String,
    pub path: String,
    /// #94: padre contra el que calcular el diff en merges; `None` = primer padre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}
message!(VcCommitFileDiff, "vc.commitFileDiff", Query, String);

/// F-11: commit que tocó un archivo concreto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistoryEntryDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601.
    pub date: String,
    /// `A`, `M`, `D`, `R`, `C`, `T`…
    pub status: String,
    /// Ruta del archivo en ese commit (es la anterior tras un renombrado).
    #[serde(default)]
    pub path: String,
    /// Ruta anterior cuando el commit renombró o copió el archivo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_path: Option<String>,
}

/// F-11: página del historial de un archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistoryPageDto {
    pub rows: Vec<FileHistoryEntryDto>,
    pub has_more: bool,
}

/// F-11: una línea de blame con su número en el archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameLineDto {
    pub line_no: u32,
    pub text: String,
}

/// F-11: líneas consecutivas atribuidas al mismo commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameGroupDto {
    pub hash: String,
    pub short_hash: String,
    pub author_name: String,
    pub author_email: String,
    pub date: String,
    pub summary: String,
    /// Líneas del archivo que aún no tienen commit.
    pub uncommitted: bool,
    pub lines: Vec<BlameLineDto>,
}

/// F-11: blame completo de un archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameDto {
    pub path: String,
    /// git no puede atribuir líneas de un archivo binario.
    pub binary: bool,
    pub total_lines: u32,
    pub groups: Vec<BlameGroupDto>,
}

/// F-11: historial de un archivo (`git log --follow`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcFileHistory {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub skip: u32,
    pub limit: u32,
}
message!(VcFileHistory, "vc.fileHistory", Query, FileHistoryPageDto);

/// F-11: blame de un archivo (`git blame --line-porcelain`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBlame {
    pub repo: String,
    pub path: String,
}
message!(VcBlame, "vc.blame", Query, BlameDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcAuthors {
    pub repo: String,
}
message!(VcAuthors, "vc.authors", Query, Vec<AuthorDto>);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn el_filtro_vacio_se_serializa_compacto() {
        assert_eq!(
            serde_json::to_string(&HistoryFilterDto::default()).unwrap(),
            r#"{"merges":"all"}"#
        );
    }

    #[test]
    fn f_02_3_las_queries_de_commit_aceptan_un_padre_opcional() {
        let sin_padre: VcCommitDetail =
            serde_json::from_str(r#"{"repo":"/r","hash":"abc"}"#).unwrap();
        assert_eq!(sin_padre.parent, None);
        let con_padre: VcCommitDetail =
            serde_json::from_str(r#"{"repo":"/r","hash":"abc","parent":"def"}"#).unwrap();
        assert_eq!(con_padre.parent.as_deref(), Some("def"));
        let diff: VcCommitFileDiff =
            serde_json::from_str(r#"{"repo":"/r","hash":"abc","path":"a.rs"}"#).unwrap();
        assert_eq!(diff.parent, None);
        assert_eq!(
            serde_json::to_string(&diff).unwrap(),
            r#"{"repo":"/r","hash":"abc","path":"a.rs"}"#
        );
    }
}
