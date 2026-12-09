//! F-26: estado de submódulos y de Git LFS a partir de lo que entregan los adaptadores.
//!
//! El adaptador solo parsea la salida de git; aquí se combinan las fuentes y se decide el
//! estado que ve el usuario (lógica pura y testeada).

use arka_contract::{
    LargeFileDto, LargeFilesDto, LfsBreakdownDto, LfsCategoryDto, LfsFileDto, LfsStatusDto,
    LfsSuggestionDto, LfsTrackPreviewDto, SubmoduleChangeDto, SubmoduleDto, SubmoduleStateDto,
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
                dirty: change.is_some_and(|c| c.modified || c.untracked),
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
                dirty: false,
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
    let (total_bytes, breakdown) = lfs_breakdown(&files);
    LfsStatusDto {
        uses_lfs: !patterns.is_empty() || !files.is_empty(),
        installed: version.is_some(),
        version,
        patterns,
        files,
        total_bytes,
        breakdown,
        // F-26.14: lo rellena el handler (requiere consultar el repositorio).
        hooks_installed: false,
    }
}

/// Extensión en minúsculas del último segmento de la ruta (sin el punto).
fn extension(path: &str) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// F-26.9: tipo de un archivo de LFS según su extensión.
pub fn lfs_category(path: &str) -> LfsCategoryDto {
    const IMAGES: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "psd", "psb", "tif", "tiff", "bmp", "svg", "ico",
        "exr", "hdr", "tga", "heic", "raw", "ai", "sketch", "fig", "xcf", "kra",
    ];
    const MEDIA: &[&str] = &[
        "mp4", "mov", "avi", "mkv", "webm", "m4v", "mp3", "wav", "flac", "ogg", "aac", "m4a",
        "aiff",
    ];
    const BINARIES: &[&str] = &[
        "zip",
        "tar",
        "gz",
        "tgz",
        "7z",
        "rar",
        "xz",
        "bz2",
        "exe",
        "dll",
        "so",
        "dylib",
        "bin",
        "jar",
        "war",
        "dmg",
        "iso",
        "pkg",
        "msi",
        "apk",
        "aab",
        "ipa",
        "wasm",
        "o",
        "a",
        "lib",
        "pdb",
        "class",
        "deb",
        "rpm",
        "unitypackage",
        "fbx",
        "blend",
        "obj",
        "glb",
        "gltf",
        "onnx",
        "pt",
        "safetensors",
        "h5",
        "ckpt",
        "parquet",
        "sqlite",
        "db",
    ];
    match extension(path) {
        Some(e) if IMAGES.contains(&e.as_str()) => LfsCategoryDto::Images,
        Some(e) if MEDIA.contains(&e.as_str()) => LfsCategoryDto::Media,
        Some(e) if BINARIES.contains(&e.as_str()) => LfsCategoryDto::Binaries,
        _ => LfsCategoryDto::Other,
    }
}

/// F-26.9: bytes totales y desglose por tipo (solo categorías con archivos, mayores primero).
pub fn lfs_breakdown(files: &[LfsFileDto]) -> (u64, Vec<LfsBreakdownDto>) {
    let mut out: Vec<LfsBreakdownDto> = Vec::new();
    for f in files {
        let category = lfs_category(&f.path);
        let bytes = f.size.unwrap_or(0);
        match out.iter_mut().find(|b| b.category == category) {
            Some(b) => {
                b.files += 1;
                b.bytes += bytes;
            }
            None => out.push(LfsBreakdownDto {
                category,
                files: 1,
                bytes,
            }),
        }
    }
    out.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then(b.files.cmp(&a.files))
            .then((a.category as u8).cmp(&(b.category as u8)))
    });
    (out.iter().map(|b| b.bytes).sum(), out)
}

/// F-26.10: umbral por defecto del detector de archivos grandes (MB).
pub const LARGE_FILE_DEFAULT_MB: u32 = 10;
/// F-26.10: máximo de archivos que lista el detector.
pub const LARGE_FILES_LIMIT: usize = 100;

/// F-26.10: tamaño de un archivo del repositorio (último commit o nuevo sin seguimiento).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFileSize {
    pub path: String,
    pub size: u64,
    pub tracked: bool,
}

