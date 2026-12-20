//! F-26 (#229): lógica pura de la vista «Dependencias» (métricas, árbol de submódulos,
//! tono del estado y barra de Git LFS). Se prueba en nativo.

use arka_contract::{
    LfsBreakdownDto, LfsCategoryDto, LfsFileDto, LfsStatusDto, SubmoduleDto, SubmoduleStateDto,
};

/// Métricas de la cabecera.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubmoduleSummary {
    pub total: usize,
    /// Al día y sin cambios locales.
    pub synced: usize,
    /// Con commits nuevos en su rama remota (según el último fetch).
    pub updates: usize,
    /// Con cambios locales dentro.
    pub dirty: usize,
}

/// S13: el repositorio tiene dependencias si declara submódulos o usa Git LFS
/// (`uses_lfs`, o patrones/archivos gestionados aunque el indicador venga apagado).
pub fn has_dependencies(submodules: &[SubmoduleDto], lfs: &LfsStatusDto) -> bool {
    !submodules.is_empty() || lfs.uses_lfs || !lfs.patterns.is_empty() || !lfs.files.is_empty()
}

pub fn summary(list: &[SubmoduleDto]) -> SubmoduleSummary {
    SubmoduleSummary {
        total: list.len(),
        synced: list
            .iter()
            .filter(|s| s.state == SubmoduleStateDto::UpToDate && !s.dirty)
            .count(),
        updates: list.iter().filter(|s| s.behind.unwrap_or(0) > 0).count(),
        dirty: list.iter().filter(|s| s.dirty).count(),
    }
}

/// Tono del punto de estado: `ok`, `warn`, `danger` o `muted`.
pub fn status_tone(s: &SubmoduleDto) -> &'static str {
    match s.state {
        SubmoduleStateDto::Conflict => "danger",
        SubmoduleStateDto::Uninitialized => "muted",
        SubmoduleStateDto::Modified | SubmoduleStateDto::CommitDiffers => "warn",
        SubmoduleStateDto::UpToDate if s.dirty || s.behind.unwrap_or(0) > 0 => "warn",
        SubmoduleStateDto::UpToDate => "ok",
    }
}

/// Nodo del grafo «Estructura del repositorio»: índice en la lista y submódulos anidados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmoduleNode {
    pub index: usize,
    pub children: Vec<SubmoduleNode>,
}

/// Padre más cercano: el submódulo cuya ruta contiene a esta (`a` contiene `a/b`).
fn parent_of(list: &[SubmoduleDto], i: usize) -> Option<usize> {
    let path = &list[i].path;
    list.iter()
        .enumerate()
        .filter(|(j, p)| {
            *j != i
                && path.len() > p.path.len()
                && path.starts_with(p.path.as_str())
                && path.as_bytes()[p.path.len()] == b'/'
        })
        .max_by_key(|(_, p)| p.path.len())
        .map(|(j, _)| j)
}

/// Árbol de submódulos (en el orden de la lista) para el grafo.
pub fn submodule_tree(list: &[SubmoduleDto]) -> Vec<SubmoduleNode> {
    fn build(
        list: &[SubmoduleDto],
        parents: &[Option<usize>],
        parent: Option<usize>,
    ) -> Vec<SubmoduleNode> {
        (0..list.len())
            .filter(|&i| parents[i] == parent)
            .map(|i| SubmoduleNode {
                index: i,
                children: build(list, parents, Some(i)),
            })
            .collect()
    }
    let parents: Vec<Option<usize>> = (0..list.len()).map(|i| parent_of(list, i)).collect();
    build(list, &parents, None)
}

/// Ruta relativa al submódulo padre (`vendor/lib/deps/core` bajo `vendor/lib` → `deps/core`).
pub fn relative_path<'a>(path: &'a str, parent: Option<&str>) -> &'a str {
    parent
        .and_then(|p| path.strip_prefix(p))
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(path)
}

/// Segmento de la barra de LFS: categoría y porcentaje (0–100) del total.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LfsSegment {
    pub category: LfsCategoryDto,
    pub percent: f64,
}

