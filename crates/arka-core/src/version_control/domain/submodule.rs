//! F-26: estado de submódulos y de Git LFS a partir de lo que entregan los adaptadores.
//!
//! El adaptador solo parsea la salida de git; aquí se combinan las fuentes y se decide el
//! estado que ve el usuario (lógica pura y testeada).

use arka_contract::{
    LfsFileDto, LfsStatusDto, SubmoduleChangeDto, SubmoduleDto, SubmoduleStateDto,
};

use crate::shared::{AppResult, fail};

/// Línea de `git submodule status [--cached]`: prefijo, hash y ruta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmoduleLine {
    /// ` ` al día, `-` sin inicializar, `+` commit distinto, `U` conflicto.
    pub prefix: char,
    pub commit: String,
    pub path: String,
}

/// Entrada de `.gitmodules` (`submodule.<nombre>.path|url|branch`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleConfig {
    pub name: String,
    pub path: String,
    pub url: Option<String>,
    /// F-26.3: rama que sigue `git submodule update --remote`.
    pub branch: Option<String>,
}

/// F-26.3: commits por delante y por detrás de la rama remota del submódulo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleTracking {
    pub path: String,
    pub ahead: u32,
    pub behind: u32,
}

/// Todo lo que el adaptador sabe de los submódulos de un repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleSnapshot {
    /// `git submodule status --recursive` (commit actual).
    pub current: Vec<SubmoduleLine>,
    /// `git submodule status --cached --recursive` (commit registrado).
    pub cached: Vec<SubmoduleLine>,
    pub config: Vec<SubmoduleConfig>,
    /// Cambios de submódulos de `git status` (cambios dentro de ellos).
    pub changes: Vec<SubmoduleChangeDto>,
    /// F-26.3: ahead/behind de cada submódulo inicializado (según el último fetch).
    pub tracking: Vec<SubmoduleTracking>,
}

/// Estado visible de un submódulo.
pub fn classify_submodule(prefix: char, change: Option<&SubmoduleChangeDto>) -> SubmoduleStateDto {
    match prefix {
        '-' => SubmoduleStateDto::Uninitialized,
        'U' => SubmoduleStateDto::Conflict,
        '+' => SubmoduleStateDto::CommitDiffers,
        _ if change.is_some_and(|c| c.modified || c.untracked) => SubmoduleStateDto::Modified,
        _ if change.is_some_and(|c| c.commit_changed) => SubmoduleStateDto::CommitDiffers,
        _ => SubmoduleStateDto::UpToDate,
    }
}

/// F-26.3: nivel de anidamiento: cuántos otros submódulos contienen a este.
pub fn nesting_depth(path: &str, all: &[&str]) -> u32 {
    all.iter()
        .filter(|other| {
            !other.is_empty()
                && path.len() > other.len()
                && path.starts_with(**other)
                && path.as_bytes()[other.len()] == b'/'
        })
        .count() as u32
}

/// F-26.3: referencia remota que sigue el submódulo (`origin/<rama>` o `origin/HEAD`).
///
/// `branch = .` significa «la misma rama que el superproyecto»: se usa `origin/HEAD`.
pub fn submodule_upstream(branch: Option<&str>) -> String {
    match branch.map(str::trim).filter(|b| !b.is_empty() && *b != ".") {
        Some(b) => format!("origin/{b}"),
        None => "origin/HEAD".into(),
    }
}

