//! F-37: visor de imágenes y binarios.

use serde::{Deserialize, Serialize};

/// F-37.4: tamaño máximo (bytes) de un lado que se lee para previsualizarlo. Por encima, solo
/// metadatos y la acción «Abrir en el visor del sistema».
pub const BLOB_PREVIEW_LIMIT: u64 = 10 * 1024 * 1024;

/// F-37: de dónde sale un lado del diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BlobSideDto {
    /// Versión en una revisión (`git cat-file` de `<rev>:<ruta>`).
    Rev { rev: String },
    /// Versión preparada en el índice (`:<ruta>`).
    Index,
    /// Archivo del árbol de trabajo en disco.
    WorkTree,
}

/// F-37: clase de contenido detectada (por cabecera y extensión).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlobKindDto {
    Image,
    Binary,
    Text,
    /// Puntero de Git LFS (el contenido real no está en el repositorio, #206).
    LfsPointer,
}

/// F-37.5: metadatos de un puntero de Git LFS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsPointerDto {
    pub oid: String,
    pub size: u64,
}

/// F-37: un lado de un archivo binario o imagen en un diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobDto {
    pub path: String,
    /// `false` si el lado no existe (archivo añadido o borrado).
    pub exists: bool,
    pub size: u64,
    pub mime: String,
    pub kind: BlobKindDto,
    /// Formato de imagen legible (`PNG`, `JPEG`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Hash corto del blob (7 caracteres).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_hash: Option<String>,
    /// Contenido en base64, solo para imágenes dentro del límite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// Supera [`BLOB_PREVIEW_LIMIT`]: no se lee el contenido.
    #[serde(default)]
    pub too_large: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lfs: Option<LfsPointerDto>,
}

/// F-37: un lado (revisión, índice o disco) de un archivo para el visor de binarios.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBlob {
    pub repo: String,
    pub path: String,
    pub side: BlobSideDto,
}
message!(VcBlob, "vc.blob", Query, BlobDto);

/// F-37.4: abre un lado en el visor del sistema (las revisiones se copian a un temporal).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenBlob {
    pub repo: String,
    pub path: String,
    pub side: BlobSideDto,
}
message!(OpenBlob, "shell.openBlob", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_37_el_lado_del_blob_viaja_etiquetado() {
        let rev = serde_json::to_string(&BlobSideDto::Rev { rev: "HEAD".into() }).unwrap();
        assert_eq!(rev, r#"{"kind":"rev","rev":"HEAD"}"#);
        assert_eq!(
            serde_json::to_string(&BlobSideDto::WorkTree).unwrap(),
            r#"{"kind":"workTree"}"#
        );
        assert_eq!(
            serde_json::from_str::<BlobSideDto>(r#"{"kind":"index"}"#).unwrap(),
            BlobSideDto::Index
        );
        assert_eq!(
            serde_json::to_value(BlobKindDto::LfsPointer).unwrap(),
            "lfsPointer"
        );
    }

    #[test]
    fn f_37_un_blob_ausente_no_serializa_campos_vacios() {
        let dto: BlobDto = serde_json::from_str(
            r#"{"path":"a.png","exists":false,"size":0,"mime":"image/png","kind":"image"}"#,
        )
        .unwrap();
        assert!(!dto.too_large);
        let json = serde_json::to_string(&dto).unwrap();
        assert!(!json.contains("data"), "{json}");
        assert!(!json.contains("lfs"), "{json}");
    }
}
