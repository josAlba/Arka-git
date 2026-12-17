//! Git LFS y archivos grandes (F-26).

use serde::{Deserialize, Serialize};

/// F-26.2: archivo rastreado por LFS.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsFileDto {
    pub path: String,
    /// F-26.12: OID completo (`sha256`).
    pub oid: String,
    /// `false` = en el árbol solo está el puntero (falta `git lfs pull`).
    pub downloaded: bool,
    /// F-26.9: tamaño del objeto (`git lfs ls-files -s`), en bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// F-26.12: el objeto ya está en `.git/lfs` (tras `git lfs fetch`); solo con `--json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached: Option<bool>,
}

/// F-26.9: tipo de archivo para el desglose de Git LFS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LfsCategoryDto {
    Images,
    Media,
    Binaries,
    Other,
}

/// F-26.9: archivos y bytes de una categoría.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsBreakdownDto {
    pub category: LfsCategoryDto,
    pub files: u32,
    pub bytes: u64,
}

/// F-26.2: uso de Git LFS en el repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsStatusDto {
    /// `.gitattributes` declara `filter=lfs`.
    pub uses_lfs: bool,
    /// `git lfs` está disponible.
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub files: Vec<LfsFileDto>,
    /// F-26.14: el filtro y los hooks de LFS están activos en este repositorio (`git lfs install`).
    #[serde(default)]
    pub hooks_installed: bool,
    /// F-26.9: suma de los tamaños conocidos.
    #[serde(default)]
    pub total_bytes: u64,
    /// F-26.9: desglose por tipo (solo categorías con archivos, de mayor a menor).
    #[serde(default)]
    pub breakdown: Vec<LfsBreakdownDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLfsStatus {
    pub repo: String,
}
message!(VcLfsStatus, "vc.lfs.status", Query, LfsStatusDto);

/// F-26.2: `git lfs pull` (streaming de progreso).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LfsPull {
    pub repo: String,
    /// F-26.13: solo esta ruta (`--include=<ruta>`); sin ella, todos los objetos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<String>,
}
message!(LfsPull, "vc.lfs.pull", Command, ());

/// F-26.13: `git lfs fetch` (descarga a `.git/lfs` sin tocar el árbol; streaming de progreso).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LfsFetch {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<String>,
}
message!(LfsFetch, "vc.lfs.fetch", Command, ());

/// F-26.14: problema que informa `git lfs fsck`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsFsckIssueDto {
    /// `objects` o `pointer`.
    pub scope: String,
    /// `corruptObject`, `openError`, `nonCanonicalPointer`, `unexpectedGitObject`…
    pub kind: String,
    pub detail: String,
}

/// F-26.14: resultado de la comprobación de integridad.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsFsckDto {
    pub ok: bool,
    #[serde(default)]
    pub issues: Vec<LfsFsckIssueDto>,
    /// Salida de `git lfs fsck` (recortada).
    #[serde(default)]
    pub output: String,
}

/// F-26.14: `git lfs fsck --dry-run` (no mueve los objetos dañados: no muta).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLfsFsck {
    pub repo: String,
}
message!(VcLfsFsck, "vc.lfs.fsck", Query, LfsFsckDto);

/// F-26.10: archivo grande que convendría llevar a Git LFS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFileDto {
    pub path: String,
    pub size: u64,
    /// `true` = ya está en el último commit; `false` = archivo nuevo sin seguimiento.
    pub tracked: bool,
    /// Patrón de LFS recomendado (`*.psd` o la propia ruta si no tiene extensión).
    pub pattern: String,
}

/// F-26.10: patrón recomendado con los archivos que cubriría.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsSuggestionDto {
    pub pattern: String,
    pub files: u32,
    pub bytes: u64,
}

/// F-26.10: detector de archivos grandes fuera de LFS.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFilesDto {
    pub threshold_bytes: u64,
    /// Más grandes primero (100 como máximo).
    #[serde(default)]
    pub files: Vec<LargeFileDto>,
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub suggestions: Vec<LfsSuggestionDto>,
}

/// F-26.10: archivos del último commit y nuevos sin seguimiento que superan el umbral (no muta).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcLargeFiles {
    pub repo: String,
    /// Umbral en MB (por defecto 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_mb: Option<u32>,
}
message!(VcLargeFiles, "vc.lfs.largeFiles", Query, LargeFilesDto);

