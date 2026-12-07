//! F-21.3: lectura del worktree con exclusiones y deny-list antes de leer.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use arka_core::memory::application::ports::{RepoSource, SourceFile};
use arka_core::memory::domain::redaction::SecretsPolicy;
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use super::super::git::GitRunner;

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

    fn ignored_by_gitignore(root: &Path, rel: &str) -> bool {
        let mut patterns = Vec::new();
        for name in [".gitignore", ".arkaignore"] {
            if let Ok(text) = fs::read_to_string(root.join(name)) {
                for line in text.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
                        continue;
                    }
                    patterns.push(line.trim_start_matches('/').to_string());
                }
            }
        }
        patterns.iter().any(|pattern| {
            let p = pattern.trim_end_matches('/');
            if p.is_empty() {
                return false;
            }
            if !p.contains('/') {
                rel.split('/').any(|part| part == p)
                    || (p.starts_with('*') && rel.ends_with(&p[1..]))
            } else {
                rel == p || rel.starts_with(&format!("{p}/"))
            }
        })
    }

    fn relevant(path: &Path) -> Option<&'static str> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => Some("rust"),
            Some("md") | Some("markdown") => Some("markdown"),
            _ => None,
        }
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
        let mut files = Vec::new();
        for entry in WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                if e.file_type().is_dir() {
                    e.depth() == 0
                        || (!matches!(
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
                        ) && !(name.starts_with('.') && name.len() > 1))
                } else {
                    true
                }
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
            let rel = path
                .strip_prefix(&root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if rel.is_empty()
                || self.policy.is_denied_path(&rel)
                || Self::ignored_by_gitignore(&root, &rel)
            {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.len() > 2_000_000 {
                continue;
            }
            let text = match fs::read_to_string(path) {
                Ok(t) => t,
                Err(_) => continue,
            };
            let mut h = Sha256::new();
            h.update(text.as_bytes());
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            files.push(SourceFile {
                path: rel,
                size: meta.len(),
                modified_ms,
                hash: hex::encode(h.finalize()),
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
        if meta.len() > 2_000_000 {
            return Err(DomainError::new(
                "memory.file-too-large",
                "Archivo demasiado grande para el índice",
            ));
        }
        fs::read_to_string(&full).map_err(|e| io("leer archivo", e))
    }

    async fn changed_paths(&self, repo: &str, staged: bool) -> AppResult<Vec<String>> {
        let mut args = vec!["diff".to_string(), "--name-only".into()];
        if staged {
            args.push("--cached".into());
        }
        let out = self.git.exec(repo, &args).await?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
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
}
