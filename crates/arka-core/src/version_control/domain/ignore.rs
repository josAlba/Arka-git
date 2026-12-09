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

// ─────────── F-27.2–F-27.5: carpeta, «ya ignorado», editor de reglas y seguimiento (#202) ───────────

/// Máximo de patrones que se previsualizan en el editor (uno lanza un proceso git).
pub const RULES_PREVIEW_MAX_PATTERNS: usize = 200;
/// Máximo de archivos que se listan por patrón en la vista previa.
pub const RULES_PREVIEW_MAX_MATCHES: usize = 20;
/// Máximo de archivos con seguimiento e ignorados que se listan.
pub const TRACKED_IGNORED_MAX: usize = 500;

/// Carpeta de una ruta relativa (`""` en la raíz).
fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

/// Archivo `.gitignore` de una carpeta (`.gitignore` en la raíz).
fn gitignore_in(dir: &str) -> String {
    if dir.is_empty() {
        ".gitignore".into()
    } else {
        format!("{dir}/.gitignore")
    }
}

/// F-27.2: regla para el `.gitignore` de la carpeta y ese archivo.
///
/// La carpeta es la que contiene lo que se ignora (el archivo, o la carpeta en `Folder`), y la
/// regla se escribe relativa a ella (`/nombre`, `/carpeta/` o `*.ext`).
pub fn folder_rule(path: &str, kind: IgnoreKind) -> AppResult<(String, String)> {
    let path = validate_relative(path)?;
    let is_dir = path.ends_with('/');
    let clean = path.trim_end_matches('/');
    let affected = match kind {
        IgnoreKind::Folder if !is_dir => match clean.rsplit_once('/') {
            Some((dir, _)) => dir,
            None => {
                return fail(
                    "ignore.no-folder",
                    "El archivo está en la raíz: no hay carpeta que ignorar",
                );
            }
        },
        _ => clean,
    };
    let dir = parent_dir(affected);
    let relative = if dir.is_empty() {
        path
    } else {
        &path[dir.len() + 1..]
    };
    Ok((gitignore_in(dir), ignore_pattern(relative, kind)?))
}

/// Tipo de archivo de reglas que se edita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesFileKind {
    Gitignore,
    Gitattributes,
}

/// F-27.3: valida la ruta del archivo de reglas (relativa y llamada `.gitignore` o `.gitattributes`).
pub fn validate_rules_file(file: &str) -> AppResult<(String, RulesFileKind)> {
    let invalid = || {
        fail(
            "ignore.invalid-rules-file",
            "Solo se editan .gitignore y .gitattributes",
        )
    };
    let Ok(path) = validate_relative(file) else {
        return invalid();
    };
    if path.ends_with('/') || path.split('/').any(|seg| seg == ".git" || seg.is_empty()) {
        return invalid();
    }
    let kind = match path.rsplit('/').next() {
        Some(".gitignore") => RulesFileKind::Gitignore,
        Some(".gitattributes") => RulesFileKind::Gitattributes,
        _ => return invalid(),
    };
    Ok((path.to_string(), kind))
}

/// Carpeta del archivo de reglas (`""` en la raíz).
pub fn rules_dir(file: &str) -> &str {
    parent_dir(file)
}

/// Un patrón del archivo de reglas, con su número de línea (desde 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulePattern {
    pub line: u32,
    pub pattern: String,
    /// `!patrón`: vuelve a incluir lo que otra regla ignoraba.
    pub negated: bool,
}

/// F-27.3: patrones de un archivo de reglas (sin comentarios ni líneas en blanco).
///
/// En `.gitattributes` el patrón es la primera palabra; se saltan las macros `[attr]`.
pub fn rule_patterns(content: &str, kind: RulesFileKind) -> Vec<RulePattern> {
    let mut out = Vec::new();
    for (i, raw) in content.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        let candidate = match kind {
            RulesFileKind::Gitignore => trim_unescaped_end(line),
            RulesFileKind::Gitattributes => {
                let trimmed = line.trim_start();
                if trimmed.starts_with("[attr]") {
                    continue;
                }
                trimmed.split_whitespace().next().unwrap_or("")
            }
        };
        if candidate.is_empty() || candidate.starts_with('#') {
            continue;
        }
        let (negated, pattern) = match candidate.strip_prefix('!') {
            Some(rest) if kind == RulesFileKind::Gitignore => (true, rest),
            Some(_) => continue,
            None => (false, candidate),
        };
        if pattern.is_empty() {
            continue;
        }
        out.push(RulePattern {
            line: (i + 1) as u32,
            pattern: pattern.to_string(),
            negated,
        });
    }
    out
}

/// F-27.3: patrón equivalente para `git ls-files --exclude=…` (anclado a la raíz).
///
/// Un patrón con `/` (salvo el final) es relativo a la carpeta del archivo de reglas, así que se
/// le antepone esa carpeta; uno sin `/` vale a cualquier profundidad y se limita con el pathspec.
pub fn scoped_exclude(dir: &str, pattern: &str) -> String {
    let body = pattern.trim_end_matches('/');
    if dir.is_empty() || !body.contains('/') {
        return pattern.to_string();
    }
    format!("/{dir}/{}", pattern.trim_start_matches('/'))
}

