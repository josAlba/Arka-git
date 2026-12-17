//! Tags (F-10).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagDto {
    pub name: String,
    pub head: String,
}

/// F-10: tag con metadatos para el listado de la barra lateral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagInfoDto {
    pub name: String,
    /// Commit al que apunta (ya «pelado» si el tag es anotado).
    pub head: String,
    pub annotated: bool,
    /// ISO 8601.
    pub date: String,
    /// Mensaje del tag anotado; `None` en los ligeros.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// El tag existe en al menos un remoto configurado.
    pub published: bool,
}

/// F-10: resultado del push de un tag concreto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagPushResultDto {
    pub name: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcTags {
    pub repo: String,
}
message!(VcTags, "vc.tags", Query, Vec<TagInfoDto>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcPublishedTags {
    pub repo: String,
}
message!(VcPublishedTags, "vc.publishedTags", Query, Vec<String>);

/// Crea un tag ligero (`message: None`) o anotado sobre `target`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTag {
    pub repo: String,
    pub name: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
message!(CreateTag, "vc.createTag", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteTag {
    pub repo: String,
    pub name: String,
    /// `true` para borrar también en el remoto (`git push origin :refs/tags/<tag>`).
    #[serde(default)]
    pub remote: bool,
}
message!(DeleteTag, "vc.deleteTag", Command, ());

/// Publica uno o varios tags; `names` vacío se interpreta como «todos».
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushTags {
    pub repo: String,
    #[serde(default)]
    pub names: Vec<String>,
}
message!(PushTags, "vc.pushTags", Command, Vec<TagPushResultDto>);
