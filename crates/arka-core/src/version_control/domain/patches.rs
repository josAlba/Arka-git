//! F-36: exportar e importar parches (`git format-patch`, `git am`, `git apply`).
//!
//! Lógica pura: rangos y nombres validados, lectura de buzones mbox de `format-patch`,
//! recuento de archivos y líneas de cada diff e interpretación de `git apply --check`.

use crate::shared::GitRevision;
use std::path::Path;

use arka_contract::{PatchCommitDto, PatchFileDto, PatchRangeDto};

use crate::shared::{AppResult, fail};

/// Tamaño máximo de un parche que se previsualiza o aplica (20 MiB).
pub const PATCH_MAX_BYTES: usize = 20 * 1024 * 1024;

/// Máximo de commits que se exportan de una vez.
pub const PATCH_EXPORT_LIMIT: usize = 500;

/// Extensiones admitidas al importar.
pub const PATCH_EXTENSIONS: [&str; 4] = ["patch", "mbox", "diff", "eml"];

/// Formato de `git log --numstat` que entiende [`parse_export_log`].
pub const PATCH_LOG_FORMAT: &str = "%x1e%H%x1f%an%x1f%ae%x1f%aI%x1f%s";

/// Argumentos de revisión de `git format-patch`/`git log` para el rango pedido.
pub fn patch_range_args(range: &PatchRangeDto) -> AppResult<Vec<String>> {
    match range {
        PatchRangeDto::Commit { rev } => Ok(vec![
            "-1".into(),
            GitRevision::parse(
                rev,
                "patch.invalid-ref",
                format!("Referencia no válida: {rev}"),
            )?
            .into_inner(),
        ]),
        PatchRangeDto::Range { from, to } => {
            let from = GitRevision::parse(
                from,
                "patch.invalid-ref",
                format!("Referencia no válida: {from}"),
            )?;
            let to = GitRevision::parse(
                to,
                "patch.invalid-ref",
                format!("Referencia no válida: {to}"),
            )?;
            Ok(vec![
                format!("--max-count={PATCH_EXPORT_LIMIT}"),
                format!("{}..{}", from.value(), to.value()),
            ])
        }
    }
}

/// Carpeta de destino: absoluta y sin caracteres de control.
pub fn validate_out_dir(dir: &str) -> AppResult<&str> {
    let d = dir.trim();
    if d.is_empty() || d.chars().any(char::is_control) || !is_absolute(d) {
        return fail(
            "patch.invalid-dir",
            format!("Carpeta de destino no válida: {dir}"),
        );
    }
    Ok(d)
}

/// Archivo de parche que se importa: ruta absoluta con extensión `.patch`, `.mbox`, `.diff` o `.eml`.
pub fn validate_patch_path(path: &str) -> AppResult<&str> {
    let p = path.trim();
    let ext_ok = Path::new(p)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PATCH_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    if p.is_empty() || p.chars().any(char::is_control) || !is_absolute(p) || !ext_ok {
        return fail(
            "patch.invalid-file",
            format!("Solo se importan archivos .patch, .mbox, .diff o .eml: {path}"),
        );
    }
    Ok(p)
}

/// Ruta absoluta en Unix (`/…`) o Windows (`C:\…`, `\\servidor\…`).
fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/')
        || p.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'))
}

/// Trozo de nombre de archivo a partir de un asunto, como hace `format-patch` (máx. 52 caracteres).
pub fn subject_slug(subject: &str) -> String {
    let mut out = String::new();
    for c in subject.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut slug: String = out.chars().take(52).collect();
    while slug.ends_with(['-', '.']) {
        slug.pop();
    }
    while slug.starts_with('.') {
        slug.remove(0);
    }
    if slug.is_empty() {
        "parche".into()
    } else {
        slug
    }
}

/// Nombre del `.patch` único: el pedido (saneado) o uno deducido del primer commit.
pub fn patch_file_name(requested: Option<&str>, first_subject: &str) -> AppResult<String> {
    let raw = requested.map(str::trim).unwrap_or_default();
    if raw.is_empty() {
        return Ok(format!("{}.patch", subject_slug(first_subject)));
    }
    if raw.contains(['/', '\\'])
        || raw.contains("..")
        || raw.starts_with(['.', '-'])
        || raw.chars().any(char::is_control)
    {
        return fail(
            "patch.invalid-name",
            format!("Nombre de archivo no válido: {raw}"),
        );
    }
    let has_ext = Path::new(raw)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PATCH_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    Ok(if has_ext {
        raw.to_string()
    } else {
        format!("{raw}.patch")
    })
}