/// Une estado actual, registrado, `.gitmodules` y cambios internos en la lista que ve la UI.
pub fn build_submodules(snapshot: &SubmoduleSnapshot) -> Vec<SubmoduleDto> {
    let mut out: Vec<SubmoduleDto> = snapshot
        .current
        .iter()
        .map(|line| {
            let config = snapshot.config.iter().find(|c| c.path == line.path);
            let change = snapshot.changes.iter().find(|c| c.path == line.path);
            let tracking = snapshot.tracking.iter().find(|t| t.path == line.path);
            let expected = snapshot
                .cached
                .iter()
                .find(|c| c.path == line.path)
                .map(|c| c.commit.clone());
            let state = classify_submodule(line.prefix, change);
            SubmoduleDto {
                name: config.map_or_else(|| line.path.clone(), |c| c.name.clone()),
                path: line.path.clone(),
                url: config.and_then(|c| c.url.clone()),
                expected_commit: expected.or_else(|| Some(line.commit.clone())),
                current_commit: (state != SubmoduleStateDto::Uninitialized)
                    .then(|| line.commit.clone()),
                state,
                branch: config.and_then(|c| c.branch.clone()),
                ahead: tracking.map(|t| t.ahead),
                behind: tracking.map(|t| t.behind),
                depth: 0,
            }
        })
        .collect();
    // Declarados en `.gitmodules` pero sin entrada en el índice todavía.
    for c in &snapshot.config {
        if !out.iter().any(|s| s.path == c.path) {
            out.push(SubmoduleDto {
                name: c.name.clone(),
                path: c.path.clone(),
                url: c.url.clone(),
                expected_commit: None,
                current_commit: None,
                state: SubmoduleStateDto::Uninitialized,
                branch: c.branch.clone(),
                ahead: None,
                behind: None,
                depth: 0,
            });
        }
    }
    let paths: Vec<String> = out.iter().map(|s| s.path.clone()).collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    for s in &mut out {
        s.depth = nesting_depth(&s.path, &refs);
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// F-26.4: URL aceptable para `git submodule add` (no vacía, sin espacios ni aspecto de opción).
pub fn validate_submodule_url(url: &str) -> AppResult<&str> {
    let u = url.trim();
    if u.is_empty() || u.starts_with('-') || u.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return fail("submodule.invalid-url", "URL de submódulo no válida");
    }
    Ok(u)
}

/// F-26.4: ruta destino relativa y segura, sin `/` final ni segmentos `.git`.
pub fn validate_submodule_path(path: &str) -> AppResult<String> {
    let p = path.trim().trim_start_matches("./").trim_end_matches('/');
    if p.is_empty()
        || p.starts_with('-')
        || p.starts_with('/')
        || p.contains('\\')
        || p.contains(':')
        || p.chars().any(char::is_control)
        || p.split('/')
            .any(|seg| seg.is_empty() || seg == ".." || seg == "." || seg == ".git")
    {
        return fail("submodule.invalid-path", "Ruta de submódulo no válida");
    }
    Ok(p.to_string())
}

/// F-26.4: rama opcional (`-b`): sin espacios ni aspecto de opción.
pub fn validate_submodule_branch(branch: Option<&str>) -> AppResult<Option<String>> {
    match branch.map(str::trim).filter(|b| !b.is_empty()) {
        None => Ok(None),
        Some(b) if b.starts_with('-') || b.chars().any(|c| c.is_whitespace() || c == '~') => {
            fail("submodule.invalid-branch", "Rama no válida")
        }
        Some(b) => Ok(Some(b.to_string())),
    }
}

/// F-26.4: comando equivalente para la vista previa.
pub fn submodule_add_command(url: &str, path: &str, branch: Option<&str>) -> String {
    match branch {
        Some(b) => format!("git submodule add -b {b} -- {url} {path}"),
        None => format!("git submodule add -- {url} {path}"),
    }
}

/// F-26.5: un paso al quitar un submódulo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmoduleRemovalStep {
    /// `git submodule deinit -f -- <ruta>`: vacía el directorio y olvida la configuración local.
    Deinit,
    /// `git rm -f -- <ruta>`: borra el directorio, el gitlink y su entrada de `.gitmodules`.
    Remove,
    /// `git rm --cached -- <ruta>`: solo deja de registrarlo (los archivos siguen en disco).
    RemoveCached,
    /// `git config -f .gitmodules --remove-section submodule.<nombre>` + `git add .gitmodules`.
    DropGitmodulesEntry,
}

/// F-26.5: pasos según lo que el usuario quiera conservar. Nunca se borra con `rm -rf`.
pub fn plan_submodule_removal(
    keep_files: bool,
    keep_gitmodules: bool,
) -> Vec<SubmoduleRemovalStep> {
    use SubmoduleRemovalStep::*;
    match (keep_files, keep_gitmodules) {
        // `git rm` (sin --cached) quita también la entrada de `.gitmodules`.
        (false, false) => vec![Deinit, Remove],
        (false, true) => vec![Deinit, RemoveCached],
        (true, false) => vec![RemoveCached, DropGitmodulesEntry],
        (true, true) => vec![RemoveCached],
    }
}

/// F-26.5: comando equivalente de un paso, para la vista previa.
pub fn removal_command(step: SubmoduleRemovalStep, path: &str, name: &str) -> String {
    match step {
        SubmoduleRemovalStep::Deinit => format!("git submodule deinit -f -- {path}"),
        SubmoduleRemovalStep::Remove => format!("git rm -f -- {path}"),
        SubmoduleRemovalStep::RemoveCached => format!("git rm --cached -- {path}"),
        SubmoduleRemovalStep::DropGitmodulesEntry => format!(
            "git config -f .gitmodules --remove-section submodule.{name} && git add .gitmodules"
        ),
    }
}

