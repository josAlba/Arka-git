//! F-38.1: archivar una rama, tag o commit con `git archive` (reglas puras, sin E/S).
//!
//! `git archive` exporta solo el árbol del commit: nunca incluye `.git` ni el historial. Aquí se
//! validan las entradas del usuario (ref, nombre de archivo, prefijo y exclusiones) y se construyen
//! los argumentos; las exclusiones se expresan con la pathspec mágica `:(exclude)`.

use std::path::Path;

use arka_contract::{ArchiveFormatDto, ArchiveRef};

use crate::shared::{AppResult, fail};

/// Máximo de patrones de exclusión aceptados en un archivado.
pub const ARCHIVE_MAX_EXCLUDES: usize = 64;

/// Archivado validado, listo para ejecutar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivePlan {
    pub reference: String,
    pub format: ArchiveFormatDto,
    /// Vacío o terminado en `/`.
    pub prefix: String,
    /// Ruta completa del archivo de salida.
    pub output: String,
    pub excludes: Vec<String>,
    pub overwrite: bool,
}

/// Extensión canónica del formato (con punto).
pub fn archive_extension(format: ArchiveFormatDto) -> &'static str {
    match format {
        ArchiveFormatDto::Zip => ".zip",
        ArchiveFormatDto::TarGz => ".tar.gz",
    }
}

/// Añade la extensión del formato si el nombre no la lleva ya (`.tgz` vale para tar.gz).
pub fn with_archive_extension(name: &str, format: ArchiveFormatDto) -> String {
    let lower = name.to_lowercase();
    let has = match format {
        ArchiveFormatDto::Zip => lower.ends_with(".zip"),
        ArchiveFormatDto::TarGz => lower.ends_with(".tar.gz") || lower.ends_with(".tgz"),
    };
    if has {
        name.to_string()
    } else {
        format!("{name}{}", archive_extension(format))
    }
}

