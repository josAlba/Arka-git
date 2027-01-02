//! F-29: hooks de git (detección, estado y hook de ejemplo de Arka).
//!
//! El adaptador entrega los archivos de la carpeta de hooks y los marcadores del repositorio;
//! aquí se decide qué es un hook, si está activo, quién lo gestiona y si se puede ejecutar con
//! `git hook run` (lógica pura y testeada).

use arka_contract::{HookDto, HookManagerDto, HookRunDto, HooksDto};

use crate::shared::{AppResult, fail};

/// Hooks del lado cliente y servidor que reconoce git (`man githooks`), en orden de documentación.
pub const KNOWN_HOOKS: [&str; 28] = [
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-rebase",
    "post-checkout",
    "post-merge",
    "pre-push",
    "pre-receive",
    "update",
    "proc-receive",
    "post-receive",
    "post-update",
    "reference-transaction",
    "push-to-checkout",
    "pre-auto-gc",
    "post-rewrite",
    "sendemail-validate",
    "fsmonitor-watchman",
    "p4-changelist",
    "p4-prepare-changelist",
    "p4-post-changelist",
    "p4-pre-submit",
    "post-index-change",
];

/// Sufijo con el que Arka desactiva un hook de forma reversible.
pub const DISABLED_SUFFIX: &str = ".disabled";

/// Sufijo de las plantillas que `git init` copia en `.git/hooks`.
const SAMPLE_SUFFIX: &str = ".sample";

/// Hooks que reciben la ruta de un archivo con el mensaje de commit.
const MESSAGE_HOOKS: [&str; 3] = ["commit-msg", "prepare-commit-msg", "applypatch-msg"];

/// Mensaje de prueba por defecto para «Ejecutar ahora» en los hooks de mensaje.
pub const DEFAULT_TEST_MESSAGE: &str = "chore: prueba de hook desde Arka";

/// Marca que identifica el hook de ejemplo instalado por Arka.
pub const SAMPLE_MARKER: &str = "arka-git:sample-hook";

/// Nombre del hook de ejemplo de Arka.
pub const SAMPLE_HOOK: &str = "commit-msg";

/// Hook de ejemplo: valida que la primera línea siga Conventional Commits (POSIX sh).
pub const SAMPLE_COMMIT_MSG_HOOK: &str = r#"#!/bin/sh
# arka-git:sample-hook
# Instalado por Arka Git: valida que el mensaje siga Conventional Commits
# (https://www.conventionalcommits.org). Desactívalo o bórralo desde la vista «Hooks».
first=$(head -n 1 "$1")
case "$first" in
  "Merge "*|"Revert "*|"fixup! "*|"squash! "*|"amend! "*) exit 0 ;;
esac
if printf '%s\n' "$first" | grep -Eq '^(build|chore|ci|docs|feat|fix|perf|refactor|revert|style|test)(\([^)]+\))?!?: .+'; then
  exit 0
fi
echo "commit-msg (Arka): el mensaje no sigue Conventional Commits." >&2
echo "  Recibido: $first" >&2
echo "  Esperado: tipo(ámbito): descripción, p. ej. \"feat(ui): añade la vista Hooks\"" >&2
exit 1
"#;

/// Archivo de la carpeta de hooks tal y como lo ve el adaptador.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookFile {
    /// Nombre del archivo (`pre-commit`, `pre-commit.disabled`, `pre-commit.sample`…).
    pub file_name: String,
    /// Ruta absoluta.
    pub path: String,
    pub executable: bool,
    /// Primeros bytes del contenido (para reconocer al gestor).
    pub head: String,
}

/// Todo lo que el adaptador sabe de los hooks de un repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookSnapshot {
    /// Carpeta efectiva de hooks (absoluta).
    pub dir: String,
    /// `core.hooksPath` si está configurado.
    pub hooks_path: Option<String>,
    /// La carpeta efectiva no existe.
    pub dir_missing: bool,
    pub files: Vec<HookFile>,
    /// Nombres de los archivos de `.git/hooks` cuando `core.hooksPath` apunta a otra carpeta.
    pub default_files: Vec<String>,
    /// Archivos o carpetas presentes en la raíz del repositorio (`.husky`, `lefthook.yml`…).
    pub markers: Vec<String>,
    /// `git version` (p. ej. `git version 2.43.0`).
    pub git_version: Option<String>,
    /// Últimas ejecuciones conocidas (a mano o al fallar una operación).
    pub last_runs: Vec<HookRunDto>,
}

