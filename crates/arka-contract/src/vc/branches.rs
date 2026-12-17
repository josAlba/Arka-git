//! Ramas: listado, validación, checkout, creación y borrado.

use crate::{RemoteDto, TagDto, ValidationDto};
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