/// Segmentos de la barra; sin tamaños conocidos se reparte por número de archivos.
pub fn lfs_segments(breakdown: &[LfsBreakdownDto]) -> Vec<LfsSegment> {
    let bytes: u64 = breakdown.iter().map(|b| b.bytes).sum();
    let files: u64 = breakdown.iter().map(|b| u64::from(b.files)).sum();
    let (weights, total): (Vec<u64>, u64) = if bytes > 0 {
        (breakdown.iter().map(|b| b.bytes).collect(), bytes)
    } else {
        (
            breakdown.iter().map(|b| u64::from(b.files)).collect(),
            files,
        )
    };
    if total == 0 {
        return Vec::new();
    }
    breakdown
        .iter()
        .zip(weights)
        .filter(|(_, w)| *w > 0)
        .map(|(b, w)| LfsSegment {
            category: b.category,
            percent: (w as f64) * 100.0 / (total as f64),
        })
        .collect()
}

/// Clase CSS estable por categoría de LFS.
pub fn category_class(category: LfsCategoryDto) -> &'static str {
    match category {
        LfsCategoryDto::Images => "images",
        LfsCategoryDto::Media => "media",
        LfsCategoryDto::Binaries => "binaries",
        LfsCategoryDto::Other => "other",
    }
}

/// F-26.12: estado local de un objeto de Git LFS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LfsObjectState {
    /// El archivo del árbol tiene el contenido real.
    Downloaded,
    /// El objeto está en `.git/lfs` (tras `fetch`) pero el árbol aún tiene el puntero.
    Cached,
    /// Solo el puntero.
    Pointer,
}

impl LfsObjectState {
    pub fn class(self) -> &'static str {
        match self {
            Self::Downloaded => "downloaded",
            Self::Cached => "cached",
            Self::Pointer => "pointer",
        }
    }
}

pub fn lfs_object_state(f: &LfsFileDto) -> LfsObjectState {
    if f.downloaded {
        LfsObjectState::Downloaded
    } else if f.cached == Some(true) {
        LfsObjectState::Cached
    } else {
        LfsObjectState::Pointer
    }
}

/// F-26.12: OID abreviado para la tabla (el completo va en el `title`).
pub fn short_oid(oid: &str) -> String {
    oid.chars().take(12).collect()
}