/// Nombre de hook válido (uno de los que reconoce git). Evita rutas y opciones.
pub fn validate_hook_name(name: &str) -> AppResult<&'static str> {
    match KNOWN_HOOKS.iter().find(|h| **h == name.trim()) {
        Some(h) => Ok(h),
        None => fail("hook.unknown", format!("«{name}» no es un hook de git")),
    }
}

/// `(nombre del hook, activo)` de un archivo de la carpeta de hooks; `None` si no es un hook.
pub fn classify_hook_file(file_name: &str) -> Option<(&'static str, bool)> {
    let (stem, active) = match file_name.strip_suffix(DISABLED_SUFFIX) {
        Some(stem) => (stem, false),
        None => (file_name, true),
    };
    KNOWN_HOOKS
        .iter()
        .find(|h| **h == stem)
        .map(|h| (*h, active))
}

/// Gestor que instaló un hook, según su contenido y `core.hooksPath`.
pub fn detect_manager(head: &str, hooks_path: Option<&str>) -> Option<HookManagerDto> {
    let lower = head.to_lowercase();
    if lower.contains(SAMPLE_MARKER) {
        Some(HookManagerDto::Arka)
    } else if lower.contains("husky") || hooks_path.is_some_and(|p| p.contains(".husky")) {
        Some(HookManagerDto::Husky)
    } else if lower.contains("lefthook") {
        Some(HookManagerDto::Lefthook)
    } else if lower.contains("pre-commit.com")
        || lower.contains("generated by pre-commit")
        || lower.contains("pre_commit")
    {
        Some(HookManagerDto::PreCommit)
    } else {
        None
    }
}

/// Gestor que delata un archivo de configuración de la raíz del repositorio.
fn marker_manager(marker: &str) -> Option<HookManagerDto> {
    match marker {
        ".husky" => Some(HookManagerDto::Husky),
        "lefthook.yml" | ".lefthook.yml" | "lefthook.yaml" | ".lefthook.yaml" | "lefthook.toml"
        | ".lefthook.toml" | "lefthook.json" | ".lefthook.json" => Some(HookManagerDto::Lefthook),
        ".pre-commit-config.yaml" | ".pre-commit-config.yml" => Some(HookManagerDto::PreCommit),
        _ => None,
    }
}

/// `(mayor, menor)` de la salida de `git version` (acepta sufijos como `.windows.1`).
pub fn parse_git_version(raw: &str) -> Option<(u32, u32)> {
    let version = raw
        .split_whitespace()
        .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts
        .next()?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()?;
    Some((major, minor))
}

/// `git hook run` existe desde git 2.36.
pub fn supports_hook_run(git_version: Option<&str>) -> bool {
    git_version
        .and_then(parse_git_version)
        .is_some_and(|v| v >= (2, 36))
}

/// ¿El hook recibe como argumento un archivo con el mensaje de commit?
pub fn takes_message(name: &str) -> bool {
    MESSAGE_HOOKS.contains(&name)
}

