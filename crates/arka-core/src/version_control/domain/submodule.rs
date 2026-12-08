//! F-26: estado de submódulos y de Git LFS a partir de lo que entregan los adaptadores.
//!
//! El adaptador solo parsea la salida de git; aquí se combinan las fuentes y se decide el
//! estado que ve el usuario (lógica pura y testeada).

use arka_contract::{
    LfsFileDto, LfsStatusDto, SubmoduleChangeDto, SubmoduleDto, SubmoduleStateDto,
};

/// Línea de `git submodule status [--cached]`: prefijo, hash y ruta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmoduleLine {
    /// ` ` al día, `-` sin inicializar, `+` commit distinto, `U` conflicto.
    pub prefix: char,
    pub commit: String,
    pub path: String,
}

/// Entrada de `.gitmodules` (`submodule.<nombre>.path|url`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleConfig {
    pub name: String,
    pub path: String,
    pub url: Option<String>,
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

/// Une estado actual, registrado, `.gitmodules` y cambios internos en la lista que ve la UI.
pub fn build_submodules(snapshot: &SubmoduleSnapshot) -> Vec<SubmoduleDto> {
    let mut out: Vec<SubmoduleDto> = snapshot
        .current
        .iter()
        .map(|line| {
            let config = snapshot.config.iter().find(|c| c.path == line.path);
            let change = snapshot.changes.iter().find(|c| c.path == line.path);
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
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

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
                },
                SubmoduleConfig {
                    name: "theme".into(),
                    path: "docs/theme".into(),
                    url: Some("https://x/theme.git".into()),
                },
                SubmoduleConfig {
                    name: "nuevo".into(),
                    path: "zzz/nuevo".into(),
                    url: None,
                },
            ],
            changes: vec![],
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
        let theme = &subs[0];
        assert_eq!(theme.state, SubmoduleStateDto::Uninitialized);
        assert_eq!(theme.current_commit, None);
        assert_eq!(subs[2].state, SubmoduleStateDto::Uninitialized);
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
