//! F-21.3: lectura del worktree con exclusiones y deny-list antes de leer.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use arka_core::memory::application::ports::{RepoSource, SourceFile};
use arka_core::memory::domain::redaction::SecretsPolicy;
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;
use walkdir::WalkDir;

use super::super::git::GitRunner;

/// Tamaño máximo de archivo que entra en el índice.
const MAX_FILE_BYTES: u64 = 2_000_000;

/// Fuente local: worktree + Git. Nunca escribe en el repositorio.
#[derive(Clone)]
pub struct MemoryRepoSource {
    git: GitRunner,
    policy: SecretsPolicy,
}

impl MemoryRepoSource {
    pub fn new(git: GitRunner, home: impl Into<String>) -> Self {
        Self {
            git,
            policy: SecretsPolicy::new(home),
        }
    }

    fn relevant(path: &Path) -> Option<&'static str> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => Some("rust"),
            Some("md") | Some("markdown") => Some("markdown"),
            _ => None,
        }
    }
}

/// Regla de `.gitignore`/`.arkaignore` (subconjunto: `*`, `?`, `**`, `/` y `!`).
#[derive(Debug, Clone)]
struct IgnoreRule {
    pattern: String,
    negated: bool,
    dir_only: bool,
    anchored: bool,
}

/// F-21.3: reglas de exclusión del worktree, leídas una vez por pasada.
#[derive(Debug, Clone, Default)]
pub struct IgnoreRules {
    rules: Vec<IgnoreRule>,
}

impl IgnoreRules {
    /// Lee `.gitignore` y `.arkaignore` de la raíz (en ese orden; la última regla gana).
    pub fn load(root: &Path) -> Self {
        let text = [".gitignore", ".arkaignore"]
            .iter()
            .filter_map(|name| fs::read_to_string(root.join(name)).ok())
            .collect::<Vec<_>>()
            .join("\n");
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Self {
        let rules = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|line| {
                let (negated, line) = match line.strip_prefix('!') {
                    Some(rest) => (true, rest),
                    None => (false, line),
                };
                let dir_only = line.ends_with('/');
                let line = line.trim_end_matches('/');
                let anchored = line.contains('/');
                let pattern = line.trim_start_matches('/').to_string();
                (!pattern.is_empty()).then_some(IgnoreRule {
                    pattern,
                    negated,
                    dir_only,
                    anchored,
                })
            })
            .collect();
        Self { rules }
    }

    /// Una ruta queda fuera si lo está ella o cualquiera de sus carpetas (como en Git, no se
    /// puede reincluir algo dentro de una carpeta excluida).
    pub fn is_ignored(&self, rel: &str, is_dir: bool) -> bool {
        if self.rules.is_empty() {
            return false;
        }
        let parent_ignored = rel
            .char_indices()
            .filter(|(_, ch)| *ch == '/')
            .any(|(i, _)| self.matches(&rel[..i], true));
        parent_ignored || self.matches(rel, is_dir)
    }

    fn matches(&self, path: &str, is_dir: bool) -> bool {
        let name = path.rsplit('/').next().unwrap_or(path);
        let mut ignored = false;
        for rule in &self.rules {
            if rule.dir_only && !is_dir {
                continue;
            }
            let target = if rule.anchored { path } else { name };
            if glob(rule.pattern.as_bytes(), target.as_bytes()) {
                ignored = !rule.negated;
            }
        }
        ignored
    }
}

/// Comodines de gitignore: `*` y `?` no cruzan `/`; `**` sí (y `**/` admite cero carpetas).
fn glob(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.first() {
        None => text.is_empty(),
        Some(b'*') if pattern.get(1) == Some(&b'*') => {
            let rest = &pattern[2..];
            let zero_dirs = rest
                .strip_prefix(b"/")
                .is_some_and(|after_slash| glob(after_slash, text));
            zero_dirs || (0..=text.len()).any(|i| glob(rest, &text[i..]))
        }
        Some(b'*') => {
            let rest = &pattern[1..];
            for i in 0..=text.len() {
                if glob(rest, &text[i..]) {
                    return true;
                }
                if text.get(i) == Some(&b'/') {
                    break;
                }
            }
            false
        }
        Some(b'?') => text.first().is_some_and(|c| *c != b'/') && glob(&pattern[1..], &text[1..]),
        Some(c) => text.first() == Some(c) && glob(&pattern[1..], &text[1..]),
    }
}

