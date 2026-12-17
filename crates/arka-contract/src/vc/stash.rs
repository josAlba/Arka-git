//! Stash.

use crate::OperationOutcomeDto;
use serde::{Deserialize, Serialize};

/// Guarda los cambios sin commit en el stash.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stash {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default)]
    pub include_untracked: bool,
}
message!(Stash, "vc.stash", Command, ());

/// F-09: entrada de `git stash list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StashDto {
    /// Posición en la pila (`stash@{index}`).
    pub index: u32,
    pub commit: String,
    /// Mensaje guardado, sin el prefijo `WIP on …`.
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// ISO 8601.
    pub date: String,
    /// #364: commit sobre el que se creó; con él el stash se dibuja en el grafo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcStashes {
    pub repo: String,
}
message!(VcStashes, "vc.stashes", Query, Vec<StashDto>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcStashDiff {
    pub repo: String,
    pub index: u32,
}
message!(VcStashDiff, "vc.stashDiff", Query, String);

/// Recupera (y elimina) un stash; si no se indica índice, el último.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StashPop {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<u32>,
}
message!(StashPop, "vc.stashPop", Command, OperationOutcomeDto);

/// F-09: aplica un stash sin borrarlo de la pila.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashApply {
    pub repo: String,
    pub index: u32,
}
message!(StashApply, "vc.stashApply", Command, OperationOutcomeDto);

/// F-09: borra un stash de la pila sin aplicarlo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashDrop {
    pub repo: String,
    pub index: u32,
}
message!(StashDrop, "vc.stashDrop", Command, ());