/// Interpreta `git log --numstat --format=PATCH_LOG_FORMAT`.
pub fn parse_export_log(stdout: &str) -> Vec<PatchCommitDto> {
    let mut commits = Vec::new();
    for record in stdout.split('\x1e').filter(|r| !r.trim().is_empty()) {
        let mut lines = record.lines();
        let Some(header) = lines.next() else {
            continue;
        };
        let fields: Vec<&str> = header.split('\x1f').collect();
        if fields.len() < 5 {
            continue;
        }
        let files = lines
            .filter_map(|l| {
                let mut parts = l.splitn(3, '\t');
                let (a, d, path) = (parts.next()?, parts.next()?, parts.next()?);
                let binary = a == "-" && d == "-";
                Some(PatchFileDto {
                    path: path.to_string(),
                    additions: a.parse().unwrap_or(0),
                    deletions: d.parse().unwrap_or(0),
                    binary,
                })
            })
            .collect();
        commits.push(PatchCommitDto {
            hash: Some(fields[0].to_string()),
            author_name: fields[1].to_string(),
            author_email: fields[2].to_string(),
            date: fields[3].to_string(),
            subject: fields[4..].join("\x1f"),
            files,
        });
    }
    commits
}

/// Parche leído: commits con cabeceras de correo y archivos agregados.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedPatch {
    pub commits: Vec<PatchCommitDto>,
    pub files: Vec<PatchFileDto>,
    pub is_mailbox: bool,
}

/// Comprueba tamaño y contenido de un parche y lo interpreta.
pub fn read_patch(text: &str) -> AppResult<ParsedPatch> {
    if text.len() > PATCH_MAX_BYTES {
        return fail(
            "patch.too-large",
            "El parche supera los 20 MiB; aplícalo desde la terminal.",
        );
    }
    let parsed = parse_patch(text);
    if parsed.files.is_empty() {
        return fail(
            "patch.not-a-patch",
            "El texto no contiene ningún diff que aplicar.",
        );
    }
    Ok(parsed)
}

/// Separador de mensajes de un mbox: `From <sha> …` (format-patch) o `From usuario@host …`.
fn is_mbox_separator(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("From ") else {
        return false;
    };
    let token = rest.split_whitespace().next().unwrap_or_default();
    (token.len() == 40 && token.chars().all(|c| c.is_ascii_hexdigit()))
        || token.contains('@')
        || token == "MAILER-DAEMON"
}

/// Interpreta un buzón de `format-patch` o un diff sin cabeceras.
pub fn parse_patch(text: &str) -> ParsedPatch {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.lines().collect();
    let mut messages: Vec<&[&str]> = Vec::new();
    let mut start = 0usize;
    for (i, line) in lines.iter().enumerate() {
        if is_mbox_separator(line) {
            if i > start {
                messages.push(&lines[start..i]);
            }
            start = i + 1;
        }
    }
    if start < lines.len() {
        messages.push(&lines[start..]);
    }
    let mut parsed = ParsedPatch::default();
    for msg in messages {
        match parse_message(msg) {
            Some(commit) => {
                parsed.is_mailbox = true;
                merge_files(&mut parsed.files, &commit.files);
                parsed.commits.push(commit);
            }
            None => {
                let files = parse_diff_files(msg);
                merge_files(&mut parsed.files, &files);
            }
        }
    }
    parsed
}

fn merge_files(into: &mut Vec<PatchFileDto>, files: &[PatchFileDto]) {
    for f in files {
        match into.iter_mut().find(|x| x.path == f.path) {
            Some(x) => {
                x.additions += f.additions;
                x.deletions += f.deletions;
                x.binary |= f.binary;
            }
            None => into.push(f.clone()),
        }
    }
}