/// F-26.12: objetos que aún no están en el árbol (punteros o solo en caché).
pub fn lfs_missing(files: &[LfsFileDto]) -> usize {
    files.iter().filter(|f| !f.downloaded).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(path: &str, state: SubmoduleStateDto) -> SubmoduleDto {
        SubmoduleDto {
            name: path.into(),
            path: path.into(),
            url: None,
            expected_commit: None,
            current_commit: None,
            state,
            branch: None,
            ahead: None,
            behind: None,
            depth: 0,
            dirty: false,
        }
    }

    #[test]
    fn f_26_metricas_de_sincronizacion() {
        let mut lib = sub("vendor/lib", SubmoduleStateDto::UpToDate);
        lib.behind = Some(2);
        let mut sucio = sub("a", SubmoduleStateDto::UpToDate);
        sucio.dirty = true;
        let list = vec![
            lib,
            sub("docs/theme", SubmoduleStateDto::Uninitialized),
            sub("vendor/lib/deps/core", SubmoduleStateDto::UpToDate),
            sucio,
        ];
        let s = summary(&list);
        assert_eq!(
            s,
            SubmoduleSummary {
                total: 4,
                synced: 2,
                updates: 1,
                dirty: 1
            }
        );
        assert_eq!(status_tone(&list[0]), "warn");
        assert_eq!(status_tone(&list[1]), "muted");
        assert_eq!(status_tone(&list[2]), "ok");
        assert_eq!(status_tone(&list[3]), "warn");
        assert_eq!(
            status_tone(&sub("x", SubmoduleStateDto::Conflict)),
            "danger"
        );
    }

    #[test]
    fn f_26_arbol_de_submodulos_anidados() {
        let list = vec![
            sub("docs/theme", SubmoduleStateDto::UpToDate),
            sub("vendor/lib", SubmoduleStateDto::UpToDate),
            sub("vendor/lib/deps/core", SubmoduleStateDto::UpToDate),
            sub("vendor/lib/deps/core/x", SubmoduleStateDto::UpToDate),
            sub("vendor/library", SubmoduleStateDto::UpToDate),
        ];
        let tree = submodule_tree(&list);
        assert_eq!(
            tree.iter().map(|n| n.index).collect::<Vec<_>>(),
            vec![0, 1, 4]
        );
        assert_eq!(tree[1].children[0].index, 2);
        assert_eq!(tree[1].children[0].children[0].index, 3);
        assert!(
            tree[2].children.is_empty(),
            "vendor/library no es hijo de vendor/lib"
        );
        assert_eq!(
            relative_path("vendor/lib/deps/core", Some("vendor/lib")),
            "deps/core"
        );
        assert_eq!(relative_path("docs/theme", None), "docs/theme");
        assert!(submodule_tree(&[]).is_empty());
    }

    #[test]
    fn f_26_9_segmentos_de_la_barra_de_lfs() {
        let parts = vec![
            LfsBreakdownDto {
                category: LfsCategoryDto::Images,
                files: 1,
                bytes: 300,
            },
            LfsBreakdownDto {
                category: LfsCategoryDto::Other,
                files: 3,
                bytes: 100,
            },
        ];
        let segs = lfs_segments(&parts);
        assert_eq!(segs.len(), 2);
        assert!((segs[0].percent - 75.0).abs() < 1e-9);
        // Sin tamaños se reparte por número de archivos.
        let no_size: Vec<_> = parts
            .iter()
            .map(|p| LfsBreakdownDto {
                bytes: 0,
                ..p.clone()
            })
            .collect();
        let segs = lfs_segments(&no_size);
        assert!((segs[1].percent - 75.0).abs() < 1e-9);
        assert!(lfs_segments(&[]).is_empty());
        assert_eq!(category_class(LfsCategoryDto::Binaries), "binaries");
    }

    #[test]
    fn s13_hay_dependencias_con_submodulos_o_lfs() {
        let no_lfs = LfsStatusDto::default();
        assert!(!has_dependencies(&[], &no_lfs));
        assert!(has_dependencies(
            &[sub("lib", SubmoduleStateDto::UpToDate)],
            &no_lfs
        ));
        let lfs = LfsStatusDto {
            uses_lfs: true,
            ..LfsStatusDto::default()
        };
        assert!(has_dependencies(&[], &lfs));
        // El indicador puede venir apagado pero quedar patrones o archivos gestionados.
        let patterns = LfsStatusDto {
            patterns: vec!["*.psd".into()],
            ..LfsStatusDto::default()
        };
        assert!(has_dependencies(&[], &patterns));
        let files = LfsStatusDto {
            files: vec![LfsFileDto {
                path: "a.psd".into(),
                oid: "abc".into(),
                downloaded: true,
                size: None,
                cached: None,
            }],
            ..LfsStatusDto::default()
        };
        assert!(has_dependencies(&[], &files));
    }

    #[test]
    fn f_26_12_estado_y_oid_de_los_objetos_lfs() {
        let file = |downloaded, cached| LfsFileDto {
            path: "a.psd".into(),
            oid: "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393".into(),
            downloaded,
            size: None,
            cached,
        };
        assert_eq!(
            lfs_object_state(&file(true, Some(true))),
            LfsObjectState::Downloaded
        );
        assert_eq!(
            lfs_object_state(&file(false, Some(true))),
            LfsObjectState::Cached
        );
        assert_eq!(
            lfs_object_state(&file(false, None)),
            LfsObjectState::Pointer
        );
        assert_eq!(LfsObjectState::Cached.class(), "cached");
        assert_eq!(short_oid(&file(true, None).oid), "4d7a214614ab");
        assert_eq!(short_oid("abc"), "abc");
        assert_eq!(
            lfs_missing(&[file(true, None), file(false, Some(true)), file(false, None)]),
            2
        );
    }
}
