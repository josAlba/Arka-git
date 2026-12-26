//! F-27: lectura y escritura de `.gitignore` / `.git/info/exclude` y `git rm --cached`.

use std::path::{Path, PathBuf};

use arka_contract::IgnoreTargetDto;
use arka_core::shared::{AppResult, DomainError};
use arka_core::version_control::application::ports::IgnoreGateway;
use arka_core::version_control::domain::IgnoreMatch;
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner};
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
            // `FolderGitignore` lo resuelve el handler con `folder_rule` (aquí, la raíz).
            IgnoreTargetDto::Gitignore | IgnoreTargetDto::FolderGitignore => {
                Ok(Path::new(repo).join(".gitignore"))
            }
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

/// Salida de `git check-ignore -v -z`: `origen NUL línea NUL patrón NUL ruta NUL`.
pub fn parse_check_ignore(repo: &str, out: &str) -> Option<IgnoreMatch> {
    let mut fields = out.split('\0');
    let source = fields.next()?;
    let line = fields.next()?;
    let pattern = fields.next()?;
    if source.is_empty() || pattern.is_empty() {
        return None;
    }
    Some(IgnoreMatch {
        source: display_path(repo, Path::new(source)),
        line: line.parse().unwrap_or(0),
        pattern: pattern.to_string(),
    })
}

/// Rutas separadas por NUL (`ls-files -z`), sin duplicados y como mucho `limit`.
pub fn parse_nul_paths(out: &str, limit: usize) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    out.split('\0')
        .filter(|p| !p.is_empty())
        .filter(|p| seen.insert(*p))
        .take(limit)
        .map(str::to_string)
        .collect()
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
            .exec(
                repo,
                &git_args!["--literal-pathspecs", "ls-files", "-z", "--", path],
            )
            .await?;
        Ok(!out.trim_matches('\0').is_empty())
    }

    async fn untrack(&self, repo: &str, path: &str) -> AppResult<()> {
        self.git
            .exec(
                repo,
                &git_args![
                    "--literal-pathspecs",
                    "rm",
                    "--cached",
                    "-r",
                    "-q",
                    "--",
                    path
                ],
            )
            .await
            .map(drop)
    }

    async fn read_file(&self, repo: &str, file: &str) -> AppResult<Option<String>> {
        match tokio::fs::read_to_string(Path::new(repo).join(file)).await {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_error(e)),
        }
    }

    async fn write_file(&self, repo: &str, file: &str, content: &str) -> AppResult<()> {
        let path = Path::new(repo).join(file);
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(io_error)?;
        }
        tokio::fs::write(&path, content).await.map_err(io_error)
    }

    async fn check_ignore(&self, repo: &str, path: &str) -> AppResult<Option<IgnoreMatch>> {
        // Código 1: ninguna regla casa. `--no-index` también mira las rutas con seguimiento.
        let out = self
            .git
            .exec_with(
                Some(repo),
                &git_args!["check-ignore", "-v", "-z", "--no-index", "--stdin"],
                &GitOptions {
                    // `-z` exige `--stdin`: la ruta viaja por la entrada terminada en NUL.
                    input: Some(format!("{path}\0")),
                    ok_codes: Some(vec![0, 1]),
                    ..Default::default()
                },
            )
            .await?;
        Ok(parse_check_ignore(repo, &out))
    }

    async fn matching_files(
        &self,
        repo: &str,
        dir: &str,
        exclude: &str,
        limit: usize,
    ) -> AppResult<Vec<String>> {
        let exclude = format!("--exclude={exclude}");
        let scope = if dir.is_empty() { "." } else { dir };
        let out = self
            .git
            .exec(
                repo,
                &git_args!["ls-files", "-z", "-c", "-o", "-i", exclude, "--", scope],
            )
            .await?;
        Ok(parse_nul_paths(&out, limit))
    }

    async fn tracked_ignored(&self, repo: &str, limit: usize) -> AppResult<Vec<String>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args!["ls-files", "-z", "-c", "-i", "--exclude-standard"],
            )
            .await?;
        Ok(parse_nul_paths(&out, limit))
    }

    async fn untrack_paths(&self, repo: &str, paths: &[String]) -> AppResult<()> {
        let mut args = git_args!["--literal-pathspecs", "rm", "--cached", "-r", "-q", "--"];
        args.extend(paths.iter().cloned());
        self.git.exec(repo, &args).await.map(drop)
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
    #[test]
    fn f_27_2_lee_la_regla_de_check_ignore() {
        let out = "/r/app/web/.gitignore\x003\x00*.log\x00web/a.log\x00";
        assert_eq!(
            parse_check_ignore("/r/app", out),
            Some(IgnoreMatch {
                source: "web/.gitignore".into(),
                line: 3,
                pattern: "*.log".into(),
            })
        );
        assert_eq!(
            parse_check_ignore("/r/app", ".gitignore\x001\x00!keep\x00keep\x00")
                .unwrap()
                .source,
            ".gitignore"
        );
        assert_eq!(parse_check_ignore("/r/app", ""), None);
    }

    #[test]
    fn f_27_3_rutas_nul_sin_duplicados_y_con_limite() {
        assert_eq!(
            parse_nul_paths("a\0b\0a\0c\0", 2),
            vec!["a".to_string(), "b".to_string()]
        );
        assert!(parse_nul_paths("", 5).is_empty());
    }
}