fn io(context: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::new("memory.source", format!("{context}: {e}"))
}

#[async_trait]
impl RepoSource for MemoryRepoSource {
    async fn head_rev(&self, repo: &str) -> AppResult<String> {
        let out = self
            .git
            .exec(repo, &["rev-parse".into(), "HEAD".into()])
            .await?;
        Ok(out.trim().to_string())
    }

    async fn branch(&self, repo: &str) -> AppResult<String> {
        let out = self
            .git
            .exec(
                repo,
                &["rev-parse".into(), "--abbrev-ref".into(), "HEAD".into()],
            )
            .await?;
        Ok(out.trim().to_string())
    }

    async fn is_dirty(&self, repo: &str) -> AppResult<bool> {
        let out = self
            .git
            .exec(repo, &["status".into(), "--porcelain".into()])
            .await?;
        Ok(!out.trim().is_empty())
    }

    async fn is_shallow(&self, repo: &str) -> AppResult<bool> {
        if let Ok(out) = self
            .git
            .exec(
                repo,
                &["rev-parse".into(), "--is-shallow-repository".into()],
            )
            .await
        {
            return Ok(out.trim() == "true");
        }
        Ok(Path::new(repo).join(".git/shallow").exists())
    }

    async fn list_files(&self, repo: &str) -> AppResult<Vec<SourceFile>> {
        let root = PathBuf::from(repo);
        if !root.exists() {
            return Err(io("repositorio inexistente", repo));
        }
        let rules = IgnoreRules::load(&root);
        let relative = |path: &Path| {
            path.strip_prefix(&root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default()
        };
        let mut files = Vec::new();
        for entry in WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if !e.file_type().is_dir() || e.depth() == 0 {
                    return true;
                }
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git"
                        | "target"
                        | "node_modules"
                        | "dist"
                        | "vendor"
                        | ".venv"
                        | "__pycache__"
                        | ".idea"
                        | ".vscode"
                ) && !(name.starts_with('.') && name.len() > 1)
                    && !rules.is_ignored(&relative(e.path()), true)
            })
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let Some(language) = Self::relevant(path) else {
                continue;
            };
            let rel = relative(path);
            if rel.is_empty() || self.policy.is_denied_path(&rel) || rules.is_ignored(&rel, false) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() > MAX_FILE_BYTES {
                continue;
            }
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            // Solo metadatos: el contenido se lee una vez, al parsear (#324).
            files.push(SourceFile {
                path: rel,
                size: meta.len(),
                modified_ms,
                hash: String::new(),
                language: language.into(),
            });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    async fn read_text(&self, repo: &str, path: &str) -> AppResult<String> {
        if self.policy.is_denied_path(path) {
            return Err(DomainError::new(
                "memory.denied-path",
                "Ruta excluida por la política de secretos",
            ));
        }
        let full = Path::new(repo).join(path);
        let meta = fs::metadata(&full).map_err(|e| io("leer archivo", e))?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(DomainError::new(
                "memory.file-too-large",
                "Archivo demasiado grande para el índice",
            ));
        }
        fs::read_to_string(&full).map_err(|e| io("leer archivo", e))
    }

    async fn changed_paths(&self, repo: &str, staged: bool) -> AppResult<Vec<String>> {
        // #415: `-z` para no recibir rutas entrecomilladas ni recortarlas.
        let mut args = vec!["diff".to_string(), "--name-only".into(), "-z".into()];
        if staged {
            args.push("--cached".into());
        }
        let out = self.git.exec(repo, &args).await?;
        Ok(out
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect())
    }
}

