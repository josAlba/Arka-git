//! F-37: visor de imágenes y binarios en el diff. Lógica pura (se prueba en nativo).
//!
//! Decide qué archivos de un patch se previsualizan (binarios, imágenes y punteros de Git LFS),
//! de qué lado sale cada versión en cada pantalla y cómo se presentan sus metadatos.

use arka_contract::{BlobDto, BlobSideDto, FileDiffDto};

use crate::format::format_size;

const LFS_VERSION: &str = "version https://git-lfs.github.com/spec/v1";

/// Archivo de un patch que se muestra con el visor de binarios.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFile {
    /// Ruta en el lado anterior; `None` si se añadió.
    pub old_path: Option<String>,
    /// Ruta en el lado nuevo; `None` si se borró.
    pub new_path: Option<String>,
    /// git lo trata como binario (`Binary files … differ`).
    pub binary: bool,
    /// El texto del diff es un puntero de Git LFS.
    pub lfs: bool,
}

impl PreviewFile {
    /// Ruta para mostrar: la nueva o, si se borró, la anterior.
    pub fn path(&self) -> &str {
        self.new_path
            .as_deref()
            .or(self.old_path.as_deref())
            .unwrap_or("")
    }
}

/// ¿La ruta anuncia una imagen que el visor sabe mostrar?
pub fn is_image_path(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "gif" | "webp" | "svg" | "avif"
        )
}

/// Ruta de una cabecera (`a/x`, `b/x`, `"a/x y"` o `/dev/null`).
fn header_path(raw: &str) -> Option<String> {
    let raw = raw.trim_end_matches(['\t', '\r']).trim();
    let raw = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(raw);
    if raw == "/dev/null" {
        return None;
    }
    let path = raw
        .strip_prefix("a/")
        .or_else(|| raw.strip_prefix("b/"))
        .unwrap_or(raw);
    (!path.is_empty()).then(|| path.to_string())
}

#[derive(Default)]
struct Section {
    git_old: Option<String>,
    git_new: Option<String>,
    old: Option<Option<String>>,
    new: Option<Option<String>>,
    binary: bool,
    lfs: bool,
    added: bool,
    deleted: bool,
}

impl Section {
    fn finish(self) -> Option<PreviewFile> {
        let old = match self.old {
            Some(p) => p,
            None if self.added => None,
            None => self.git_old.clone(),
        };
        let new = match self.new {
            Some(p) => p,
            None if self.deleted => None,
            None => self.git_new.clone(),
        };
        let file = PreviewFile {
            old_path: old,
            new_path: new,
            binary: self.binary,
            lfs: self.lfs,
        };
        let path = file.path();
        (!path.is_empty() && (file.binary || file.lfs || is_image_path(path))).then_some(file)
    }
}

/// `diff --git a/x b/y`: separa por el último ` b/` (las rutas pueden tener espacios).
fn git_header(rest: &str) -> (Option<String>, Option<String>) {
    match rest.rfind(" b/") {
        Some(at) => (header_path(&rest[..at]), header_path(&rest[at + 1..])),
        None => (None, None),
    }
}