/// F-26.5: la confirmación escrita debe ser exactamente la ruta del submódulo.
pub fn check_submodule_confirmation(path: &str, confirm: &str) -> AppResult<()> {
    if confirm.trim() != path {
        return fail(
            "submodule.confirm-mismatch",
            format!("Escribe «{path}» para confirmar"),
        );
    }
    Ok(())
}

/// F-26.6: máximo de commits que se muestran en la vista previa de «Actualizar al remoto».
pub const SUBMODULE_RANGE_LIMIT: usize = 50;

/// Patrones de `.gitattributes` con `filter=lfs`.
pub fn lfs_patterns(gitattributes: &str) -> Vec<String> {
    gitattributes
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            let pattern = parts.next()?;
            parts
                .any(|attr| attr == "filter=lfs")
                .then(|| pattern.to_string())
        })
        .collect()
}

/// Estado LFS: uso declarado, herramienta instalada y archivos (solo si está instalada).
pub fn lfs_status(
    gitattributes: &str,
    version: Option<String>,
    files: Vec<LfsFileDto>,
) -> LfsStatusDto {
    let patterns = lfs_patterns(gitattributes);
    LfsStatusDto {
        uses_lfs: !patterns.is_empty() || !files.is_empty(),
        installed: version.is_some(),
        version,
        patterns,
        files,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(prefix: char, commit: &str, path: &str) -> SubmoduleLine {
        SubmoduleLine {
            prefix,
            commit: commit.into(),
            path: path.into(),
        }
    }

    fn change(path: &str, commit: bool, modified: bool, untracked: bool) -> SubmoduleChangeDto {
        SubmoduleChangeDto {
            path: path.into(),
            commit_changed: commit,
            modified,
            untracked,
        }
    }

    #[test]
    fn f_26_clasifica_el_estado_del_submodulo() {
        assert_eq!(
            classify_submodule('-', None),
            SubmoduleStateDto::Uninitialized
        );
        assert_eq!(classify_submodule('U', None), SubmoduleStateDto::Conflict);
        assert_eq!(
            classify_submodule('+', None),
            SubmoduleStateDto::CommitDiffers
        );
        assert_eq!(classify_submodule(' ', None), SubmoduleStateDto::UpToDate);
        assert_eq!(
            classify_submodule(' ', Some(&change("a", false, true, false))),
            SubmoduleStateDto::Modified
        );
        assert_eq!(
            classify_submodule(' ', Some(&change("a", false, false, true))),
            SubmoduleStateDto::Modified
        );
        assert_eq!(
            classify_submodule(' ', Some(&change("a", true, false, false))),
            SubmoduleStateDto::CommitDiffers
        );
    }

    #[test]
    fn f_26_une_estado_actual_registrado_y_gitmodules() {
        let snap = SubmoduleSnapshot {
            current: vec![
                line('+', "bbb", "vendor/lib"),
                line('-', "ccc", "docs/theme"),
            ],
            cached: vec![
                line(' ', "aaa", "vendor/lib"),
                line('-', "ccc", "docs/theme"),
            ],
            config: vec![
                SubmoduleConfig {
                    name: "lib".into(),
                    path: "vendor/lib".into(),
                    url: Some("https://x/lib.git".into()),
                    branch: Some("main".into()),
                },
                SubmoduleConfig {
                    name: "theme".into(),
                    path: "docs/theme".into(),
                    url: Some("https://x/theme.git".into()),
                    ..Default::default()
                },
                SubmoduleConfig {
                    name: "nuevo".into(),
                    path: "zzz/nuevo".into(),
                    url: None,
                    ..Default::default()
                },
            ],
            changes: vec![],
            tracking: vec![SubmoduleTracking {
                path: "vendor/lib".into(),
                ahead: 1,
                behind: 4,
            }],
        };
        let subs = build_submodules(&snap);
        assert_eq!(
            subs.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(),
            vec!["docs/theme", "vendor/lib", "zzz/nuevo"]
        );
        let lib = &subs[1];
        assert_eq!(lib.name, "lib");
        assert_eq!(lib.url.as_deref(), Some("https://x/lib.git"));
        assert_eq!(lib.expected_commit.as_deref(), Some("aaa"));
        assert_eq!(lib.current_commit.as_deref(), Some("bbb"));
        assert_eq!(lib.state, SubmoduleStateDto::CommitDiffers);
        assert_eq!(lib.branch.as_deref(), Some("main"));
        assert_eq!((lib.ahead, lib.behind), (Some(1), Some(4)));
        let theme = &subs[0];
        assert_eq!(theme.state, SubmoduleStateDto::Uninitialized);
        assert_eq!(theme.current_commit, None);
        assert_eq!((theme.ahead, theme.behind), (None, None));
        assert_eq!(subs[2].state, SubmoduleStateDto::Uninitialized);
    }

    #[test]
    fn f_26_3_anidamiento_y_rama_remota() {
        let all = ["vendor/lib", "vendor/lib/deps/x", "vendor/library", "a"];
        assert_eq!(nesting_depth("vendor/lib", &all), 0);
        assert_eq!(nesting_depth("vendor/lib/deps/x", &all), 1);
        assert_eq!(nesting_depth("vendor/library", &all), 0);
        let snap = SubmoduleSnapshot {
            current: vec![
                line(' ', "a", "vendor/lib"),
                line(' ', "b", "vendor/lib/deps/x"),
            ],
            ..Default::default()
        };
        let subs = build_submodules(&snap);
        assert_eq!(subs.iter().map(|s| s.depth).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(submodule_upstream(Some("main")), "origin/main");
        assert_eq!(submodule_upstream(Some(".")), "origin/HEAD");
        assert_eq!(submodule_upstream(None), "origin/HEAD");
    }

    #[test]
    fn f_26_4_valida_url_ruta_y_rama_al_anadir() {
        assert_eq!(
            validate_submodule_url(" https://x/lib.git ").unwrap(),
            "https://x/lib.git"
        );
        for bad in ["", "--upload-pack=x", "a b", "x\ny"] {
            assert_eq!(
                validate_submodule_url(bad).unwrap_err().code,
                "submodule.invalid-url",
                "{bad:?}"
            );
        }
        assert_eq!(
            validate_submodule_path("./vendor/lib/").unwrap(),
            "vendor/lib"
        );
        for bad in [
            "", "/abs", "../fuera", "a/../b", "-x", ".git/x", "a//b", "C:\\x", "a\\b",
        ] {
            assert_eq!(
                validate_submodule_path(bad).unwrap_err().code,
                "submodule.invalid-path",
                "{bad:?}"
            );
        }
        assert_eq!(validate_submodule_branch(Some(" ")).unwrap(), None);
        assert_eq!(
            validate_submodule_branch(Some("main")).unwrap().as_deref(),
            Some("main")
        );
        assert!(validate_submodule_branch(Some("-b")).is_err());
        assert_eq!(
            submodule_add_command("u", "p", Some("dev")),
            "git submodule add -b dev -- u p"
        );
        assert_eq!(
            submodule_add_command("u", "p", None),
            "git submodule add -- u p"
        );
    }

    #[test]
    fn f_26_5_plan_para_quitar_un_submodulo() {
        use SubmoduleRemovalStep::*;
        assert_eq!(plan_submodule_removal(false, false), vec![Deinit, Remove]);
        assert_eq!(
            plan_submodule_removal(false, true),
            vec![Deinit, RemoveCached]
        );
        assert_eq!(
            plan_submodule_removal(true, false),
            vec![RemoveCached, DropGitmodulesEntry]
        );
        assert_eq!(plan_submodule_removal(true, true), vec![RemoveCached]);
        // Conservar los archivos nunca pasa por deinit ni por `git rm` sin --cached.
        assert!(!plan_submodule_removal(true, false).contains(&Deinit));
        assert_eq!(
            removal_command(Remove, "vendor/lib", "lib"),
            "git rm -f -- vendor/lib"
        );
        assert!(
            removal_command(DropGitmodulesEntry, "vendor/lib", "lib")
                .contains("--remove-section submodule.lib")
        );
        assert!(check_submodule_confirmation("vendor/lib", " vendor/lib ").is_ok());
        assert_eq!(
            check_submodule_confirmation("vendor/lib", "lib")
                .unwrap_err()
                .code,
            "submodule.confirm-mismatch"
        );
    }

    #[test]
    fn f_26_detecta_patrones_lfs_en_gitattributes() {
        let attrs = "# binarios\n*.psd filter=lfs diff=lfs merge=lfs -text\n*.md text\n\
                     assets/** filter=lfs diff=lfs merge=lfs -text\n";
        assert_eq!(lfs_patterns(attrs), vec!["*.psd", "assets/**"]);
        assert!(lfs_patterns("*.txt text\n").is_empty());
    }

    #[test]
    fn f_26_estado_lfs_avisa_si_falta_la_herramienta() {
        let s = lfs_status("*.bin filter=lfs -text\n", None, vec![]);
        assert!(s.uses_lfs);
        assert!(!s.installed);
        let ok = lfs_status(
            "",
            Some("git-lfs/3.5.1".into()),
            vec![LfsFileDto {
                path: "a.bin".into(),
                oid: "abc".into(),
                downloaded: false,
            }],
        );
        assert!(ok.uses_lfs && ok.installed);
        assert!(!lfs_status("", Some("x".into()), vec![]).uses_lfs);
    }
}
