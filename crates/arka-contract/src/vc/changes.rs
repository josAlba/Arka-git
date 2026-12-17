//! Estado, diffs, staging y commit (F-04, F-05).

use crate::ValidationDto;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileState {
    Unmodified,
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    Typechange,
    Untracked,
    Ignored,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChangeDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    pub index: FileState,
    pub worktree: FileState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RepoOperation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    /// F-36: `git am` detenido (marcador `rebase-apply/applying`).
    Am,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusDto {
    pub branch: Option<String>,
    pub detached: bool,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<FileChangeDto>,
    pub unstaged: Vec<FileChangeDto>,
    pub conflicted: Vec<FileChangeDto>,
    pub operation: Option<RepoOperation>,
    pub can_commit: bool,
    /// F-26.1: entradas que son submódulos con cambios (para no pintarlas como archivos).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub submodules: Vec<SubmoduleChangeDto>,
}

/// F-26.1: cambio de un submódulo según `git status --porcelain=v2` (campo `S<c><m><u>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleChangeDto {
    pub path: String,
    /// El commit del submódulo no es el registrado en el repositorio.
    pub commit_changed: bool,
    /// Hay cambios con seguimiento dentro del submódulo.
    pub modified: bool,
    /// Hay archivos sin seguimiento dentro del submódulo.
    pub untracked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcStatus {
    pub repo: String,
}
message!(VcStatus, "vc.status", Query, StatusDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcDiff {
    pub repo: String,
    pub path: String,
    pub staged: bool,
}
message!(VcDiff, "vc.diff", Query, String);

/// Tipo de línea de un diff unificado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffLineKindDto {
    Context,
    Add,
    Remove,
}

/// Línea de un hunk. `index` es la posición dentro del hunk y se usa en la selección.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLineDto {
    pub index: u32,
    pub kind: DiffLineKindDto,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_no: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_no: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_newline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunkDto {
    pub index: u32,
    pub old_start: u32,
    pub old_count: u32,
    pub new_start: u32,
    pub new_count: u32,
    /// Texto tras el `@@` de cierre (incluye el espacio inicial).
    pub section: String,
    pub lines: Vec<DiffLineDto>,
}

/// Diff estructurado de un archivo del árbol de trabajo (F-04.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiffDto {
    pub path: String,
    /// Huella del diff original: el comando la reenvía para detectar cambios concurrentes.
    pub fingerprint: String,
    pub binary: bool,
    pub added: u32,
    pub removed: u32,
    pub hunks: Vec<DiffHunkDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcFileDiff {
    pub repo: String,
    pub path: String,
    pub staged: bool,
}
message!(VcFileDiff, "vc.fileDiff", Query, FileDiffDto);

/// Operación de una selección parcial sobre el índice o el árbol de trabajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffApplyModeDto {
    Stage,
    Unstage,
    Discard,
}

/// Hunk seleccionado. `lines` son índices dentro de `DiffHunkDto.lines`; vacío = todo el hunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HunkSelectionDto {
    pub hunk: u32,
    #[serde(default)]
    pub lines: Vec<u32>,
}

/// Aplica una selección de hunks/líneas (F-04.2 stage/unstage, F-04.3 discard).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyDiffSelection {
    pub repo: String,
    pub path: String,
    /// `FileDiffDto.fingerprint` devuelto por la query.
    pub fingerprint: String,
    pub mode: DiffApplyModeDto,
    pub hunks: Vec<HunkSelectionDto>,
}
message!(ApplyDiffSelection, "vc.applyDiffSelection", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateCommitMessage {
    pub summary: String,
    pub body: String,
}
message!(
    ValidateCommitMessage,
    "vc.validateCommitMessage",
    Query,
    ValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stage {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(Stage, "vc.stage", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unstage {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(Unstage, "vc.unstage", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Discard {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(Discard, "vc.discard", Command, ());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashDto {
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commit {
    pub repo: String,
    pub summary: String,
    pub body: String,
    pub amend: bool,
    /// #362: «Saltar hooks» (`git commit --no-verify`).
    #[serde(default)]
    pub no_verify: bool,
}
message!(Commit, "vc.commit.create", Command, HashDto);