/// Nombre sugerido: `<repo>-<ref>` con `/` sustituidas por `-` y la extensión del formato.
pub fn suggest_archive_name(repo_name: &str, reference: &str, format: ArchiveFormatDto) -> String {
    let clean = |s: &str| {
        s.trim()
            .chars()
            .map(|c| {
                if c == '/' || c == '\\' || c.is_whitespace() || c == ':' {
                    '-'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim_matches(['-', '.'])
            .to_string()
    };
    let (repo, reference) = (clean(repo_name), clean(reference));
    let base = match (repo.is_empty(), reference.is_empty()) {
        (true, true) => "archive".to_string(),
        (false, true) => repo,
        (true, false) => reference,
        (false, false) => format!("{repo}-{reference}"),
    };
    with_archive_extension(&base, format)
}

fn invalid(code: &str, message: String) -> AppResult<String> {
    fail(code, message)
}

/// Rama, tag o commit: no vacío, sin espacios, sin aspecto de opción ni de rango.
pub fn validate_archive_ref(raw: &str) -> AppResult<String> {
    let r = raw.trim();
    if r.is_empty()
        || r.starts_with('-')
        || r.contains("..")
        || r.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return invalid(
            "archive.invalid-ref",
            format!("Referencia no válida: {raw}"),
        );
    }
    Ok(r.to_string())
}

/// Nombre del archivo: sin carpetas, sin aspecto de opción y no reservado.
pub fn validate_archive_file_name(raw: &str) -> AppResult<String> {
    let n = raw.trim();
    if n.is_empty()
        || n == "."
        || n == ".."
        || n.starts_with('-')
        || n.contains(['/', '\\'])
        || n.chars().any(char::is_control)
    {
        return invalid(
            "archive.invalid-name",
            format!("Nombre de archivo no válido: {raw}"),
        );
    }
    Ok(n.to_string())
}

/// Prefijo de carpeta: relativo, sin `..`; se normaliza a `carpeta/` (o vacío).
pub fn normalize_archive_prefix(raw: &str) -> AppResult<String> {
    let p = raw.trim().trim_matches('/');
    if p.is_empty() {
        return Ok(String::new());
    }
    if p.contains('\\')
        || p.starts_with('-')
        || p.chars().any(char::is_control)
        || p.split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return invalid(
            "archive.invalid-prefix",
            format!("Prefijo de carpeta no válido: {raw}"),
        );
    }
    Ok(format!("{p}/"))
}

/// Patrón de exclusión: relativo a la raíz, sin `..` y sin pathspec mágica propia.
pub fn normalize_exclude(raw: &str) -> AppResult<Option<String>> {
    let p = raw.trim().trim_start_matches("./").trim_start_matches('/');
    let p = p.trim_end_matches('/');
    if p.is_empty() {
        return Ok(None);
    }
    if p.starts_with(':')
        || p.contains('\\')
        || p.chars().any(char::is_control)
        || p.split('/').any(|seg| seg == "..")
    {
        return fail(
            "archive.invalid-exclude",
            format!("Patrón de exclusión no válido: {raw}"),
        );
    }
    Ok(Some(p.to_string()))
}

/// Valida el comando y calcula la ruta de salida.
pub fn plan_archive(cmd: &ArchiveRef) -> AppResult<ArchivePlan> {
    let reference = validate_archive_ref(&cmd.reference)?;
    let directory = cmd.directory.trim();
    if directory.is_empty() || !Path::new(directory).is_absolute() {
        return fail(
            "archive.invalid-directory",
            "Elige una carpeta de destino".to_string(),
        );
    }
    let name = with_archive_extension(&validate_archive_file_name(&cmd.file_name)?, cmd.format);
    let prefix = normalize_archive_prefix(&cmd.prefix)?;
    let mut excludes = Vec::new();
    for raw in &cmd.excludes {
        if let Some(p) = normalize_exclude(raw)?
            && !excludes.contains(&p)
        {
            excludes.push(p);
        }
    }
    if excludes.len() > ARCHIVE_MAX_EXCLUDES {
        return fail(
            "archive.too-many-excludes",
            format!("Como máximo {ARCHIVE_MAX_EXCLUDES} patrones de exclusión"),
        );
    }
    let output = Path::new(directory)
        .join(&name)
        .to_string_lossy()
        .into_owned();
    Ok(ArchivePlan {
        reference,
        format: cmd.format,
        prefix,
        output,
        excludes,
        overwrite: cmd.overwrite,
    })
}

/// Argumentos de `git archive` (sin el binario). `commit` es el hash ya resuelto.
pub fn archive_args(plan: &ArchivePlan, commit: &str) -> Vec<String> {
    let format = match plan.format {
        ArchiveFormatDto::Zip => "zip",
        ArchiveFormatDto::TarGz => "tar.gz",
    };
    let mut args = vec!["archive".to_string(), format!("--format={format}")];
    if !plan.prefix.is_empty() {
        args.push(format!("--prefix={}", plan.prefix));
    }
    args.push("-o".into());
    args.push(plan.output.clone());
    args.push(commit.to_string());
    if !plan.excludes.is_empty() {
        args.push("--".into());
        args.push(".".into());
        args.extend(plan.excludes.iter().map(|p| format!(":(exclude){p}")));
    }
    args
}

/// Comando equivalente para mostrar en el resumen del wizard.
pub fn archive_command_preview(plan: &ArchivePlan) -> String {
    archive_args(plan, &plan.reference)
        .iter()
        .map(|a| {
            if a.contains([' ', '(', ')', '*']) {
                format!("'{a}'")
            } else {
                a.clone()
            }
        })
        .fold("git".to_string(), |acc, a| format!("{acc} {a}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd() -> ArchiveRef {
        ArchiveRef {
            repo: "/r".into(),
            reference: "main".into(),
            format: ArchiveFormatDto::Zip,
            prefix: String::new(),
            directory: if cfg!(windows) { "C:\\out" } else { "/out" }.into(),
            file_name: "app-main".into(),
            excludes: vec![],
            overwrite: false,
        }
    }

    #[test]
    fn f_38_1_anade_la_extension_del_formato_si_falta() {
        assert_eq!(with_archive_extension("a", ArchiveFormatDto::Zip), "a.zip");
        assert_eq!(
            with_archive_extension("a.ZIP", ArchiveFormatDto::Zip),
            "a.ZIP"
        );
        assert_eq!(
            with_archive_extension("a.tgz", ArchiveFormatDto::TarGz),
            "a.tgz"
        );
        assert_eq!(
            with_archive_extension("a.zip", ArchiveFormatDto::TarGz),
            "a.zip.tar.gz"
        );
    }

    #[test]
    fn f_38_1_sugiere_un_nombre_con_repo_y_ref_sin_barras() {
        assert_eq!(
            suggest_archive_name("arka", "feature/x", ArchiveFormatDto::TarGz),
            "arka-feature-x.tar.gz"
        );
        assert_eq!(
            suggest_archive_name("", "v1.0", ArchiveFormatDto::Zip),
            "v1.0.zip"
        );
        assert_eq!(
            suggest_archive_name("", "", ArchiveFormatDto::Zip),
            "archive.zip"
        );
    }

    #[test]
    fn f_38_1_rechaza_refs_con_aspecto_de_opcion_o_rango() {
        for bad in ["", "-x", "a..b", "a b", "--output=/etc"] {
            assert_eq!(
                validate_archive_ref(bad).unwrap_err().code,
                "archive.invalid-ref",
                "{bad}"
            );
        }
        assert_eq!(validate_archive_ref(" v1.0 ").unwrap(), "v1.0");
    }

    #[test]
    fn f_38_1_el_nombre_no_puede_llevar_carpetas() {
        for bad in ["", "..", "a/b.zip", "a\\b.zip", "-o.zip"] {
            assert!(validate_archive_file_name(bad).is_err(), "{bad}");
        }
        assert_eq!(validate_archive_file_name(" x.zip ").unwrap(), "x.zip");
    }

    #[test]
    fn f_38_1_normaliza_el_prefijo_y_rechaza_salir_de_la_raiz() {
        assert_eq!(normalize_archive_prefix("").unwrap(), "");
        assert_eq!(normalize_archive_prefix("/app/").unwrap(), "app/");
        assert_eq!(normalize_archive_prefix("a/b").unwrap(), "a/b/");
        for bad in ["../x", "a/../b", "a//b", "a\\b", "-x"] {
            assert_eq!(
                normalize_archive_prefix(bad).unwrap_err().code,
                "archive.invalid-prefix",
                "{bad}"
            );
        }
    }

    #[test]
    fn f_38_1_normaliza_exclusiones_y_rechaza_pathspec_magica() {
        assert_eq!(
            normalize_exclude(" target/ ").unwrap().as_deref(),
            Some("target")
        );
        assert_eq!(normalize_exclude("/docs").unwrap().as_deref(), Some("docs"));
        assert_eq!(
            normalize_exclude("*.log").unwrap().as_deref(),
            Some("*.log")
        );
        assert_eq!(normalize_exclude("   ").unwrap(), None);
        for bad in [":(top)x", "../x", "a/../../b"] {
            assert_eq!(
                normalize_exclude(bad).unwrap_err().code,
                "archive.invalid-exclude",
                "{bad}"
            );
        }
    }

    #[test]
    fn f_38_1_el_plan_exige_carpeta_absoluta_y_une_la_ruta() {
        let mut c = cmd();
        let plan = plan_archive(&c).unwrap();
        assert!(plan.output.ends_with("app-main.zip"), "{}", plan.output);
        assert!(plan.output.starts_with(&c.directory));
        c.directory = "relativa".into();
        assert_eq!(
            plan_archive(&c).unwrap_err().code,
            "archive.invalid-directory"
        );
        c.directory = String::new();
        assert!(plan_archive(&c).is_err());
    }

    #[test]
    fn f_38_1_los_argumentos_usan_prefijo_salida_y_exclude() {
        let mut c = cmd();
        c.format = ArchiveFormatDto::TarGz;
        c.prefix = "app".into();
        c.excludes = vec!["target/".into(), "".into(), "target".into(), "*.log".into()];
        let plan = plan_archive(&c).unwrap();
        assert_eq!(plan.excludes, vec!["target", "*.log"]);
        let args = archive_args(&plan, "abc123");
        assert_eq!(
            args,
            vec![
                "archive".to_string(),
                "--format=tar.gz".into(),
                "--prefix=app/".into(),
                "-o".into(),
                plan.output.clone(),
                "abc123".into(),
                "--".into(),
                ".".into(),
                ":(exclude)target".into(),
                ":(exclude)*.log".into(),
            ]
        );
        let preview = archive_command_preview(&plan);
        assert!(preview.starts_with("git archive --format=tar.gz --prefix=app/ -o "));
        assert!(
            preview.contains("main -- . ':(exclude)target'"),
            "{preview}"
        );
    }

    #[test]
    fn f_38_1_sin_exclusiones_no_hay_pathspec() {
        let plan = plan_archive(&cmd()).unwrap();
        let args = archive_args(&plan, "h");
        assert_eq!(args.last().map(String::as_str), Some("h"));
        assert!(!args.iter().any(|a| a == "--prefix=" || a == "--"));
    }

    #[test]
    fn f_38_1_limita_el_numero_de_exclusiones() {
        let mut c = cmd();
        c.excludes = (0..=ARCHIVE_MAX_EXCLUDES)
            .map(|i| format!("d{i}"))
            .collect();
        assert_eq!(
            plan_archive(&c).unwrap_err().code,
            "archive.too-many-excludes"
        );
    }
}