/// Estado visible de los hooks del repositorio.
pub fn build_hooks(snapshot: &HookSnapshot) -> HooksDto {
    let hooks_path = snapshot.hooks_path.as_deref();
    let mut hooks: Vec<(usize, HookDto)> = Vec::new();
    for file in &snapshot.files {
        let Some((name, active)) = classify_hook_file(&file.file_name) else {
            continue;
        };
        // Si conviven `x` y `x.disabled`, manda el activo (es el que ejecuta git).
        if let Some(existing) = hooks.iter_mut().find(|(_, h)| h.name == name) {
            if existing.1.active || !active {
                continue;
            }
            hooks.retain(|(_, h)| h.name != name);
        }
        let order = KNOWN_HOOKS
            .iter()
            .position(|h| *h == name)
            .unwrap_or(usize::MAX);
        hooks.push((
            order,
            HookDto {
                name: name.to_string(),
                path: file.path.clone(),
                active,
                executable: file.executable,
                manager: detect_manager(&file.head, hooks_path),
                last_run: snapshot
                    .last_runs
                    .iter()
                    .rev()
                    .find(|r| r.hook == name)
                    .cloned(),
            },
        ));
    }
    hooks.sort_by_key(|(order, _)| *order);
    let hooks: Vec<HookDto> = hooks.into_iter().map(|(_, h)| h).collect();

    let mut managers: Vec<HookManagerDto> = Vec::new();
    let found = snapshot
        .markers
        .iter()
        .filter_map(|m| marker_manager(m))
        .chain(hooks_path.and_then(|p| detect_manager("", Some(p))))
        .chain(hooks.iter().filter_map(|h| h.manager));
    for m in found {
        if !managers.contains(&m) {
            managers.push(m);
        }
    }

    let unrecognized = snapshot
        .files
        .iter()
        .map(|f| f.file_name.as_str())
        .filter(|n| classify_hook_file(n).is_none() && !n.ends_with(SAMPLE_SUFFIX))
        .map(str::to_string)
        .collect();
    let shadowed = snapshot
        .default_files
        .iter()
        .filter_map(|n| classify_hook_file(n))
        .filter(|(_, active)| *active)
        .map(|(name, _)| name.to_string())
        .collect();

    HooksDto {
        dir_missing: snapshot.dir_missing,
        unrecognized,
        shadowed,
        dir: snapshot.dir.clone(),
        hooks_path: snapshot.hooks_path.clone(),
        managers,
        hooks,
        git_hook_run: supports_hook_run(snapshot.git_version.as_deref()),
    }
}