/// Un mensaje con cabeceras `From:` y `Subject:`; `None` si no las tiene.
fn parse_message(lines: &[&str]) -> Option<PatchCommitDto> {
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut body_start = lines.len();
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            body_start = i + 1;
            break;
        }
        if line.starts_with([' ', '\t']) {
            let (_, value) = headers.last_mut()?;
            value.push(' ');
            value.push_str(line.trim());
            continue;
        }
        let (name, value) = line.split_once(':')?;
        if name.is_empty() || name.contains(' ') {
            return None;
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    let header = |n: &str| {
        headers
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| decode_header(v))
    };
    let from = header("from")?;
    let subject = header("subject")?;
    let (author_name, author_email) = split_address(&from);
    Some(PatchCommitDto {
        hash: None,
        subject: strip_patch_prefix(&subject),
        author_name,
        author_email,
        date: header("date").unwrap_or_default(),
        files: parse_diff_files(&lines[body_start.min(lines.len())..]),
    })
}

/// `Ana López <ana@x.com>` → (`Ana López`, `ana@x.com`).
fn split_address(from: &str) -> (String, String) {
    match (from.rfind('<'), from.rfind('>')) {
        (Some(a), Some(b)) if a < b => {
            let name = from[..a].trim().trim_matches('"').trim().to_string();
            (name, from[a + 1..b].trim().to_string())
        }
        _ => (String::new(), from.trim().to_string()),
    }
}

/// Quita `[PATCH]`, `[PATCH 2/3]`, `[PATCH v2 1/2]`… del asunto.
fn strip_patch_prefix(subject: &str) -> String {
    let mut s = subject.trim();
    while s.starts_with('[') {
        match s.find(']') {
            Some(end) => s = s[end + 1..].trim_start(),
            None => break,
        }
    }
    s.to_string()
}