/// Regla que hace que una ruta se ignore (`git check-ignore -v`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreMatch {
    /// Archivo de reglas (`.gitignore`, `a/.gitignore`, `info/exclude` o el global).
    pub source: String,
    pub line: u32,
    pub pattern: String,
}

impl IgnoreMatch {
    /// Una regla `!patrón` vuelve a incluir la ruta: no la ignora.
    pub fn ignores(&self) -> bool {
        !self.pattern.starts_with('!')
    }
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
    #[test]
    fn f_27_2_regla_en_el_gitignore_de_la_carpeta() {
        assert_eq!(
            folder_rule("src/app/debug.log", IgnoreKind::File).unwrap(),
            ("src/app/.gitignore".into(), "/debug.log".into())
        );
        assert_eq!(
            folder_rule("src/app/debug.log", IgnoreKind::Extension).unwrap(),
            ("src/app/.gitignore".into(), "*.log".into())
        );
        // La carpeta se ignora desde el .gitignore de su carpeta padre.
        assert_eq!(
            folder_rule("src/app/debug.log", IgnoreKind::Folder).unwrap(),
            ("src/.gitignore".into(), "/app/".into())
        );
        assert_eq!(
            folder_rule("src/tmp/", IgnoreKind::File).unwrap(),
            ("src/.gitignore".into(), "/tmp/".into())
        );
        // En la raíz es el .gitignore de siempre.
        assert_eq!(
            folder_rule("notas.txt", IgnoreKind::File).unwrap(),
            (".gitignore".into(), "/notas.txt".into())
        );
        assert_eq!(
            folder_rule("tmp/x", IgnoreKind::Folder).unwrap(),
            (".gitignore".into(), "/tmp/".into())
        );
        assert_eq!(
            folder_rule("x.log", IgnoreKind::Folder).unwrap_err().code,
            "ignore.no-folder"
        );
        assert_eq!(
            folder_rule("../x", IgnoreKind::File).unwrap_err().code,
            "ignore.invalid-path"
        );
    }

    #[test]
    fn f_27_3_solo_se_editan_gitignore_y_gitattributes() {
        assert_eq!(
            validate_rules_file(".gitignore").unwrap(),
            (".gitignore".into(), RulesFileKind::Gitignore)
        );
        assert_eq!(
            validate_rules_file("./web/.gitattributes").unwrap(),
            ("web/.gitattributes".into(), RulesFileKind::Gitattributes)
        );
        for bad in [
            "",
            "README.md",
            "/etc/.gitignore",
            "../.gitignore",
            ".git/.gitignore",
            "a//.gitignore",
            "x.gitignore",
            ".gitignore/",
        ] {
            assert_eq!(
                validate_rules_file(bad).unwrap_err().code,
                "ignore.invalid-rules-file",
                "{bad:?}"
            );
        }
        assert_eq!(rules_dir("web/app/.gitignore"), "web/app");
        assert_eq!(rules_dir(".gitignore"), "");
    }

    #[test]
    fn f_27_3_extrae_los_patrones_con_su_linea() {
        let content = "# build\n\n/target/\n!keep.log  \r\n*.log\n\\#raro\n!\n";
        let got = rule_patterns(content, RulesFileKind::Gitignore);
        let lines: Vec<_> = got
            .iter()
            .map(|r| (r.line, r.pattern.as_str(), r.negated))
            .collect();
        assert_eq!(
            lines,
            vec![
                (3, "/target/", false),
                (4, "keep.log", true),
                (5, "*.log", false),
                (6, "\\#raro", false),
            ]
        );
        let attrs = "# lfs\n[attr]binario -diff\n*.psd filter=lfs diff=lfs\n  *.sh text eol=lf\n";
        let got = rule_patterns(attrs, RulesFileKind::Gitattributes);
        assert_eq!(
            got.iter()
                .map(|r| (r.line, r.pattern.as_str()))
                .collect::<Vec<_>>(),
            vec![(3, "*.psd"), (4, "*.sh")]
        );
    }

    #[test]
    fn f_27_3_ancla_a_la_carpeta_los_patrones_con_barra() {
        assert_eq!(scoped_exclude("", "/target/"), "/target/");
        assert_eq!(scoped_exclude("web", "*.log"), "*.log");
        assert_eq!(scoped_exclude("web", "dist/"), "dist/");
        assert_eq!(scoped_exclude("web", "/dist/"), "/web/dist/");
        assert_eq!(scoped_exclude("web", "build/out"), "/web/build/out");
    }

    #[test]
    fn f_27_2_una_negacion_no_ignora() {
        let m = |p: &str| IgnoreMatch {
            source: ".gitignore".into(),
            line: 1,
            pattern: p.into(),
        };
        assert!(m("*.log").ignores());
        assert!(!m("!keep.log").ignores());
    }
}
