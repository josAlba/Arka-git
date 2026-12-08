//! F-27: reglas de `.gitignore` / `.git/info/exclude` generadas desde Cambios (puro, sin E/S).
//!
//! Las rutas llegan como las da `git status` (relativas a la raíz, con `/`, y una carpeta sin
//! seguimiento termina en `/`). Las reglas de archivo y carpeta se anclan a la raíz con `/` para
//! no ignorar por accidente otro archivo con el mismo nombre en otra carpeta.

use crate::shared::{AppResult, fail};

/// Qué ignorar a partir de una ruta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreKind {
    /// Solo ese archivo (`/ruta/al/archivo`).
    File,
    /// Todos los archivos con esa extensión en cualquier carpeta (`*.ext`).
    Extension,
    /// La carpeta que lo contiene, o la propia carpeta si la ruta lo es (`/carpeta/`).
    Folder,
}

/// Escapa un trozo de ruta para que gitignore lo lea literal.
///
/// Los comodines (`*`, `?`, `[`), la barra invertida, un `#` o `!` inicial y los espacios
/// finales tienen significado especial; se anteponen con `\`.
pub fn escape_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (i, c) in raw.chars().enumerate() {
        match c {
            '*' | '?' | '[' | ']' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '#' | '!' if i == 0 => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    // Los espacios finales se recortan salvo que vayan escapados.
    let trailing = out.len() - out.trim_end_matches(' ').len();
    if trailing > 0 {
        out.truncate(out.len() - trailing);
        for _ in 0..trailing {
            out.push_str("\\ ");
        }
    }
    out
}

/// Ruta relativa segura para generar reglas: sin `..`, no absoluta y no vacía.
pub fn validate_relative(path: &str) -> AppResult<&str> {
    let p = path.trim_start_matches("./");
    if p.is_empty()
        || p == "/"
        || p.starts_with('/')
        || p.starts_with('-')
        || p.split('/').any(|seg| seg == "..")
        || p.contains('\n')
        || p.contains('\0')
    {
        return fail("ignore.invalid-path", "Ruta no válida para ignorar");
    }
    Ok(p)
}

fn escape_path(path: &str) -> String {
    path.split('/')
        .map(escape_segment)
        .collect::<Vec<_>>()
        .join("/")
}

/// Genera la regla para `path` según `kind`.
pub fn ignore_pattern(path: &str, kind: IgnoreKind) -> AppResult<String> {
    let path = validate_relative(path)?;
    let is_dir = path.ends_with('/');
    let clean = path.trim_end_matches('/');
    match kind {
        IgnoreKind::File if is_dir => Ok(format!("/{}/", escape_path(clean))),
        IgnoreKind::File => Ok(format!("/{}", escape_path(clean))),
        IgnoreKind::Folder => {
            let folder = if is_dir {
                clean
            } else {
                match clean.rsplit_once('/') {
                    Some((dir, _)) => dir,
                    None => {
                        return fail(
                            "ignore.no-folder",
                            "El archivo está en la raíz: no hay carpeta que ignorar",
                        );
                    }
                }
            };
            Ok(format!("/{}/", escape_path(folder)))
        }
        IgnoreKind::Extension => match extension_of(path) {
            Some(ext) => Ok(format!("*.{}", escape_segment(ext))),
            None => fail("ignore.no-extension", "El archivo no tiene extensión"),
        },
    }
}

/// Extensión del nombre de archivo (sin el punto); `None` en carpetas, sin punto o
/// archivos ocultos sin extensión (`.env`).
pub fn extension_of(path: &str) -> Option<&str> {
    if path.ends_with('/') {
        return None;
    }
    let name = path.rsplit('/').next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext)
}

/// ¿El archivo de reglas ya contiene exactamente esta regla?
pub fn has_rule(content: &str, pattern: &str) -> bool {
    content
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .map(trim_unescaped_end)
        .any(|l| l == pattern)
}

/// Recorta los espacios finales no escapados de una línea, como hace git.
fn trim_unescaped_end(line: &str) -> &str {
    let mut end = line.len();
    while end > 0 && line.as_bytes()[end - 1] == b' ' {
        if end >= 2 && line.as_bytes()[end - 2] == b'\\' {
            break;
        }
        end -= 1;
    }
    &line[..end]
}