/// Coincidencia de un glob de `.gitattributes` (`*`, `?` y `**`) con una ruta.
fn glob_match(pattern: &[u8], text: &[u8]) -> bool {
    match (pattern.first(), text.first()) {
        (None, None) => true,
        (None, Some(_)) => false,
        (Some(b'*'), _) if pattern.get(1) == Some(&b'*') => {
            // `**` cruza carpetas; `**/` también casa con cero carpetas.
            let rest = &pattern[2..];
            let rest_no_slash = rest.strip_prefix(b"/").unwrap_or(rest);
            (0..=text.len()).any(|i| glob_match(rest, &text[i..]))
                || (rest.len() != rest_no_slash.len() && glob_match(rest_no_slash, text))
        }
        (Some(b'*'), _) => {
            let rest = &pattern[1..];
            (0..=text.len())
                .take_while(|&i| i == 0 || text[i - 1] != b'/')
                .any(|i| glob_match(rest, &text[i..]))
        }
        (Some(b'?'), Some(c)) if *c != b'/' => glob_match(&pattern[1..], &text[1..]),
        (Some(p), Some(c)) if p == c => glob_match(&pattern[1..], &text[1..]),
        _ => false,
    }
}

/// F-26.10: ¿cubre el patrón de LFS esta ruta? Sin `/`, el patrón se aplica al nombre del
/// archivo en cualquier carpeta (semántica de `.gitattributes`).
pub fn lfs_pattern_matches(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return false;
    }
    if pattern.contains('/') {
        let p = pattern.trim_start_matches('/');
        glob_match(p.as_bytes(), path.as_bytes())
    } else {
        let name = path.rsplit('/').next().unwrap_or(path);
        glob_match(pattern.as_bytes(), name.as_bytes())
    }
}

/// F-26.10: patrón recomendado para llevar un archivo a LFS (`*.ext` o la ruta exacta).
pub fn suggest_lfs_pattern(path: &str) -> String {
    match extension(path) {
        Some(ext) => format!("*.{ext}"),
        None => path.to_string(),
    }
}

/// F-26.10: archivos que superan el umbral y no cubre LFS, con los patrones recomendados.
pub fn large_file_report(
    candidates: Vec<RepoFileSize>,
    threshold_bytes: u64,
    lfs_patterns: &[String],
) -> LargeFilesDto {
    let mut big: Vec<RepoFileSize> = candidates
        .into_iter()
        .filter(|f| f.size >= threshold_bytes)
        .filter(|f| !lfs_patterns.iter().any(|p| lfs_pattern_matches(p, &f.path)))
        .collect();
    big.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    big.dedup_by(|a, b| a.path == b.path);
    let mut suggestions: Vec<LfsSuggestionDto> = Vec::new();
    for f in &big {
        let pattern = suggest_lfs_pattern(&f.path);
        match suggestions.iter_mut().find(|s| s.pattern == pattern) {
            Some(s) => {
                s.files += 1;
                s.bytes += f.size;
            }
            None => suggestions.push(LfsSuggestionDto {
                pattern,
                files: 1,
                bytes: f.size,
            }),
        }
    }
    suggestions.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| a.pattern.cmp(&b.pattern))
    });
    let more = big.len() > LARGE_FILES_LIMIT;
    big.truncate(LARGE_FILES_LIMIT);
    LargeFilesDto {
        threshold_bytes,
        files: big
            .into_iter()
            .map(|f| LargeFileDto {
                pattern: suggest_lfs_pattern(&f.path),
                path: f.path,
                size: f.size,
                tracked: f.tracked,
            })
            .collect(),
        more,
        suggestions,
    }
}

/// F-26.11: patrón aceptable para `git lfs track` (sin espacios, comentarios ni aspecto de opción).
pub fn validate_lfs_pattern(raw: &str) -> AppResult<String> {
    let p = raw.trim();
    if p.is_empty()
        || p.starts_with('-')
        || p.starts_with('#')
        || p.starts_with('!')
        || p.contains("..")
        || p.contains('\\')
        || p.chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"')
    {
        return fail(
            "lfs.invalid-pattern",
            format!("Patrón de LFS no válido: {raw}"),
        );
    }
    Ok(p.to_string())
}