/// Decodifica palabras RFC 2047 en codificación Q (`=?UTF-8?q?Jos=C3=A9?=`), la que usa git.
pub fn decode_header(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    let mut last_was_word = false;
    while let Some(start) = rest.find("=?") {
        let before = &rest[..start];
        let after = &rest[start + 2..];
        let decoded = after.split_once('?').and_then(|(charset, tail)| {
            let (enc, tail) = tail.split_once('?')?;
            let (text, tail) = tail.split_once("?=")?;
            let ok =
                enc.eq_ignore_ascii_case("q") && charset.to_ascii_lowercase().contains("utf-8");
            ok.then(|| (decode_q(text), tail))
        });
        match decoded {
            Some((word, tail)) => {
                // Entre dos palabras codificadas el espacio no cuenta.
                if !(last_was_word && before.trim().is_empty()) {
                    out.push_str(before);
                }
                out.push_str(&word);
                rest = tail;
                last_was_word = true;
            }
            None => {
                out.push_str(&rest[..start + 2]);
                rest = after;
                last_was_word = false;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_q(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'_' => out.push(b' '),
            b'=' if i + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(b) => {
                        out.push(b);
                        i += 2;
                    }
                    None => out.push(b'='),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ruta de una cabecera `--- a/x` / `+++ b/x` (sin prefijo ni marca de tiempo).
fn header_path(raw: &str) -> Option<String> {
    let p = raw.split('\t').next().unwrap_or_default().trim();
    if p == "/dev/null" || p.is_empty() {
        return None;
    }
    let p = p
        .strip_prefix("a/")
        .or_else(|| p.strip_prefix("b/"))
        .unwrap_or(p);
    Some(p.to_string())
}

fn hunk_len(spec: &str) -> u32 {
    spec.split_once(',')
        .map_or(Some(1), |(_, n)| n.parse().ok())
        .unwrap_or(0)
}

/// Archivos de un diff unificado con sus líneas añadidas y quitadas.
pub fn parse_diff_files(lines: &[&str]) -> Vec<PatchFileDto> {
    let mut files: Vec<PatchFileDto> = Vec::new();
    let mut current: Option<PatchFileDto> = None;
    let mut minus_path: Option<String> = None;
    let (mut old_left, mut new_left) = (0u32, 0u32);
    let flush = |files: &mut Vec<PatchFileDto>, f: Option<PatchFileDto>| {
        if let Some(f) = f
            && !f.path.is_empty()
        {
            merge_files(files, &[f]);
        }
    };
    for line in lines {
        if old_left > 0 || new_left > 0 {
            let f = current.get_or_insert_with(|| PatchFileDto {
                path: String::new(),
                additions: 0,
                deletions: 0,
                binary: false,
            });
            match line.as_bytes().first() {
                Some(b'+') => {
                    f.additions += 1;
                    new_left = new_left.saturating_sub(1);
                }
                Some(b'-') => {
                    f.deletions += 1;
                    old_left = old_left.saturating_sub(1);
                }
                Some(b'\\') => {}
                _ => {
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("diff --git ") {
            flush(&mut files, current.take());
            minus_path = None;
            let path = rest
                .rfind(" b/")
                .map_or(rest, |i| &rest[i + 3..])
                .trim()
                .to_string();
            current = Some(PatchFileDto {
                path,
                additions: 0,
                deletions: 0,
                binary: false,
            });
        } else if let Some(rest) = line.strip_prefix("rename to ") {
            if let Some(f) = current.as_mut() {
                f.path = rest.trim().to_string();
            }
        } else if let Some(rest) = line.strip_prefix("--- ") {
            minus_path = header_path(rest);
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            let path = header_path(rest).or_else(|| minus_path.clone());
            match current.as_mut() {
                Some(f) => {
                    if let Some(p) = path {
                        f.path = p;
                    }
                }
                None => {
                    current = Some(PatchFileDto {
                        path: path.unwrap_or_default(),
                        additions: 0,
                        deletions: 0,
                        binary: false,
                    });
                }
            }
        } else if let Some(rest) = line.strip_prefix("@@ -") {
            let mut parts = rest.split_whitespace();
            old_left = parts.next().map_or(0, hunk_len);
            new_left = parts
                .next()
                .and_then(|s| s.strip_prefix('+'))
                .map_or(0, hunk_len);
        } else if (line.starts_with("GIT binary patch")
            || (line.starts_with("Binary files ") && line.ends_with(" differ")))
            && let Some(f) = current.as_mut()
        {
            f.binary = true;
        }
    }
    flush(&mut files, current);
    files
}

/// Archivos que señala `git apply --check` (stderr), sin repetir y en orden.
pub fn parse_apply_check(stderr: &str) -> Vec<String> {
    const PROBLEMS: [&str; 5] = [
        "patch does not apply",
        "already exists in working directory",
        "already exists in index",
        "does not exist in index",
        "No such file or directory",
    ];
    let mut files: Vec<String> = Vec::new();
    for line in stderr.lines() {
        let Some(rest) = line.trim().strip_prefix("error: ") else {
            continue;
        };
        let path = if let Some(p) = rest.strip_prefix("patch failed: ") {
            p.rsplit_once(':').map_or(p, |(path, _)| path)
        } else {
            match rest.rsplit_once(": ") {
                Some((path, problem)) if PROBLEMS.contains(&problem.trim()) => path,
                _ => continue,
            }
        };
        let path = path.trim();
        if !path.is_empty() && !files.iter().any(|f| f == path) {
            files.push(path.to_string());
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    const MBOX: &str = "From 1111111111111111111111111111111111111111 Mon Sep 17 00:00:00 2001
From: =?UTF-8?q?Jos=C3=A9=20L=C3=B3pez?= <jose@x.com>
Date: Tue, 1 Dec 2026 10:00:00 +0100
Subject: [PATCH 1/2] feat: saludo con un asunto
 muy largo

Cuerpo del commit.
---
 a.txt | 2 +-
 1 file changed, 1 insertion(+), 1 deletion(-)

diff --git a/a.txt b/a.txt
index 1111111..2222222 100644
--- a/a.txt
+++ b/a.txt
@@ -1,2 +1,2 @@
-hola
+adiós
 mundo
--
2.43.0

From 2222222222222222222222222222222222222222 Mon Sep 17 00:00:00 2001
From: Ana <ana@x.com>
Date: Tue, 1 Dec 2026 11:00:00 +0100
Subject: [PATCH 2/2] fix: nuevo y borrado

---
diff --git a/nuevo.txt b/nuevo.txt
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/nuevo.txt
@@ -0,0 +1,3 @@
+uno
+dos
+tres
diff --git a/viejo.txt b/viejo.txt
deleted file mode 100644
--- a/viejo.txt
+++ /dev/null
@@ -1 +0,0 @@
-adiós
diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1,2 @@
 adiós
+más
diff --git a/img.png b/img.png
new file mode 100644
index 0000000..4444444
Binary files /dev/null and b/img.png differ
--
2.43.0
";

    #[test]
    fn f_36_un_commit_exporta_solo_ese_y_un_rango_es_from_to() {
        assert_eq!(
            patch_range_args(&PatchRangeDto::Commit {
                rev: "abc1234".into()
            })
            .unwrap(),
            vec!["-1", "abc1234"]
        );
        assert_eq!(
            patch_range_args(&PatchRangeDto::Range {
                from: "main".into(),
                to: "feature/x".into()
            })
            .unwrap(),
            vec![
                format!("--max-count={PATCH_EXPORT_LIMIT}"),
                "main..feature/x".into()
            ]
        );
    }

    #[test]
    fn f_36_rechaza_refs_con_aspecto_de_opcion_o_rango() {
        for bad in ["", "-o", "--output=/tmp/x", "a b", "a..b"] {
            let err = patch_range_args(&PatchRangeDto::Commit { rev: bad.into() }).unwrap_err();
            assert_eq!(err.code, "patch.invalid-ref", "{bad:?}");
        }
        let err = patch_range_args(&PatchRangeDto::Range {
            from: "main".into(),
            to: "-x".into(),
        })
        .unwrap_err();
        assert_eq!(err.code, "patch.invalid-ref");
    }

    #[test]
    fn f_36_la_carpeta_y_los_archivos_deben_ser_rutas_absolutas() {
        assert_eq!(validate_out_dir("/home/ana/p").unwrap(), "/home/ana/p");
        assert!(validate_out_dir("C:\\Users\\ana").is_ok());
        for bad in ["", "relativa", "/a\nb"] {
            assert_eq!(validate_out_dir(bad).unwrap_err().code, "patch.invalid-dir");
        }
        assert!(validate_patch_path("/p/0001-x.patch").is_ok());
        assert!(validate_patch_path("/p/serie.MBOX").is_ok());
        assert!(validate_patch_path("/p/x.diff").is_ok());
        for bad in ["x.patch", "/etc/passwd", "/p/x.sh", ""] {
            assert_eq!(
                validate_patch_path(bad).unwrap_err().code,
                "patch.invalid-file",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn f_36_el_nombre_del_parche_unico_se_sanea_o_se_deduce() {
        assert_eq!(
            patch_file_name(None, "feat(ui): Añadir botón «Exportar»").unwrap(),
            "feat-ui-a-adir-bot-n-exportar.patch"
        );
        assert_eq!(patch_file_name(Some("  "), "").unwrap(), "parche.patch");
        assert_eq!(
            patch_file_name(Some("mi-cambio"), "x").unwrap(),
            "mi-cambio.patch"
        );
        assert_eq!(
            patch_file_name(Some("serie.mbox"), "x").unwrap(),
            "serie.mbox"
        );
        for bad in ["../x", "a/b", "a\\b", ".oculto", "-x"] {
            assert_eq!(
                patch_file_name(Some(bad), "x").unwrap_err().code,
                "patch.invalid-name",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn f_36_el_slug_tiene_como_mucho_52_caracteres() {
        let slug = subject_slug(&"palabra ".repeat(20));
        assert!(slug.len() <= 52, "{slug}");
        assert!(!slug.ends_with('-'));
    }

    #[test]
    fn f_36_lee_el_log_de_exportacion_con_numstat() {
        let out = "\x1eaaaa\x1fAna\x1fana@x\x1f2026-12-01T10:00:00+01:00\x1ffeat: x\n\n2\t1\tsrc/a.rs\n-\t-\timg.png\n\x1ebbbb\x1fLuis\x1fluis@x\x1f2026-12-02T10:00:00+01:00\x1fvacío\n";
        let commits = parse_export_log(out);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].hash.as_deref(), Some("aaaa"));
        assert_eq!(commits[0].author_name, "Ana");
        assert_eq!(commits[0].files.len(), 2);
        assert_eq!(commits[0].files[0].additions, 2);
        assert!(commits[0].files[1].binary);
        assert!(commits[1].files.is_empty());
    }

    #[test]
    fn f_36_lee_commits_autor_asunto_y_archivos_de_un_mbox() {
        let p = parse_patch(MBOX);
        assert!(p.is_mailbox);
        assert_eq!(p.commits.len(), 2);
        let first = &p.commits[0];
        assert_eq!(first.author_name, "José López");
        assert_eq!(first.author_email, "jose@x.com");
        assert_eq!(first.subject, "feat: saludo con un asunto muy largo");
        assert_eq!(first.date, "Tue, 1 Dec 2026 10:00:00 +0100");
        // La firma «-- » de format-patch no cuenta como línea borrada.
        assert_eq!(
            first.files,
            vec![PatchFileDto {
                path: "a.txt".into(),
                additions: 1,
                deletions: 1,
                binary: false
            }]
        );
        let second = &p.commits[1];
        assert_eq!(second.subject, "fix: nuevo y borrado");
        let paths: Vec<&str> = second.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["nuevo.txt", "viejo.txt", "a.txt", "img.png"]);
        assert_eq!(second.files[0].additions, 3);
        assert_eq!(second.files[1].deletions, 1);
        assert!(second.files[3].binary);
        // Agregado: a.txt suma los dos commits.
        let a = p.files.iter().find(|f| f.path == "a.txt").unwrap();
        assert_eq!((a.additions, a.deletions), (2, 1));
        assert_eq!(p.files.len(), 4);
    }

    #[test]
    fn f_36_un_diff_sin_cabeceras_no_es_un_buzon() {
        let diff = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n-a\n+b\n";
        let p = parse_patch(diff);
        assert!(!p.is_mailbox);
        assert!(p.commits.is_empty());
        assert_eq!(p.files[0].path, "x.rs");
        let plain =
            "--- viejo/x.rs\t2026-01-01\n+++ nuevo/x.rs\t2026-01-01\n@@ -1,2 +1 @@\n a\n-b\n";
        let p = parse_patch(plain);
        assert_eq!(p.files[0].path, "nuevo/x.rs");
        assert_eq!(p.files[0].deletions, 1);
    }

    #[test]
    fn f_36_un_correo_sin_separador_mbox_tambien_es_un_buzon() {
        let mail = "From: Ana <ana@x>\nSubject: [PATCH v2] arreglo\n\n---\ndiff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n";
        let p = parse_patch(mail);
        assert!(p.is_mailbox);
        assert_eq!(p.commits[0].subject, "arreglo");
        assert_eq!(p.commits[0].date, "");
    }

    #[test]
    fn f_36_rechaza_textos_sin_diff_o_demasiado_grandes() {
        assert_eq!(read_patch("hola").unwrap_err().code, "patch.not-a-patch");
        assert_eq!(read_patch("").unwrap_err().code, "patch.not-a-patch");
        let big = "a".repeat(PATCH_MAX_BYTES + 1);
        assert_eq!(read_patch(&big).unwrap_err().code, "patch.too-large");
        assert!(read_patch(MBOX).is_ok());
    }

    #[test]
    fn f_36_decodifica_cabeceras_q_de_git() {
        assert_eq!(
            decode_header("=?UTF-8?q?Mar=C3=ADa_P=C3=A9rez?="),
            "María Pérez"
        );
        assert_eq!(
            decode_header("=?UTF-8?q?a=C3=B1o?= =?UTF-8?q?_nuevo?= fin"),
            "año nuevo fin"
        );
        assert_eq!(decode_header("Sin codificar"), "Sin codificar");
        assert_eq!(decode_header("=?raro"), "=?raro");
    }

    #[test]
    fn f_36_interpreta_los_conflictos_de_git_apply_check() {
        let stderr = "error: patch failed: a.txt:1\nerror: a.txt: patch does not apply\nerror: nuevo.txt: already exists in working directory\nerror: viejo.txt: No such file or directory\nerror: algo raro\nChecking patch a.txt...\n";
        assert_eq!(
            parse_apply_check(stderr),
            vec!["a.txt", "nuevo.txt", "viejo.txt"]
        );
        assert!(parse_apply_check("").is_empty());
    }
}