/// Política expuesta para que el indexador aplique exactamente la misma deny-list.
pub fn policy(home: impl Into<String>) -> SecretsPolicy {
    SecretsPolicy::new(home)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn f_21_3_exclusiones_por_nombre_y_extension() {
        let root = tempdir().unwrap();
        fs::create_dir_all(root.path().join("target")).unwrap();
        fs::write(root.path().join("target/x.rs"), "fn x(){}").unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(root.path().join("src/a.rs"), "fn a(){}").unwrap();
        fs::write(root.path().join("README.md"), "# Hola").unwrap();
        fs::write(root.path().join("logo.png"), "no").unwrap();
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        let files =
            futures::executor::block_on(source.list_files(root.path().to_str().unwrap())).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"src/a.rs"));
        assert!(paths.contains(&"README.md"));
        assert!(!paths.iter().any(|p| p.starts_with("target/")));
        assert!(!paths.contains(&"logo.png"));
    }

    #[cfg(unix)]
    #[test]
    fn f_21_3_lista_un_repo_abierto_por_enlace_sin_seguir_los_interiores() {
        use std::os::unix::fs::symlink;
        let real = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::write(real.path().join("a.rs"), "fn a(){}").unwrap();
        fs::write(outside.path().join("fuera.rs"), "fn f(){}").unwrap();
        symlink(outside.path(), real.path().join("enlace")).unwrap();
        symlink(outside.path().join("fuera.rs"), real.path().join("b.rs")).unwrap();
        let links = tempdir().unwrap();
        let root = links.path().join("repo");
        symlink(real.path(), &root).unwrap();
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        let files = futures::executor::block_on(source.list_files(root.to_str().unwrap())).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["a.rs"]);
    }

    #[test]
    fn f_21_30_no_lee_env_ni_claves() {
        let root = tempdir().unwrap();
        fs::write(root.path().join(".env"), "TOKEN=secreto").unwrap();
        fs::write(root.path().join("id.pem"), "key").unwrap();
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        let files =
            futures::executor::block_on(source.list_files(root.path().to_str().unwrap())).unwrap();
        assert!(files.is_empty());
    }

    #[test]
    fn f_21_3_respeta_arkaignore() {
        let root = tempdir().unwrap();
        fs::write(root.path().join(".arkaignore"), "generated/\n").unwrap();
        fs::create_dir_all(root.path().join("generated")).unwrap();
        fs::write(root.path().join("generated/x.rs"), "fn x(){}").unwrap();
        fs::write(root.path().join("keep.rs"), "fn k(){}").unwrap();
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        let files =
            futures::executor::block_on(source.list_files(root.path().to_str().unwrap())).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"keep.rs"));
        assert!(!paths.contains(&"generated/x.rs"));
    }

    #[test]
    fn f_21_3_reglas_de_ignore_con_barra_comodines_y_negacion() {
        let rules =
            IgnoreRules::parse("src/*.rs\n!src/keep.rs\n*.md\n!/README.md\n/build\nlogs/\n# c\n");
        assert!(rules.is_ignored("src/a.rs", false));
        assert!(
            !rules.is_ignored("src/keep.rs", false),
            "la negación reincluye"
        );
        assert!(!rules.is_ignored("src/sub/a.rs", false), "`*` no cruza `/`");
        assert!(
            !rules.is_ignored("other/src/a.rs", false),
            "con `/` se ancla a la raíz"
        );
        assert!(rules.is_ignored("docs/guia.md", false));
        assert!(!rules.is_ignored("README.md", false));
        assert!(rules.is_ignored("build/x.rs", false));
        assert!(!rules.is_ignored("a/build/x.rs", false), "`/build` anclado");
        assert!(
            rules.is_ignored("a/logs/x.rs", false),
            "carpeta a cualquier profundidad"
        );
        assert!(
            !rules.is_ignored("logs", false),
            "`logs/` solo aplica a carpetas"
        );
        let deep = IgnoreRules::parse("**/gen/**\n");
        assert!(deep.is_ignored("gen/a.rs", false));
        assert!(deep.is_ignored("x/y/gen/a.rs", false));
    }

    #[test]
    fn f_21_3_lista_sin_leer_contenido_y_respeta_negacion() {
        let root = tempdir().unwrap();
        fs::write(root.path().join(".gitignore"), "src/*.rs\n!src/keep.rs\n").unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(root.path().join("src/a.rs"), "fn a(){}").unwrap();
        fs::write(root.path().join("src/keep.rs"), "fn k(){}").unwrap();
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        let files =
            futures::executor::block_on(source.list_files(root.path().to_str().unwrap())).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["src/keep.rs"]);
        // El hash se calcula al leer para parsear (una sola lectura por archivo).
        assert!(files[0].hash.is_empty());
        assert_eq!(files[0].size, 8);
        assert!(files[0].modified_ms > 0);
    }
}