/// Contenido nuevo con la regla añadida al final, o `None` si ya estaba.
pub fn append_rule(content: &str, pattern: &str) -> Option<String> {
    if has_rule(content, pattern) {
        return None;
    }
    let mut out = content.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(pattern);
    out.push('\n');
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_27_archivo_se_ancla_a_la_raiz() {
        assert_eq!(
            ignore_pattern("logs/app.log", IgnoreKind::File).unwrap(),
            "/logs/app.log"
        );
        assert_eq!(ignore_pattern("dist/", IgnoreKind::File).unwrap(), "/dist/");
    }

    #[test]
    fn f_27_extension_vale_para_cualquier_carpeta() {
        assert_eq!(
            ignore_pattern("logs/app.log", IgnoreKind::Extension).unwrap(),
            "*.log"
        );
        assert_eq!(
            ignore_pattern("a/b.tar.gz", IgnoreKind::Extension).unwrap(),
            "*.gz"
        );
        let e = ignore_pattern(".env", IgnoreKind::Extension).unwrap_err();
        assert_eq!(e.code, "ignore.no-extension");
        assert!(ignore_pattern("Makefile", IgnoreKind::Extension).is_err());
        assert!(ignore_pattern("build/", IgnoreKind::Extension).is_err());
    }

    #[test]
    fn f_27_carpeta_del_archivo_o_la_propia_carpeta() {
        assert_eq!(
            ignore_pattern("target/debug/x.o", IgnoreKind::Folder).unwrap(),
            "/target/debug/"
        );
        assert_eq!(ignore_pattern("tmp/", IgnoreKind::Folder).unwrap(), "/tmp/");
        let e = ignore_pattern("notas.txt", IgnoreKind::Folder).unwrap_err();
        assert_eq!(e.code, "ignore.no-folder");
    }

    #[test]
    fn f_27_escapa_comodines_y_caracteres_especiales() {
        assert_eq!(escape_segment("a*b?[c].txt"), r"a\*b\?\[c\].txt");
        assert_eq!(escape_segment("#notas"), r"\#notas");
        assert_eq!(escape_segment("!importante"), r"\!importante");
        assert_eq!(escape_segment("x#y!"), "x#y!");
        assert_eq!(escape_segment(r"a\b"), r"a\\b");
        assert_eq!(escape_segment("fin  "), r"fin\ \ ");
        assert_eq!(
            ignore_pattern("docs/#borrador [v2].md", IgnoreKind::File).unwrap(),
            r"/docs/\#borrador \[v2\].md"
        );
        assert_eq!(
            ignore_pattern("raw/data.c*", IgnoreKind::Extension).unwrap(),
            r"*.c\*"
        );
    }

    #[test]
    fn f_27_rechaza_rutas_peligrosas() {
        for bad in ["", "/etc/passwd", "../fuera", "a/../../b", "-rf", "a\nb"] {
            let e = ignore_pattern(bad, IgnoreKind::File).unwrap_err();
            assert_eq!(e.code, "ignore.invalid-path", "{bad:?}");
        }
        assert_eq!(
            ignore_pattern("./src/x.rs", IgnoreKind::File).unwrap(),
            "/src/x.rs"
        );
    }

    #[test]
    fn f_27_no_duplica_reglas_existentes() {
        let content = "# build\n/target/\n*.log  \r\n";
        assert!(has_rule(content, "/target/"));
        assert!(has_rule(content, "*.log"));
        assert!(!has_rule(content, "target/"));
        assert_eq!(append_rule(content, "*.log"), None);
    }

    #[test]
    fn f_27_anade_al_final_con_salto_de_linea() {
        assert_eq!(append_rule("", "/a").unwrap(), "/a\n");
        assert_eq!(append_rule("x", "/a").unwrap(), "x\n/a\n");
        assert_eq!(append_rule("x\n", "/a").unwrap(), "x\n/a\n");
        // Un espacio final escapado forma parte de la regla.
        assert!(has_rule("fin\\ \n", "fin\\ "));
    }
}