/// Archivos del patch que se previsualizan: binarios, imágenes (aunque git las trate como texto,
/// como el SVG) y punteros de Git LFS.
pub fn preview_files(patch: &str) -> Vec<PreviewFile> {
    let mut out = Vec::new();
    let mut current: Option<Section> = None;
    let mut in_hunk = false;
    for line in patch.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(file) = current.take().and_then(Section::finish) {
                out.push(file);
            }
            let (git_old, git_new) = git_header(rest);
            current = Some(Section {
                git_old,
                git_new,
                ..Default::default()
            });
            in_hunk = false;
            continue;
        }
        let Some(s) = current.as_mut() else {
            continue;
        };
        if line.starts_with("@@") {
            in_hunk = true;
            continue;
        }
        if in_hunk {
            let body = line.get(1..).unwrap_or("");
            if body.trim_end() == LFS_VERSION {
                s.lfs = true;
            }
            continue;
        }
        if line.starts_with("new file mode") {
            s.added = true;
        } else if line.starts_with("deleted file mode") {
            s.deleted = true;
        } else if let Some(p) = line.strip_prefix("rename from ") {
            s.old = Some(Some(p.to_string()));
        } else if let Some(p) = line.strip_prefix("rename to ") {
            s.new = Some(Some(p.to_string()));
        } else if let Some(p) = line.strip_prefix("--- ") {
            s.old = Some(header_path(p));
        } else if let Some(p) = line.strip_prefix("+++ ") {
            s.new = Some(header_path(p));
        } else if line == "GIT binary patch" {
            s.binary = true;
        } else if let Some(rest) = line.strip_prefix("Binary files ") {
            s.binary = true;
            if let Some((a, b)) = rest
                .strip_suffix(" differ")
                .and_then(|r| r.split_once(" and "))
            {
                s.old = Some(header_path(a));
                s.new = Some(header_path(b));
            }
        }
    }
    if let Some(file) = current.and_then(Section::finish) {
        out.push(file);
    }
    out
}

/// Archivo de Cambios (diff estructurado) que se previsualiza: binario, imagen o puntero LFS.
/// Los dos lados usan la misma ruta; el que no exista se muestra como añadido o borrado.
pub fn file_diff_preview(diff: &FileDiffDto) -> Option<PreviewFile> {
    let lfs = diff
        .hunks
        .iter()
        .flat_map(|h| &h.lines)
        .any(|l| l.text.trim_end() == LFS_VERSION);
    (diff.binary || lfs || is_image_path(&diff.path)).then(|| PreviewFile {
        old_path: Some(diff.path.clone()),
        new_path: Some(diff.path.clone()),
        binary: diff.binary,
        lfs,
    })
}

/// Lados de un commit: su padre (el elegido en un merge o el primero) y el propio commit.
pub fn commit_sides(hash: &str, parent: Option<&str>) -> (BlobSideDto, BlobSideDto) {
    let old = parent.map_or_else(|| format!("{hash}^"), str::to_string);
    (
        BlobSideDto::Rev { rev: old },
        BlobSideDto::Rev {
            rev: hash.to_string(),
        },
    )
}

/// Lados en Cambios: preparado = HEAD → índice; sin preparar = índice → disco.
pub fn working_sides(staged: bool) -> (BlobSideDto, BlobSideDto) {
    if staged {
        (BlobSideDto::Rev { rev: "HEAD".into() }, BlobSideDto::Index)
    } else {
        (BlobSideDto::Index, BlobSideDto::WorkTree)
    }
}

/// Lados de un stash: el commit sobre el que se guardó y el estado guardado.
pub fn stash_sides(index: u32) -> (BlobSideDto, BlobSideDto) {
    (
        BlobSideDto::Rev {
            rev: format!("stash@{{{index}}}^1"),
        },
        BlobSideDto::Rev {
            rev: format!("stash@{{{index}}}"),
        },
    )
}

/// Lados de una comparación (F-30): del merge base (o la base si no hay) a la comparada.
pub fn compare_sides(
    base_hash: &str,
    compared_hash: &str,
    merge_base: Option<&str>,
) -> (BlobSideDto, BlobSideDto) {
    (
        BlobSideDto::Rev {
            rev: merge_base.unwrap_or(base_hash).to_string(),
        },
        BlobSideDto::Rev {
            rev: compared_hash.to_string(),
        },
    )
}

/// URL `data:` de una imagen (el SVG también va en `<img>`: nunca se inserta en el DOM).
pub fn data_url(blob: &BlobDto) -> Option<String> {
    let data = blob.data.as_deref()?;
    Some(format!("data:{};base64,{data}", blob.mime))
}

/// `640 × 480`.
pub fn dimensions_label(blob: &BlobDto) -> Option<String> {
    Some(format!("{} × {}", blob.width?, blob.height?))
}