/// Archivo (activo o desactivado) de un hook en el snapshot.
pub fn find_hook_file<'a>(
    snapshot: &'a HookSnapshot,
    name: &str,
    active: bool,
) -> Option<&'a HookFile> {
    snapshot
        .files
        .iter()
        .find(|f| classify_hook_file(&f.file_name).is_some_and(|(n, a)| n == name && a == active))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, executable: bool, head: &str) -> HookFile {
        HookFile {
            file_name: name.into(),
            path: format!("/r/.git/hooks/{name}"),
            executable,
            head: head.into(),
        }
    }

    #[test]
    fn f_29_solo_los_nombres_de_git_son_hooks() {
        assert_eq!(validate_hook_name("pre-commit").unwrap(), "pre-commit");
        for bad in ["../pre-commit", "pre-commit.sample", "-x", "", "foo"] {
            assert_eq!(
                validate_hook_name(bad).unwrap_err().code,
                "hook.unknown",
                "{bad}"
            );
        }
        assert_eq!(classify_hook_file("pre-push"), Some(("pre-push", true)));
        assert_eq!(
            classify_hook_file("pre-push.disabled"),
            Some(("pre-push", false))
        );
        assert_eq!(classify_hook_file("pre-push.sample"), None);
        assert_eq!(classify_hook_file("README"), None);
    }

    #[test]
    fn f_29_detecta_el_gestor_por_contenido_y_hooks_path() {
        assert_eq!(
            detect_manager("#!/bin/sh\n. \"$(dirname \"$0\")/_/husky.sh\"", None),
            Some(HookManagerDto::Husky)
        );
        assert_eq!(
            detect_manager("#!/bin/sh\n", Some(".husky/_")),
            Some(HookManagerDto::Husky)
        );
        assert_eq!(
            detect_manager("#!/bin/sh\ncall_lefthook run \"pre-commit\"", None),
            Some(HookManagerDto::Lefthook)
        );
        assert_eq!(
            detect_manager(
                "#!/usr/bin/env bash\n# File generated by pre-commit: https://pre-commit.com",
                None
            ),
            Some(HookManagerDto::PreCommit)
        );
        assert_eq!(
            detect_manager(SAMPLE_COMMIT_MSG_HOOK, None),
            Some(HookManagerDto::Arka)
        );
        assert_eq!(detect_manager("#!/bin/sh\nexit 0", None), None);
    }

    #[test]
    fn f_29_git_hook_run_necesita_git_2_36() {
        assert_eq!(parse_git_version("git version 2.53.0"), Some((2, 53)));
        assert_eq!(
            parse_git_version("git version 2.35.1.windows.2"),
            Some((2, 35))
        );
        assert_eq!(parse_git_version("basura"), None);
        assert!(supports_hook_run(Some("git version 2.36.0")));
        assert!(!supports_hook_run(Some("git version 2.35.9")));
        assert!(!supports_hook_run(None));
    }

    #[test]
    fn f_29_construye_la_vista_con_estado_gestor_y_ultima_salida() {
        let snapshot = HookSnapshot {
            dir: "/r/.git/hooks".into(),
            hooks_path: None,
            files: vec![
                file("pre-push.sample", true, ""),
                file("pre-push", false, "#!/bin/sh"),
                file("commit-msg.disabled", true, SAMPLE_COMMIT_MSG_HOOK),
                file("pre-commit", true, "# File generated by pre-commit"),
            ],
            markers: vec![".pre-commit-config.yaml".into(), "README.md".into()],
            git_version: Some("git version 2.40.0".into()),
            last_runs: vec![HookRunDto {
                hook: "pre-commit".into(),
                exit_code: 1,
                stdout: String::new(),
                stderr: "falla".into(),
                duration_ms: 4,
                via_git: true,
                at: "2026-12-08T10:00:00Z".into(),
            }],
            ..Default::default()
        };
        let dto = build_hooks(&snapshot);
        let names: Vec<_> = dto.hooks.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, vec!["pre-commit", "commit-msg", "pre-push"]);
        assert!(dto.hooks[0].active && dto.hooks[0].executable);
        assert_eq!(dto.hooks[0].last_run.as_ref().unwrap().exit_code, 1);
        assert!(!dto.hooks[1].active);
        assert_eq!(dto.hooks[1].manager, Some(HookManagerDto::Arka));
        assert!(!dto.hooks[2].executable);
        assert_eq!(
            dto.managers,
            vec![HookManagerDto::PreCommit, HookManagerDto::Arka]
        );
        assert!(dto.git_hook_run);
    }

    #[test]
    fn f_29_si_conviven_activo_y_desactivado_manda_el_activo() {
        for files in [
            vec![
                file("pre-commit.disabled", true, ""),
                file("pre-commit", true, ""),
            ],
            vec![
                file("pre-commit", true, ""),
                file("pre-commit.disabled", true, ""),
            ],
        ] {
            let dto = build_hooks(&HookSnapshot {
                files,
                ..Default::default()
            });
            assert_eq!(dto.hooks.len(), 1);
            assert!(dto.hooks[0].active);
        }
    }

    #[test]
    fn f_29_hooks_path_de_husky_se_detecta_aunque_no_haya_hooks() {
        let dto = build_hooks(&HookSnapshot {
            hooks_path: Some(".husky/_".into()),
            ..Default::default()
        });
        assert_eq!(dto.managers, vec![HookManagerDto::Husky]);
        assert_eq!(dto.hooks_path.as_deref(), Some(".husky/_"));
    }

    #[test]
    fn f_29_informa_de_los_archivos_que_git_no_reconoce_y_de_los_hooks_anulados() {
        let dto = build_hooks(&HookSnapshot {
            files: vec![
                file("pre-commit.sh", true, ""),
                file("pre-push.sample", true, ""),
                file("pre-push", true, ""),
            ],
            default_files: vec![
                "commit-msg".into(),
                "pre-commit.sample".into(),
                "pre-push.disabled".into(),
            ],
            dir_missing: false,
            ..Default::default()
        });
        assert_eq!(dto.unrecognized, vec!["pre-commit.sh"]);
        assert_eq!(dto.shadowed, vec!["commit-msg"]);
    }

    #[test]
    fn f_29_busca_el_archivo_activo_o_desactivado() {
        let snapshot = HookSnapshot {
            files: vec![
                file("pre-commit.disabled", true, ""),
                file("pre-push", true, ""),
            ],
            ..Default::default()
        };
        assert!(find_hook_file(&snapshot, "pre-commit", true).is_none());
        assert_eq!(
            find_hook_file(&snapshot, "pre-commit", false)
                .unwrap()
                .file_name,
            "pre-commit.disabled"
        );
        assert!(find_hook_file(&snapshot, "pre-push", true).is_some());
        assert!(takes_message("commit-msg") && !takes_message("pre-commit"));
    }
}
