//! F-27: lectura y escritura de `.gitignore` / `.git/info/exclude` y `git rm --cached`.

use std::path::{Path, PathBuf};

use arka_contract::IgnoreTargetDto;
use arka_core::shared::{AppResult, DomainError};
use arka_core::version_control::application::ports::IgnoreGateway;
use async_trait::async_trait;

use super::runner::GitRunner;
use crate::git_args;

#[derive(Clone)]
pub struct GitIgnoreFiles {
    git: GitRunner,
}

impl GitIgnoreFiles {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    /// Ruta absoluta del archivo destino. `info/exclude` se pide a git (worktrees, `GIT_DIR`).
    async fn absolute(&self, repo: &str, target: IgnoreTargetDto) -> AppResult<PathBuf> {
        match target {
            IgnoreTargetDto::Gitignore => Ok(Path::new(repo).join(".gitignore")),
            IgnoreTargetDto::Exclude => {
                let out = self
                    .git
                    .exec(repo, &git_args!["rev-parse", "--git-path", "info/exclude"])
                    .await?;
                let p = PathBuf::from(out.trim());
                Ok(if p.is_absolute() {
                    p
                } else {
                    Path::new(repo).join(p)
                })
            }
        }
    }
}

fn io_error(e: std::io::Error) -> DomainError {
    DomainError::new("ignore.io", e.to_string())
}

/// Ruta para mostrar: relativa a la raíz del repositorio si está dentro, con `/`.
pub fn display_path(repo: &str, file: &Path) -> String {
    match file.strip_prefix(repo) {
        Ok(rel) => rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => file.to_string_lossy().into_owned(),
    }
}

#[async_trait]
impl IgnoreGateway for GitIgnoreFiles {
    async fn rules_file(&self, repo: &str, target: IgnoreTargetDto) -> AppResult<String> {
        Ok(display_path(repo, &self.absolute(repo, target).await?))
    }

    async fn read_rules(&self, repo: &str, target: IgnoreTargetDto) -> AppResult<String> {
        let path = self.absolute(repo, target).await?;
        match tokio::fs::read_to_string(&path).await {
            Ok(s) => Ok(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(io_error(e)),
        }
    }

    async fn write_rules(
        &self,
        repo: &str,
        target: IgnoreTargetDto,
        content: &str,
    ) -> AppResult<()> {
        let path = self.absolute(repo, target).await?;
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(io_error)?;
        }
        tokio::fs::write(&path, content).await.map_err(io_error)
    }

    async fn is_tracked(&self, repo: &str, path: &str) -> AppResult<bool> {
        let out = self
            .git
            .exec(repo, &git_args!["ls-files", "-z", "--", path])
            .await?;
        Ok(!out.trim_matches('\0').is_empty())
    }

    async fn untrack(&self, repo: &str, path: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["rm", "--cached", "-r", "-q", "--", path])
            .await
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_27_muestra_la_ruta_relativa_al_repo() {
        assert_eq!(
            display_path("/r/app", Path::new("/r/app/.git/info/exclude")),
            ".git/info/exclude"
        );
        assert_eq!(
            display_path("/r/app", Path::new("/r/main/.git/info/exclude")),
            "/r/main/.git/info/exclude"
        );
    }
}