/// Metadatos de un lado: `PNG · 640 × 480 · 12 KB`.
pub fn meta_label(blob: &BlobDto) -> String {
    let mut parts = Vec::new();
    if let Some(f) = &blob.format {
        parts.push(f.clone());
    }
    if let Some(d) = dimensions_label(blob) {
        parts.push(d);
    }
    parts.push(format_size(blob.size));
    parts.join(" · ")
}

/// Diferencia de tamaño con signo (`+1.5 KB`, `−300 B`, `±0 B`).
pub fn size_delta(before: u64, after: u64) -> String {
    match after.cmp(&before) {
        std::cmp::Ordering::Greater => format!("+{}", format_size(after - before)),
        std::cmp::Ordering::Less => format!("−{}", format_size(before - after)),
        std::cmp::Ordering::Equal => "±0 B".into(),
    }
}

/// Recorte de la imagen nueva en la cortinilla: se ve a la derecha de `percent`.
pub fn curtain_clip(percent: u32) -> String {
    format!("clip-path: inset(0 0 0 {}%)", percent.min(100))
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::BlobKindDto;

    fn blob(size: u64) -> BlobDto {
        BlobDto {
            path: "a.png".into(),
            exists: true,
            size,
            mime: "image/png".into(),
            kind: BlobKindDto::Image,
            format: Some("PNG".into()),
            width: Some(640),
            height: Some(480),
            short_hash: Some("abc1234".into()),
            data: Some("iVBO".into()),
            too_large: false,
            lfs: None,
        }
    }

    #[test]
    fn f_37_detecta_binarios_en_un_patch() {
        let patch = "diff --git a/img/logo.png b/img/logo.png\nindex 1..2 100644\nBinary files a/img/logo.png and b/img/logo.png differ\ndiff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-x\n+y\n";
        assert_eq!(
            preview_files(patch),
            vec![PreviewFile {
                old_path: Some("img/logo.png".into()),
                new_path: Some("img/logo.png".into()),
                binary: true,
                lfs: false,
            }]
        );
    }

    #[test]
    fn f_37_anadidos_borrados_y_renombrados() {
        let added = "diff --git a/n.png b/n.png\nnew file mode 100644\nindex 0000000..1\nBinary files /dev/null and b/n.png differ\n";
        let f = &preview_files(added)[0];
        assert_eq!(
            (f.old_path.as_deref(), f.new_path.as_deref()),
            (None, Some("n.png"))
        );

        let deleted = "diff --git a/d.bin b/d.bin\ndeleted file mode 100644\nindex 1..0000000\nBinary files a/d.bin and /dev/null differ\n";
        let f = &preview_files(deleted)[0];
        assert_eq!(
            (f.old_path.as_deref(), f.new_path.as_deref()),
            (Some("d.bin"), None)
        );
        assert_eq!(f.path(), "d.bin");

        let renamed = "diff --git a/old name.png b/new name.png\nsimilarity index 90%\nrename from old name.png\nrename to new name.png\nBinary files a/old name.png and b/new name.png differ\n";
        let f = &preview_files(renamed)[0];
        assert_eq!(f.old_path.as_deref(), Some("old name.png"));
        assert_eq!(f.new_path.as_deref(), Some("new name.png"));

        // Renombrado al 100 % sin cambios de contenido: solo cabeceras.
        let pure = "diff --git a/a.png b/b.png\nsimilarity index 100%\nrename from a.png\nrename to b.png\n";
        let f = &preview_files(pure)[0];
        assert_eq!(
            (f.old_path.as_deref(), f.new_path.as_deref()),
            (Some("a.png"), Some("b.png"))
        );
    }

    #[test]
    fn f_37_un_svg_en_texto_y_un_puntero_lfs_tambien_se_previsualizan() {
        let svg = "diff --git a/i.svg b/i.svg\n--- a/i.svg\n+++ b/i.svg\n@@ -1 +1 @@\n-<svg/>\n+<svg width=\"2\"/>\n";
        let f = &preview_files(svg)[0];
        assert!(!f.binary && !f.lfs);
        assert_eq!(f.path(), "i.svg");

        let lfs = "diff --git a/big.psd b/big.psd\n--- a/big.psd\n+++ b/big.psd\n@@ -1,3 +1,3 @@\n version https://git-lfs.github.com/spec/v1\n-oid sha256:aa\n+oid sha256:bb\n size 10\n";
        assert!(preview_files(lfs)[0].lfs);

        let text = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-a\n+b\n";
        assert!(preview_files(text).is_empty());
        assert!(preview_files("").is_empty());
    }

    #[test]
    fn f_37_lados_de_cada_pantalla() {
        let rev = |r: &str| BlobSideDto::Rev { rev: r.into() };
        assert_eq!(commit_sides("abc", None), (rev("abc^"), rev("abc")));
        assert_eq!(commit_sides("abc", Some("p2")), (rev("p2"), rev("abc")));
        assert_eq!(working_sides(true), (rev("HEAD"), BlobSideDto::Index));
        assert_eq!(
            working_sides(false),
            (BlobSideDto::Index, BlobSideDto::WorkTree)
        );
        assert_eq!(stash_sides(2), (rev("stash@{2}^1"), rev("stash@{2}")));
        assert_eq!(compare_sides("b", "c", Some("m")), (rev("m"), rev("c")));
        assert_eq!(compare_sides("b", "c", None), (rev("b"), rev("c")));
    }

    #[test]
    fn f_37_metadatos_legibles() {
        let b = blob(2048);
        assert_eq!(data_url(&b).as_deref(), Some("data:image/png;base64,iVBO"));
        assert_eq!(meta_label(&b), "PNG · 640 × 480 · 2 KB");
        let mut bare = blob(10);
        bare.format = None;
        bare.width = None;
        bare.data = None;
        assert_eq!(meta_label(&bare), "10 B");
        assert_eq!(data_url(&bare), None);
        assert_eq!(size_delta(1024, 2560), "+1.5 KB");
        assert_eq!(size_delta(500, 200), "−300 B");
        assert_eq!(size_delta(7, 7), "±0 B");
        assert_eq!(curtain_clip(30), "clip-path: inset(0 0 0 30%)");
        assert_eq!(curtain_clip(300), "clip-path: inset(0 0 0 100%)");
    }

    #[test]
    fn f_37_cambios_previsualiza_binarios_imagenes_y_lfs() {
        use arka_contract::{DiffHunkDto, DiffLineDto, DiffLineKindDto};
        let file = |path: &str, binary: bool, text: &str| FileDiffDto {
            path: path.into(),
            fingerprint: String::new(),
            binary,
            added: 0,
            removed: 0,
            hunks: vec![DiffHunkDto {
                index: 0,
                old_start: 1,
                old_count: 1,
                new_start: 1,
                new_count: 1,
                section: String::new(),
                lines: vec![DiffLineDto {
                    index: 0,
                    kind: DiffLineKindDto::Context,
                    text: text.into(),
                    old_no: Some(1),
                    new_no: Some(1),
                    no_newline: false,
                }],
            }],
        };
        let bin = file_diff_preview(&file("a.bin", true, "")).unwrap();
        assert!(bin.binary);
        assert_eq!(bin.old_path.as_deref(), Some("a.bin"));
        assert!(file_diff_preview(&file("i.svg", false, "<svg/>")).is_some());
        let lfs = file_diff_preview(&file("x.psd", false, LFS_VERSION)).unwrap();
        assert!(lfs.lfs);
        assert!(file_diff_preview(&file("a.rs", false, "fn x() {}")).is_none());
    }

    #[test]
    fn f_37_rutas_de_imagen() {
        assert!(is_image_path("a/b/Logo.PNG"));
        assert!(is_image_path("x.avif"));
        assert!(!is_image_path(".png"));
        assert!(!is_image_path("doc.pdf"));
    }
}
