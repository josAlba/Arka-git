//! F-37: visor de imágenes y binarios en el diff.
//!
//! Lógica pura: detección de formato por cabecera y extensión, dimensiones de imagen leídas de la
//! cabecera (PNG, GIF, JPEG, WebP, AVIF y SVG), punteros de Git LFS, base64 para las URL `data:`
//! y el DTO de cada lado. Nunca se interpreta como texto un binario desconocido.

use arka_contract::{BLOB_PREVIEW_LIMIT, BlobDto, BlobKindDto, LfsPointerDto};

use crate::shared::{AppResult, fail};

/// Bytes que mira git para decidir si un archivo es binario (`buffer_is_binary`).
const BINARY_SNIFF_BYTES: usize = 8000;
/// Bytes del principio de un SVG en los que se busca la etiqueta `<svg`.
const SVG_SNIFF_BYTES: usize = 4096;
/// Un puntero de Git LFS es un texto pequeño (la especificación limita a 1024 bytes).
const LFS_POINTER_MAX: usize = 1024;
const LFS_VERSION_LINE: &str = "version https://git-lfs.github.com/spec/v1";

/// Formatos de imagen que el visor sabe mostrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
    Svg,
    Avif,
}

impl ImageFormat {
    pub fn label(self) -> &'static str {
        match self {
            ImageFormat::Png => "PNG",
            ImageFormat::Jpeg => "JPEG",
            ImageFormat::Gif => "GIF",
            ImageFormat::Webp => "WebP",
            ImageFormat::Svg => "SVG",
            ImageFormat::Avif => "AVIF",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Gif => "image/gif",
            ImageFormat::Webp => "image/webp",
            ImageFormat::Svg => "image/svg+xml",
            ImageFormat::Avif => "image/avif",
        }
    }

    /// Formato que anuncia la extensión de la ruta (sin mirar el contenido).
    pub fn from_extension(path: &str) -> Option<Self> {
        match extension(path)?.as_str() {
            "png" => Some(ImageFormat::Png),
            "jpg" | "jpeg" | "jpe" | "jfif" => Some(ImageFormat::Jpeg),
            "gif" => Some(ImageFormat::Gif),
            "webp" => Some(ImageFormat::Webp),
            "svg" => Some(ImageFormat::Svg),
            "avif" => Some(ImageFormat::Avif),
            _ => None,
        }
    }

    /// Formato reconocido por la firma de la cabecera (los números mágicos). El SVG es texto:
    /// solo se reconoce si contiene la etiqueta `<svg` al principio.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(ImageFormat::Png);
        }
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(ImageFormat::Jpeg);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(ImageFormat::Gif);
        }
        if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(ImageFormat::Webp);
        }
        if is_avif(bytes) {
            return Some(ImageFormat::Avif);
        }
        if looks_like_svg(bytes) {
            return Some(ImageFormat::Svg);
        }
        None
    }
}

/// Extensión en minúsculas del último segmento de la ruta.
fn extension(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// ¿La ruta anuncia una imagen que el visor sabe mostrar?
pub fn is_image_path(path: &str) -> bool {
    ImageFormat::from_extension(path).is_some()
}

/// Heurística de git: hay un byte NUL en los primeros 8000 bytes.
pub fn is_binary_content(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_SNIFF_BYTES)].contains(&0)
}

fn is_avif(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let size = be_u32(bytes, 0).unwrap_or(0) as usize;
    let end = size.clamp(12, bytes.len());
    // Marca principal (8..12) y marcas compatibles (16..fin de la caja).
    let brands = std::iter::once(8).chain((16..end).step_by(4));
    brands
        .filter_map(|i| bytes.get(i..i + 4))
        .any(|b| b == b"avif" || b == b"avis")
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    if is_binary_content(bytes) {
        return false;
    }
    let head = &bytes[..bytes.len().min(SVG_SNIFF_BYTES)];
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    (text.starts_with('<')) && text.contains("<svg")
}