/// F-26.11: vista previa de «Configurar LFS» (patrones validados y comandos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsTrackPreviewDto {
    #[serde(default)]
    pub install: bool,
    /// Patrones nuevos que se añadirán (sin los que ya estaban).
    #[serde(default)]
    pub track: Vec<String>,
    /// Patrones que se dejarán de gestionar.
    #[serde(default)]
    pub untrack: Vec<String>,
    /// Patrones pedidos que ya estaban en `.gitattributes`.
    #[serde(default)]
    pub already: Vec<String>,
    /// Comandos equivalentes, en orden.
    #[serde(default)]
    pub commands: Vec<String>,
    /// `git-lfs` está instalado (si no, no se puede confirmar).
    #[serde(default)]
    pub lfs_installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLfsTrackPreview {
    pub repo: String,
    #[serde(default)]
    pub install: bool,
    #[serde(default)]
    pub track: Vec<String>,
    #[serde(default)]
    pub untrack: Vec<String>,
}
message!(
    VcLfsTrackPreview,
    "vc.lfs.trackPreview",
    Query,
    LfsTrackPreviewDto
);

/// F-26.11: `git lfs install --local` (opcional) y `git lfs track/untrack`. Solo cambia `.gitattributes`
/// y la configuración local; no hace commit ni migra archivos ya confirmados.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigureLfs {
    pub repo: String,
    #[serde(default)]
    pub install: bool,
    #[serde(default)]
    pub track: Vec<String>,
    #[serde(default)]
    pub untrack: Vec<String>,
}
message!(ConfigureLfs, "vc.lfs.configure", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_26_12_a_f_26_15_objetos_acciones_y_clon_sin_lfs() {
        let pull: LfsPull = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(pull.include, None);
        let fetch: LfsFetch = serde_json::from_str(r#"{"repo":"/r","include":"a.psd"}"#).unwrap();
        assert_eq!(fetch.include.as_deref(), Some("a.psd"));
        assert_eq!(LfsFetch::TYPE, "vc.lfs.fetch");
        assert_eq!(VcLfsFsck::TYPE, "vc.lfs.fsck");
        let fsck = LfsFsckDto {
            ok: false,
            issues: vec![LfsFsckIssueDto {
                scope: "objects".into(),
                kind: "corruptObject".into(),
                detail: "a.bin".into(),
            }],
            output: String::new(),
        };
        assert_eq!(
            serde_json::to_value(&fsck).unwrap()["issues"][0]["kind"],
            "corruptObject"
        );
        let status = LfsStatusDto {
            hooks_installed: true,
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(&status).unwrap()["hooksInstalled"],
            true
        );
        let clone: CloneRepository = serde_json::from_str(
            r#"{"url":"u","parentDir":"/p","directoryName":"d","skipLfs":true}"#,
        )
        .unwrap();
        assert!(clone.skip_lfs);
        let old: CloneRepository =
            serde_json::from_str(r#"{"url":"u","parentDir":"/p","directoryName":"d"}"#).unwrap();
        assert!(!old.skip_lfs);
    }

    #[test]
    fn f_26_9_a_f_26_11_lfs_y_archivos_grandes_en_camel_case() {
        let file: LfsFileDto =
            serde_json::from_str(r#"{"path":"a.psd","oid":"x","downloaded":true}"#).unwrap();
        assert_eq!(file.size, None);
        let status = LfsStatusDto {
            total_bytes: 10,
            breakdown: vec![LfsBreakdownDto {
                category: LfsCategoryDto::Images,
                files: 1,
                bytes: 10,
            }],
            ..Default::default()
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["totalBytes"], 10);
        assert_eq!(json["breakdown"][0]["category"], "images");
        let q: VcLargeFiles = serde_json::from_str(r#"{"repo":"/r","thresholdMb":5}"#).unwrap();
        assert_eq!(q.threshold_mb, Some(5));
        let c: ConfigureLfs = serde_json::from_str(r#"{"repo":"/r","track":["*.psd"]}"#).unwrap();
        assert!(!c.install && c.untrack.is_empty());
        let p = LfsTrackPreviewDto {
            lfs_installed: true,
            ..Default::default()
        };
        assert_eq!(serde_json::to_value(&p).unwrap()["lfsInstalled"], true);
    }
}