/// F-26.13: ruta opcional para `git lfs pull|fetch --include=<ruta>` (vacía ⇒ todos los objetos).
///
/// `--include` es una lista separada por comas: una coma, un salto de línea, `..` o el aspecto de
/// opción se rechazan (`lfs.invalid-path`).
pub fn validate_lfs_include(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(p) = raw.map(str::trim).filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    if p.starts_with('-')
        || p.starts_with('/')
        || p.contains(',')
        || p.contains('\\')
        || p.split('/').any(|part| part == "..")
        || p.chars().any(char::is_control)
    {
        return fail("lfs.invalid-path", format!("Ruta de LFS no válida: {p}"));
    }
    Ok(Some(p.to_string()))
}

/// F-26.11: valida los patrones pedidos y calcula qué se hará y con qué comandos.
pub fn plan_lfs_configure(
    install: bool,
    track: &[String],
    untrack: &[String],
    existing: &[String],
) -> AppResult<LfsTrackPreviewDto> {
    let mut plan = LfsTrackPreviewDto {
        install,
        ..Default::default()
    };
    for raw in track {
        let p = validate_lfs_pattern(raw)?;
        if existing.contains(&p) {
            if !plan.already.contains(&p) {
                plan.already.push(p);
            }
        } else if !plan.track.contains(&p) {
            plan.track.push(p);
        }
    }
    for raw in untrack {
        let p = validate_lfs_pattern(raw)?;
        if !plan.untrack.contains(&p) && !plan.track.contains(&p) {
            plan.untrack.push(p);
        }
    }
    if install {
        plan.commands.push("git lfs install --local".into());
    }
    plan.commands
        .extend(plan.track.iter().map(|p| format!("git lfs track \"{p}\"")));
    plan.commands.extend(
        plan.untrack
            .iter()
            .map(|p| format!("git lfs untrack \"{p}\"")),
    );
    Ok(plan)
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
            changes: vec![change("vendor/lib", true, false, true)],
            tracking: vec![SubmoduleTracking {
                path: "vendor/lib".into(),
                ahead: 1,
                behind: 4,
            }],
        };
        let subs = build_submodules(&snap);
        // F-26.8: el commit distinto no tapa los cambios locales dentro del submódulo.
        assert!(subs[1].dirty);
        assert!(!subs[0].dirty);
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
                size: Some(42),
                cached: None,
            }],
        );
        assert!(ok.uses_lfs && ok.installed);
        assert_eq!(ok.total_bytes, 42);
        assert_eq!(ok.breakdown[0].category, LfsCategoryDto::Binaries);
        assert!(!lfs_status("", Some("x".into()), vec![]).uses_lfs);
    }

    fn lfs_file(path: &str, size: Option<u64>) -> LfsFileDto {
        LfsFileDto {
            path: path.into(),
            oid: "x".into(),
            downloaded: true,
            size,
            cached: None,
        }
    }

    #[test]
    fn f_26_9_clasifica_los_archivos_lfs_por_tipo() {
        assert_eq!(lfs_category("assets/Logo.PSD"), LfsCategoryDto::Images);
        assert_eq!(lfs_category("video/intro.mp4"), LfsCategoryDto::Media);
        assert_eq!(lfs_category("dist/app.ZIP"), LfsCategoryDto::Binaries);
        assert_eq!(lfs_category("data/notas.txt"), LfsCategoryDto::Other);
        assert_eq!(lfs_category("Makefile"), LfsCategoryDto::Other);
        assert_eq!(lfs_category(".psd"), LfsCategoryDto::Other);
    }

    #[test]
    fn f_26_9_desglose_lfs_por_tamano() {
        let (total, parts) = lfs_breakdown(&[
            lfs_file("a.png", Some(100)),
            lfs_file("b.jpg", Some(50)),
            lfs_file("c.zip", Some(400)),
            lfs_file("d.txt", None),
        ]);
        assert_eq!(total, 550);
        assert_eq!(parts[0].category, LfsCategoryDto::Binaries);
        assert_eq!(parts[1].category, LfsCategoryDto::Images);
        assert_eq!((parts[1].files, parts[1].bytes), (2, 150));
        assert_eq!(parts[2].category, LfsCategoryDto::Other);
        assert_eq!(parts[2].bytes, 0);
        assert!(lfs_breakdown(&[]).1.is_empty());
    }

    #[test]
    fn f_26_10_los_patrones_lfs_siguen_la_semantica_de_gitattributes() {
        assert!(lfs_pattern_matches("*.psd", "assets/deep/logo.psd"));
        assert!(!lfs_pattern_matches("*.psd", "assets/logo.psd.txt"));
        assert!(lfs_pattern_matches("video/**", "video/a/b.mp4"));
        assert!(!lfs_pattern_matches("video/**", "docs/video/a.mp4"));
        assert!(lfs_pattern_matches("/build/*.bin", "build/x.bin"));
        assert!(!lfs_pattern_matches("build/*.bin", "build/sub/x.bin"));
        assert!(lfs_pattern_matches("**/*.wav", "a/b/c.wav"));
        assert!(lfs_pattern_matches("**/*.wav", "c.wav"));
        assert!(lfs_pattern_matches("data?.csv", "x/data1.csv"));
        assert!(!lfs_pattern_matches("", "a"));
    }

    #[test]
    fn f_26_10_detecta_archivos_grandes_fuera_de_lfs() {
        let file = |path: &str, size: u64, tracked: bool| RepoFileSize {
            path: path.into(),
            size,
            tracked,
        };
        let report = large_file_report(
            vec![
                file("assets/a.psd", 30, true),
                file("assets/b.PSD", 20, false),
                file("video/intro.mp4", 90, true),
                file("README.md", 1, true),
                file("bin/tool", 15, true),
            ],
            10,
            &["video/**".to_string()],
        );
        assert_eq!(
            report
                .files
                .iter()
                .map(|f| f.path.as_str())
                .collect::<Vec<_>>(),
            vec!["assets/a.psd", "assets/b.PSD", "bin/tool"]
        );
        assert!(!report.files[1].tracked);
        assert_eq!(report.files[1].pattern, "*.psd");
        assert_eq!(report.suggestions[0].pattern, "*.psd");
        assert_eq!(
            (report.suggestions[0].files, report.suggestions[0].bytes),
            (2, 50)
        );
        assert_eq!(report.suggestions[1].pattern, "bin/tool");
        assert_eq!(report.threshold_bytes, 10);
        assert!(!report.more);
    }

    #[test]
    fn f_26_13_valida_la_ruta_de_include() {
        assert_eq!(validate_lfs_include(None).unwrap(), None);
        assert_eq!(validate_lfs_include(Some("  ")).unwrap(), None);
        assert_eq!(
            validate_lfs_include(Some(" assets/logo con espacio.psd ")).unwrap(),
            Some("assets/logo con espacio.psd".into())
        );
        for bad in [
            "-x",
            "/etc/passwd",
            "a,b",
            "a\\b",
            "../x",
            "a/../../b",
            "a\nb",
        ] {
            assert_eq!(
                validate_lfs_include(Some(bad)).unwrap_err().code,
                "lfs.invalid-path",
                "{bad}"
            );
        }
    }

    #[test]
    fn f_26_11_valida_patrones_y_planifica_los_comandos() {
        assert_eq!(validate_lfs_pattern(" *.psd ").unwrap(), "*.psd");
        for bad in ["", "--global", "# x", "!*.a", "a b", "../x", "a\"b"] {
            assert_eq!(
                validate_lfs_pattern(bad).unwrap_err().code,
                "lfs.invalid-pattern",
                "{bad}"
            );
        }
        let plan = plan_lfs_configure(
            true,
            &["*.psd".into(), "*.png".into(), "*.psd".into()],
            &["*.zip".into()],
            &["*.png".to_string()],
        )
        .unwrap();
        assert_eq!(plan.track, vec!["*.psd"]);
        assert_eq!(plan.already, vec!["*.png"]);
        assert_eq!(plan.untrack, vec!["*.zip"]);
        assert_eq!(
            plan.commands,
            vec![
                "git lfs install --local",
                "git lfs track \"*.psd\"",
                "git lfs untrack \"*.zip\""
            ]
        );
        assert!(plan_lfs_configure(false, &["-x".into()], &[], &[]).is_err());
    }
}