/// Tipo MIME por extensión para los binarios habituales (sin mirar el contenido).
pub fn mime_from_extension(path: &str) -> Option<&'static str> {
    if let Some(format) = ImageFormat::from_extension(path) {
        return Some(format.mime());
    }
    let mime = match extension(path)?.as_str() {
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "tar" => "application/x-tar",
        "7z" => "application/x-7z-compressed",
        "jar" => "application/java-archive",
        "wasm" => "application/wasm",
        "bmp" => "image/bmp",
        "ico" => "image/vnd.microsoft.icon",
        "tif" | "tiff" => "image/tiff",
        "psd" => "image/vnd.adobe.photoshop",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "exe" | "dll" => "application/vnd.microsoft.portable-executable",
        "sqlite" | "db" => "application/vnd.sqlite3",
        "json" => "application/json",
        "txt" | "md" => "text/plain",
        _ => return None,
    };
    Some(mime)
}

/// Tipo MIME por firma para los binarios no imagen más comunes.
fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    let signatures: [(&[u8], &str); 7] = [
        (b"%PDF-", "application/pdf"),
        (b"PK\x03\x04", "application/zip"),
        (b"\x1f\x8b", "application/gzip"),
        (b"\0asm", "application/wasm"),
        (b"\x7fELF", "application/x-elf"),
        (b"SQLite format 3\0", "application/vnd.sqlite3"),
        (b"wOF2", "font/woff2"),
    ];
    signatures
        .iter()
        .find(|(magic, _)| bytes.starts_with(magic))
        .map(|(_, mime)| *mime)
}

fn be_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn be_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn le_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn le_u24(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 3)?;
    Some(u32::from(s[0]) | (u32::from(s[1]) << 8) | (u32::from(s[2]) << 16))
}

fn le_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Dimensiones (ancho, alto) leídas de la cabecera; `None` si está truncada o no se reconoce.
pub fn image_dimensions(format: ImageFormat, bytes: &[u8]) -> Option<(u32, u32)> {
    let dims = match format {
        ImageFormat::Png => png_dimensions(bytes),
        ImageFormat::Gif => Some((u32::from(le_u16(bytes, 6)?), u32::from(le_u16(bytes, 8)?))),
        ImageFormat::Jpeg => jpeg_dimensions(bytes),
        ImageFormat::Webp => webp_dimensions(bytes),
        ImageFormat::Avif => avif_dimensions(bytes),
        ImageFormat::Svg => svg_dimensions(bytes),
    }?;
    (dims.0 > 0 && dims.1 > 0).then_some(dims)
}

fn png_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    // Firma (8) + longitud (4) + «IHDR» (4) + ancho (4) + alto (4).
    (b.get(12..16)? == b"IHDR").then_some(())?;
    Some((be_u32(b, 16)?, be_u32(b, 20)?))
}

fn jpeg_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    loop {
        // Los marcadores empiezan por 0xFF (puede haber bytes de relleno 0xFF).
        if *b.get(i)? != 0xFF {
            return None;
        }
        while *b.get(i)? == 0xFF {
            i += 1;
        }
        let marker = *b.get(i)?;
        i += 1;
        match marker {
            // Marcadores sin longitud: SOI, TEM y RSTn.
            0xD8 | 0x01 | 0xD0..=0xD7 => continue,
            // SOFn (salvo DHT, JPG y DAC): precisión (1), alto (2), ancho (2).
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                return Some((u32::from(be_u16(b, i + 5)?), u32::from(be_u16(b, i + 3)?)));
            }
            // Fin de imagen o inicio de datos sin haber visto un SOF.
            0xD9 | 0xDA => return None,
            _ => {
                let len = usize::from(be_u16(b, i)?);
                if len < 2 {
                    return None;
                }
                i += len;
            }
        }
    }
}

fn webp_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    match b.get(12..16)? {
        // Con pérdida: etiqueta (3) + código de inicio 9D 01 2A (3) + ancho y alto de 14 bits.
        b"VP8 " => {
            (b.get(23..26)? == [0x9D, 0x01, 0x2A]).then_some(())?;
            Some((
                u32::from(le_u16(b, 26)? & 0x3FFF),
                u32::from(le_u16(b, 28)? & 0x3FFF),
            ))
        }
        // Sin pérdida: firma 0x2F + 14 bits de ancho-1 y 14 de alto-1.
        b"VP8L" => {
            (*b.get(20)? == 0x2F).then_some(())?;
            let bits = le_u32(b, 21)?;
            Some((1 + (bits & 0x3FFF), 1 + ((bits >> 14) & 0x3FFF)))
        }
        // Extendido: lienzo de 24 bits (ancho-1, alto-1) tras 4 bytes de indicadores.
        b"VP8X" => Some((1 + le_u24(b, 24)?, 1 + le_u24(b, 27)?)),
        _ => None,
    }
}

