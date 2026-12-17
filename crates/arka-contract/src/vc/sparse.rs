//! Sparse checkout y clonado parcial (F-40).

use serde::{Deserialize, Serialize};

/// F-40.1: filtro de clonado parcial (`git clone --filter=…`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PartialCloneFilterDto {
    /// `--filter=blob:none`: historial completo, contenidos bajo demanda.
    BlobNone,
    /// `--filter=tree:0`: ni árboles ni contenidos hasta que hagan falta.
    TreeZero,
}

impl PartialCloneFilterDto {
    /// Valor del argumento `--filter=` de git.
    pub fn git_spec(self) -> &'static str {
        match self {
            Self::BlobNone => "blob:none",
            Self::TreeZero => "tree:0",
        }
    }
}

/// F-40.2: modo del working tree (completo, parcial, sparse o ambos).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CheckoutModeDto {
    #[default]
    Full,
    Partial,
    Sparse,
    PartialSparse,
}

/// F-40.2: estado de sparse checkout y clonado parcial del worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SparseCheckoutDto {
    pub mode: CheckoutModeDto,
    /// `core.sparseCheckout`.
    pub sparse: bool,
    /// `core.sparseCheckoutCone` (solo se gestionan patrones cone).
    #[serde(default)]
    pub cone: bool,
    /// `remote.<r>.partialclonefilter` del primer remoto que lo tenga.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial_filter: Option<String>,
    /// Remoto promisor (el del filtro).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial_remote: Option<String>,
    /// Carpetas incluidas (`git sparse-checkout list`); vacío si no es sparse.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Carpetas de primer nivel de HEAD (para mostrar cuáles están presentes).
    #[serde(default)]
    pub top_level: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcSparseCheckout {
    pub repo: String,
}
message!(VcSparseCheckout, "vc.sparse", Query, SparseCheckoutDto);

/// F-40.3: qué cambia al aplicar un conjunto de rutas (o al desactivar con `paths: None`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SparsePreviewDto {
    /// Carpetas de primer nivel que aparecen.
    #[serde(default)]
    pub appear: Vec<String>,
    /// Carpetas de primer nivel que desaparecen.
    #[serde(default)]
    pub disappear: Vec<String>,
    /// Archivos con cambios sin commit que quedarían fuera del conjunto.
    #[serde(default)]
    pub at_risk: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcSparsePreview {
    pub repo: String,
    /// `None` = desactivar sparse (todo vuelve a aparecer).
    #[serde(default)]
    pub paths: Option<Vec<String>>,
}
message!(
    VcSparsePreview,
    "vc.sparse.preview",
    Query,
    SparsePreviewDto
);

/// F-40.3: sustituye el conjunto de carpetas (`git sparse-checkout set --cone`).
/// Si hay cambios sin commit fuera del nuevo conjunto exige `confirmed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetSparsePaths {
    pub repo: String,
    pub paths: Vec<String>,
    #[serde(default)]
    pub confirmed: bool,
}
message!(SetSparsePaths, "vc.sparse.set", Command, ());

/// F-40.3: añade carpetas al conjunto (`git sparse-checkout add`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddSparsePaths {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(AddSparsePaths, "vc.sparse.add", Command, ());

/// F-40.4: activa (equivale a `init --cone` sin patrones previos) o desactiva (`disable`).
/// Activar deja solo los archivos de la raíz: con cambios fuera exige `confirmed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetSparseEnabled {
    pub repo: String,
    pub enabled: bool,
    #[serde(default)]
    pub confirmed: bool,
}
message!(SetSparseEnabled, "vc.sparse.setEnabled", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_40_sparse_y_clonado_parcial_serializan_en_camel_case() {
        let clone: CloneRepository =
            serde_json::from_str(r#"{"url":"u","parentDir":"/p","directoryName":"d"}"#).unwrap();
        assert!(clone.filter.is_none() && clone.sparse.is_none());
        let json = serde_json::to_value(&clone).unwrap();
        assert!(json.get("filter").is_none() && json.get("sparse").is_none());
        let clone: CloneRepository = serde_json::from_str(
            r#"{"url":"u","parentDir":"/p","directoryName":"d","filter":"tree-zero","sparse":["apps/web"]}"#,
        )
        .unwrap();
        assert_eq!(clone.filter, Some(PartialCloneFilterDto::TreeZero));
        assert_eq!(clone.filter.unwrap().git_spec(), "tree:0");
        assert_eq!(PartialCloneFilterDto::BlobNone.git_spec(), "blob:none");
        assert_eq!(clone.sparse, Some(vec!["apps/web".to_string()]));
        let dto = SparseCheckoutDto {
            mode: CheckoutModeDto::PartialSparse,
            sparse: true,
            cone: true,
            partial_filter: Some("blob:none".into()),
            partial_remote: Some("origin".into()),
            paths: vec!["apps".into()],
            top_level: vec!["apps".into(), "libs".into()],
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["mode"], "partial-sparse");
        assert_eq!(json["partialFilter"], "blob:none");
        assert_eq!(json["topLevel"][1], "libs");
        let preview: SparsePreviewDto = serde_json::from_str("{}").unwrap();
        assert!(preview.at_risk.is_empty());
        let set: SetSparsePaths = serde_json::from_str(r#"{"repo":"/r","paths":[]}"#).unwrap();
        assert!(!set.confirmed);
        let q: VcSparsePreview = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert!(q.paths.is_none());
    }
}
