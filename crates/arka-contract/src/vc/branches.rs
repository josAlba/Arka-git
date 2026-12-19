//! Ramas: listado, validación, checkout, creación y borrado.

use crate::{OperationOutcomeDto, RemoteDto, TagDto, ValidationDto};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BranchKind {
    Local,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDto {
    pub name: String,
    pub short_name: String,
    pub kind: BranchKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    pub head: String,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Local: tiene rama remota equivalente. Remota: hay rama local que la sigue.
    pub counterpart: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchesDto {
    pub local: Vec<BranchDto>,
    pub remote: Vec<BranchDto>,
    pub tags: Vec<TagDto>,
    pub remotes: Vec<RemoteDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBranches {
    pub repo: String,
}
message!(VcBranches, "vc.branches", Query, BranchesDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateBranchName {
    pub name: String,
}
message!(
    ValidateBranchName,
    "vc.validateBranchName",
    Query,
    ValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkout {
    pub repo: String,
    #[serde(rename = "ref")]
    pub reference: String,
}
message!(Checkout, "vc.checkout", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBranch {
    pub repo: String,
    pub name: String,
    pub from: String,
    pub checkout: bool,
}
message!(CreateBranch, "vc.createBranch", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteBranch {
    pub repo: String,
    pub name: String,
    pub force: bool,
}
message!(DeleteBranch, "vc.deleteBranch", Command, ());

/// Motivo por el que una rama seleccionada no se borra (F-05, #407).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BranchDeleteSkipDto {
    Current,
    Worktree,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDeletePreviewEntryDto {
    pub name: String,
    pub exists: bool,
    pub is_current: bool,
    pub merged: bool,
    /// F-05 (#407): hash del último commit de la rama, para recuperarla manualmente.
    #[serde(default)]
    pub head: String,
    pub ahead: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worktree_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip: Option<BranchDeleteSkipDto>,
    pub needs_force: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDeletePreviewDto {
    pub entries: Vec<BranchDeletePreviewEntryDto>,
}

/// F-05 (#407): resumen de las ramas seleccionadas antes de borrarlas en lote.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBranchDeletePreview {
    pub repo: String,
    pub names: Vec<String>,
}
message!(
    VcBranchDeletePreview,
    "vc.branchDeletePreview",
    Query,
    BranchDeletePreviewDto
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BranchDeleteStatusDto {
    Deleted,
    Skipped,
    Failed,
}

/// Resultado por rama de un borrado en lote; un fallo no aborta las demás (F-05, #407).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDeleteResultDto {
    pub name: String,
    pub status: BranchDeleteStatusDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worktree_paths: Vec<String>,
}

/// F-05 (#407): borra varias ramas locales en un solo mensaje y devuelve el resultado de cada una.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteBranches {
    pub repo: String,
    pub names: Vec<String>,
    pub force: bool,
}
message!(
    DeleteBranches,
    "vc.deleteBranches",
    Command,
    OperationOutcomeDto
);