fn avif_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    // Caja `ispe` (propiedad de extensión espacial): versión/indicadores (4), ancho, alto.
    let at = b.windows(4).position(|w| w == b"ispe")?;
    Some((be_u32(b, at + 8)?, be_u32(b, at + 12)?))
}

fn svg_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    let text = String::from_utf8_lossy(&b[..b.len().min(SVG_SNIFF_BYTES)]);
    let start = text.find("<svg")?;
    let tag = &text[start..];
    let tag = &tag[..tag.find('>')?];
    let size = |name: &str| attribute(tag, name).and_then(|v| svg_length(&v));
    if let (Some(w), Some(h)) = (size("width"), size("height")) {
        return Some((w, h));
    }
    let view_box = attribute(tag, "viewBox")?;
    let nums: Vec<f64> = view_box
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    match nums.as_slice() {
        [_, _, w, h] if *w > 0.0 && *h > 0.0 => Some((w.round() as u32, h.round() as u32)),
        _ => None,
    }
}

/// Valor de un atributo `name="…"` (o con comillas simples) de una etiqueta.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().last();
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            continue;
        }
        let inner = &value[1..];
        return Some(inner[..inner.find(quote)?].to_string());
    }
    None
}

/// Longitud absoluta de SVG (`120`, `120px`, `12.5`); los porcentajes y unidades relativas no
/// fijan un tamaño en píxeles.
fn svg_length(value: &str) -> Option<u32> {
    let v = value.trim();
    let v = v.strip_suffix("px").unwrap_or(v);
    let n: f64 = v.parse().ok()?;
    (n > 0.0).then(|| n.round() as u32)
}

/// Puntero de Git LFS: `(oid, tamaño)` si el contenido lo es.
pub fn parse_lfs_pointer(bytes: &[u8]) -> Option<(String, u64)> {
    if bytes.len() > LFS_POINTER_MAX {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    if lines.next()?.trim_end() != LFS_VERSION_LINE {
        return None;
    }
    let (mut oid, mut size) = (None, None);
    for line in lines {
        if let Some(v) = line.strip_prefix("oid ") {
            oid = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("size ") {
            size = v.trim().parse().ok();
        }
    }
    Some((oid?, size?))
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 estándar con relleno (RFC 4648), para las URL `data:`.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(BASE64[((n >> shift) & 0x3F) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Hash corto (7 caracteres) de un blob.
pub fn short_hash(oid: &str) -> String {
    oid.trim().chars().take(7).collect()
}

/// Lo que se sabe del contenido de un lado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobAnalysis {
    pub kind: BlobKindDto,
    pub mime: String,
    pub format: Option<ImageFormat>,
    pub dimensions: Option<(u32, u32)>,
    pub lfs: Option<(String, u64)>,
}

/// Clasifica un lado. `content = None` cuando no se leyó (demasiado grande): solo cuenta la
/// extensión. Con contenido manda la cabecera: un `.png` que no empieza por la firma PNG es un
/// binario desconocido y nunca se intenta mostrar.
pub fn analyze_blob(path: &str, content: Option<&[u8]>) -> BlobAnalysis {
    let by_ext = mime_from_extension(path);
    let Some(bytes) = content else {
        let format = ImageFormat::from_extension(path);
        return BlobAnalysis {
            kind: if format.is_some() {
                BlobKindDto::Image
            } else {
                BlobKindDto::Binary
            },
            mime: by_ext.unwrap_or("application/octet-stream").to_string(),
            format,
            dimensions: None,
            lfs: None,
        };
    };
    if let Some(lfs) = parse_lfs_pointer(bytes) {
        return BlobAnalysis {
            kind: BlobKindDto::LfsPointer,
            mime: by_ext.unwrap_or("application/octet-stream").to_string(),
            format: ImageFormat::from_extension(path),
            dimensions: None,
            lfs: Some(lfs),
        };
    }
    if let Some(format) = ImageFormat::sniff(bytes) {
        return BlobAnalysis {
            kind: BlobKindDto::Image,
            mime: format.mime().to_string(),
            format: Some(format),
            dimensions: image_dimensions(format, bytes),
            lfs: None,
        };
    }
    let binary = is_binary_content(bytes);
    let mime = if binary {
        sniff_mime(bytes)
            .or(by_ext.filter(|m| !m.starts_with("text/") && !m.starts_with("image/")))
            .unwrap_or("application/octet-stream")
    } else {
        by_ext
            .filter(|m| !m.starts_with("image/"))
            .unwrap_or("text/plain")
    };
    BlobAnalysis {
        kind: if binary {
            BlobKindDto::Binary
        } else {
            BlobKindDto::Text
        },
        mime: mime.to_string(),
        format: None,
        dimensions: None,
        lfs: None,
    }
}

/// Metadatos de un lado existente antes de leerlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobStat {
    pub size: u64,
    pub oid: String,
}

/// DTO de un lado: `stat = None` ⇒ no existe; `content = None` ⇒ no se leyó (supera el límite).
/// Solo las imágenes llevan el contenido (en base64).
pub fn build_blob(path: &str, stat: Option<&BlobStat>, content: Option<&[u8]>) -> BlobDto {
    let Some(stat) = stat else {
        let analysis = analyze_blob(path, None);
        return BlobDto {
            path: path.to_string(),
            exists: false,
            size: 0,
            mime: analysis.mime,
            kind: analysis.kind,
            format: analysis.format.map(|f| f.label().to_string()),
            width: None,
            height: None,
            short_hash: None,
            data: None,
            too_large: false,
            lfs: None,
        };
    };
    let too_large = stat.size > BLOB_PREVIEW_LIMIT;
    let content = content.filter(|_| !too_large);
    let analysis = analyze_blob(path, content);
    let data = match (analysis.kind, content) {
        (BlobKindDto::Image, Some(bytes)) => Some(base64_encode(bytes)),
        _ => None,
    };
    BlobDto {
        path: path.to_string(),
        exists: true,
        size: stat.size,
        mime: analysis.mime,
        kind: analysis.kind,
        format: analysis.format.map(|f| f.label().to_string()),
        width: analysis.dimensions.map(|d| d.0),
        height: analysis.dimensions.map(|d| d.1),
        short_hash: Some(short_hash(&stat.oid)).filter(|h| !h.is_empty()),
        data,
        too_large,
        lfs: analysis.lfs.map(|(oid, size)| LfsPointerDto { oid, size }),
    }
}

/// Revisión de un lado: un nombre de git sin espacios, sin `:` (separa la ruta), sin rangos ni
/// aspecto de opción. Admite `HEAD^`, `stash@{0}^1` o `abc123~2`.
pub fn validate_blob_rev(raw: &str) -> AppResult<&str> {
    let r = raw.trim();
    if r.is_empty()
        || r.starts_with('-')
        || r.contains("..")
        || r.contains(':')
        || r.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return fail("blob.invalid-rev", format!("Revisión no válida: {raw}"));
    }
    Ok(r)
}

/// Ruta relativa a la raíz del repositorio: no vacía, sin `..`, absoluta ni con aspecto de opción.
pub fn validate_blob_path(raw: &str) -> AppResult<&str> {
    let p = raw.trim();
    if p.is_empty()
        || p.starts_with('-')
        || p.starts_with('/')
        || p.chars().any(char::is_control)
        || p.split(['/', '\\']).any(|seg| seg == "..")
    {
        return fail("blob.invalid-path", format!("Ruta no válida: {raw}"));
    }
    Ok(p)
}

/// Nombre del temporal con el que se abre una revisión en el visor del sistema: hash corto y
/// nombre del archivo (conserva la extensión para que el sistema elija la aplicación).
pub fn blob_temp_name(path: &str, oid: &str) -> String {
    let name: String = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = name.trim_start_matches('.');
    let name = if name.is_empty() { "blob" } else { name };
    format!("{}-{name}", short_hash(oid))
}

/// Extensiones que el sistema ejecuta (o instala) en lugar de mostrarlas al abrirlas.
const PROGRAM_EXTENSIONS: &[&str] = &[
    "exe",
    "bat",
    "cmd",
    "com",
    "msi",
    "msp",
    "scr",
    "pif",
    "cpl",
    "ps1",
    "psm1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "reg",
    "inf",
    "lnk",
    "url",
    "py",
    "pyw",
    "sh",
    "bash",
    "zsh",
    "csh",
    "command",
    "tool",
    "app",
    "workflow",
    "scpt",
    "applescript",
    "desktop",
    "jar",
    "appimage",
    "run",
    "deb",
    "rpm",
    "pkg",
    "mpkg",
    "dmg",
];

/// Auditoría #413: ¿abrir `path` con la aplicación predeterminada lo ejecutaría? En ese caso se
/// muestra en su carpeta en lugar de abrirlo.
pub fn opens_as_program(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && PROGRAM_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0]);
        b
    }

    fn gif(w: u16, h: u16) -> Vec<u8> {
        let mut b = b"GIF89a".to_vec();
        b.extend(w.to_le_bytes());
        b.extend(h.to_le_bytes());
        b.extend([0, 0, 0]);
        b
    }

    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8];
        // APP0 (JFIF) de 16 bytes para que haya que saltar un segmento.
        b.extend([0xFF, 0xE0, 0x00, 0x10]);
        b.extend(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        // Relleno 0xFF antes del marcador y SOF2 (progresivo).
        b.extend([0xFF, 0xFF, 0xC2, 0x00, 0x11, 0x08]);
        b.extend(h.to_be_bytes());
        b.extend(w.to_be_bytes());
        b.extend([3, 1, 0x22, 0]);
        b
    }

    fn riff(chunk: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
        b.extend(chunk);
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    fn avif(w: u32, h: u32) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0x1C];
        b.extend(b"ftypavif\0\0\0\0avifmif1miaf");
        b.extend([0, 0, 0, 0x14]);
        b.extend(b"ispe\0\0\0\0");
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b
    }

    #[test]
    fn f_37_detecta_el_formato_por_la_cabecera() {
        assert_eq!(ImageFormat::sniff(&png(1, 1)), Some(ImageFormat::Png));
        assert_eq!(ImageFormat::sniff(&jpeg(1, 1)), Some(ImageFormat::Jpeg));
        assert_eq!(ImageFormat::sniff(&gif(1, 1)), Some(ImageFormat::Gif));
        assert_eq!(
            ImageFormat::sniff(&riff(b"VP8X", &[0; 10])),
            Some(ImageFormat::Webp)
        );
        assert_eq!(ImageFormat::sniff(&avif(1, 1)), Some(ImageFormat::Avif));
        assert_eq!(
            ImageFormat::sniff(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"x\"/>"),
            Some(ImageFormat::Svg)
        );
        assert_eq!(ImageFormat::sniff(b"hola, <svg> no"), None);
        assert_eq!(ImageFormat::sniff(b"%PDF-1.7"), None);
        assert_eq!(ImageFormat::sniff(b""), None);
    }

    #[test]
    fn f_37_detecta_el_formato_por_la_extension() {
        assert_eq!(
            ImageFormat::from_extension("docs/Logo.PNG"),
            Some(ImageFormat::Png)
        );
        assert_eq!(
            ImageFormat::from_extension("a/b.jpeg"),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            ImageFormat::from_extension("x.avif"),
            Some(ImageFormat::Avif)
        );
        assert_eq!(ImageFormat::from_extension(".png"), None);
        assert_eq!(ImageFormat::from_extension("png"), None);
        assert!(is_image_path("icons/app.svg"));
        assert!(!is_image_path("informe.pdf"));
        assert_eq!(mime_from_extension("informe.PDF"), Some("application/pdf"));
        assert_eq!(mime_from_extension("a.webp"), Some("image/webp"));
        assert_eq!(mime_from_extension("sin-extension"), None);
    }

    #[test]
    fn f_37_lee_las_dimensiones_de_png_gif_y_jpeg() {
        assert_eq!(
            image_dimensions(ImageFormat::Png, &png(640, 480)),
            Some((640, 480))
        );
        assert_eq!(
            image_dimensions(ImageFormat::Gif, &gif(32, 16)),
            Some((32, 16))
        );
        assert_eq!(
            image_dimensions(ImageFormat::Jpeg, &jpeg(1920, 1080)),
            Some((1920, 1080))
        );
    }

    #[test]
    fn f_37_lee_las_dimensiones_de_webp_en_sus_tres_variantes() {
        let mut lossy = vec![0x30, 0x01, 0x00, 0x9D, 0x01, 0x2A];
        lossy.extend(400u16.to_le_bytes());
        lossy.extend(300u16.to_le_bytes());
        assert_eq!(
            image_dimensions(ImageFormat::Webp, &riff(b"VP8 ", &lossy)),
            Some((400, 300))
        );
        // Sin pérdida: 14 bits de ancho-1 (99) y 14 de alto-1 (49).
        let bits: u32 = 99 | (49 << 14);
        let mut lossless = vec![0x2F];
        lossless.extend(bits.to_le_bytes());
        assert_eq!(
            image_dimensions(ImageFormat::Webp, &riff(b"VP8L", &lossless)),
            Some((100, 50))
        );
        // Extendido: lienzo de 24 bits (ancho-1 = 1023, alto-1 = 767).
        let mut extended = vec![0; 4];
        extended.extend(&1023u32.to_le_bytes()[..3]);
        extended.extend(&767u32.to_le_bytes()[..3]);
        assert_eq!(
            image_dimensions(ImageFormat::Webp, &riff(b"VP8X", &extended)),
            Some((1024, 768))
        );
    }

    #[test]
    fn f_37_lee_las_dimensiones_de_avif_y_svg() {
        assert_eq!(
            image_dimensions(ImageFormat::Avif, &avif(800, 600)),
            Some((800, 600))
        );
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24px" height='16'>"#;
        assert_eq!(image_dimensions(ImageFormat::Svg, svg), Some((24, 16)));
        let view_box = br#"<svg stroke-width="2" viewBox="0 0 48 32"><path/></svg>"#;
        assert_eq!(image_dimensions(ImageFormat::Svg, view_box), Some((48, 32)));
        let relative = br#"<svg width="100%" height="100%"></svg>"#;
        assert_eq!(image_dimensions(ImageFormat::Svg, relative), None);
    }

    #[test]
    fn f_37_una_cabecera_truncada_no_tiene_dimensiones() {
        assert_eq!(image_dimensions(ImageFormat::Png, &png(1, 1)[..18]), None);
        assert_eq!(
            image_dimensions(ImageFormat::Jpeg, &[0xFF, 0xD8, 0xFF]),
            None
        );
        assert_eq!(image_dimensions(ImageFormat::Gif, b"GIF89a\x01"), None);
        assert_eq!(
            image_dimensions(ImageFormat::Webp, b"RIFF\0\0\0\0WEBP"),
            None
        );
        assert_eq!(image_dimensions(ImageFormat::Png, &png(0, 10)), None);
    }

    #[test]
    fn f_37_detecta_binarios_por_contenido() {
        assert!(is_binary_content(b"abc\0def"));
        assert!(!is_binary_content("texto con acentos: ñ".as_bytes()));
        assert!(!is_binary_content(b""));
    }

    #[test]
    fn f_37_lee_punteros_de_git_lfs() {
        let pointer =
            b"version https://git-lfs.github.com/spec/v1\noid sha256:4d7a2146\nsize 12345\n";
        assert_eq!(
            parse_lfs_pointer(pointer),
            Some(("sha256:4d7a2146".into(), 12345))
        );
        assert_eq!(parse_lfs_pointer(b"version 1\noid x\nsize 1\n"), None);
        assert_eq!(
            parse_lfs_pointer(b"version https://git-lfs.github.com/spec/v1\nsize 1\n"),
            None
        );
    }

    #[test]
    fn f_37_codifica_en_base64_con_relleno() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(&[0xFF, 0xFE, 0xFD]), "//79");
    }

    #[test]
    fn f_37_analiza_imagenes_binarios_y_texto() {
        let image = analyze_blob("logo.png", Some(&png(10, 20)));
        assert_eq!(image.kind, BlobKindDto::Image);
        assert_eq!(image.mime, "image/png");
        assert_eq!(image.dimensions, Some((10, 20)));

        // La extensión miente: no se muestra como imagen ni como texto.
        let fake = analyze_blob("foto.png", Some(b"\0\x01\x02 basura"));
        assert_eq!(fake.kind, BlobKindDto::Binary);
        assert_eq!(fake.mime, "application/octet-stream");

        let pdf = analyze_blob("doc.bin", Some(b"%PDF-1.4\n\0\0"));
        assert_eq!(pdf.kind, BlobKindDto::Binary);
        assert_eq!(pdf.mime, "application/pdf");

        let font = analyze_blob("a.woff", Some(b"wOFF\0\0\x01"));
        assert_eq!(font.mime, "font/woff");

        let text = analyze_blob("notas.md", Some(b"# hola"));
        assert_eq!(text.kind, BlobKindDto::Text);
        assert_eq!(text.mime, "text/plain");

        let lfs = analyze_blob(
            "big.psd",
            Some(b"version https://git-lfs.github.com/spec/v1\noid sha256:ab\nsize 9\n"),
        );
        assert_eq!(lfs.kind, BlobKindDto::LfsPointer);
        assert_eq!(lfs.lfs, Some(("sha256:ab".into(), 9)));
    }

    #[test]
    fn f_37_sin_contenido_solo_cuenta_la_extension() {
        let big = analyze_blob("video/intro.webp", None);
        assert_eq!(big.kind, BlobKindDto::Image);
        assert_eq!(big.format, Some(ImageFormat::Webp));
        assert_eq!(big.dimensions, None);
        let unknown = analyze_blob("datos.xyz", None);
        assert_eq!(unknown.kind, BlobKindDto::Binary);
        assert_eq!(unknown.mime, "application/octet-stream");
    }

    #[test]
    fn f_37_construye_el_dto_de_cada_lado() {
        let stat = BlobStat {
            size: 33,
            oid: "0123456789abcdef".into(),
        };
        let bytes = png(2, 3);
        let dto = build_blob("img/a.png", Some(&stat), Some(&bytes));
        assert!(dto.exists);
        assert_eq!(dto.format.as_deref(), Some("PNG"));
        assert_eq!((dto.width, dto.height), (Some(2), Some(3)));
        assert_eq!(dto.short_hash.as_deref(), Some("0123456"));
        assert_eq!(dto.data, Some(base64_encode(&bytes)));

        let missing = build_blob("img/a.png", None, None);
        assert!(!missing.exists);
        assert_eq!(missing.kind, BlobKindDto::Image);
        assert_eq!(missing.data, None);

        // Los binarios no imagen nunca llevan contenido.
        let bin = build_blob("a.bin", Some(&stat), Some(b"\0\0\0"));
        assert_eq!(bin.kind, BlobKindDto::Binary);
        assert_eq!(bin.data, None);
    }

    #[test]
    fn f_37_por_encima_del_limite_no_se_lee_el_contenido() {
        let stat = BlobStat {
            size: BLOB_PREVIEW_LIMIT + 1,
            oid: "abcdef0".into(),
        };
        let dto = build_blob("huge.png", Some(&stat), Some(&png(1, 1)));
        assert!(dto.too_large);
        assert_eq!(dto.data, None);
        assert_eq!(dto.kind, BlobKindDto::Image);
        assert_eq!(dto.width, None);
    }

    #[test]
    fn f_37_valida_revisiones_y_rutas() {
        assert!(validate_blob_rev("HEAD^").is_ok());
        assert!(validate_blob_rev("stash@{0}^1").is_ok());
        assert!(validate_blob_rev("abc123~2").is_ok());
        for bad in ["", "-p", "a..b", "HEAD:x", "a b"] {
            assert!(validate_blob_rev(bad).is_err(), "{bad}");
        }
        assert_eq!(validate_blob_path("img/a.png").unwrap(), "img/a.png");
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "a/../../b",
            "--output=x",
            "a\nb.png",
        ] {
            assert!(validate_blob_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn f_37_nombre_del_temporal_para_el_visor_del_sistema() {
        assert_eq!(
            blob_temp_name("assets/Mi logo.png", "abcdef0123"),
            "abcdef0-Mi_logo.png"
        );
        assert_eq!(blob_temp_name("..", "abc"), "abc-blob");
        assert_eq!(blob_temp_name("dir/.env", "1234567"), "1234567-env");
    }

    #[test]
    fn audit_413_los_ejecutables_no_se_abren_con_la_aplicacion_del_sistema() {
        for exe in [
            "setup.exe",
            "dir/run.BAT",
            "x.cmd",
            "x.com",
            "x.msi",
            "x.ps1",
            "x.sh",
            "x.command",
            "Tool.app",
            "x.desktop",
            "x.jar",
            "x.scpt",
            "x.vbs",
            "x.AppImage",
            "x.deb",
            "x.rpm",
            "x.pkg",
            "x.dmg",
            "x.lnk",
            "x.url",
            "x.js",
            "x.hta",
        ] {
            assert!(opens_as_program(exe), "{exe}");
        }
        for doc in [
            "logo.png",
            "a.pdf",
            "notes.txt",
            "Makefile",
            "x.sh.png",
            "dir.exe/a.png",
        ] {
            assert!(!opens_as_program(doc), "{doc}");
        }
    }
}
