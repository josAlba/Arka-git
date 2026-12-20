//! F-07: lectura de las tres versiones de un archivo en conflicto, escritura del resultado y
//! `git add` para marcarlo resuelto.

use std::path::Path;

use arka_core::assistant::application::ports::{ConflictContext, ConflictContextSource};
use arka_core::shared::{AppResult, DomainError, RepoRelativePath, fail};
use arka_core::version_control::application::ports::{ConflictGateway, ConflictVersions};
use arka_core::version_control::domain::ConflictFile;
use async_trait::async_trait;

use super::runner::GitRunner;
use crate::git_args;

#[derive(Clone)]
pub struct GitConflict {
    git: GitRunner,
}

impl GitConflict {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    fn path_in(repo: &str, path: &str) -> String {
        Path::new(repo).join(path).to_string_lossy().into_owned()
    }

    async fn show(&self, repo: &str, stage: u8, path: &str) -> Option<String> {
        let spec = format!(":{stage}:{path}");
        self.git
            .try_exec(repo, &git_args!["show", spec, "--"])
            .await
    }

    async fn branch_name(&self, repo: &str) -> String {
        self.git
            .try_exec(repo, &git_args!["branch", "--show-current"])
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "HEAD".into())
    }

    async fn other_label(&self, repo: &str) -> String {
        for rev in ["MERGE_HEAD", "REBASE_HEAD", "CHERRY_PICK_HEAD"] {
            if let Some(name) = self
                .git
                .try_exec(
                    repo,
                    &git_args!["name-rev", "--name-only", "--no-undefined", rev],
                )
                .await
            {
                let name = name.trim();
                if !name.is_empty() && name != "undefined" {
                    return name.to_string();
                }
            }
        }
        "theirs".into()
    }

    async fn commit_messages(&self, repo: &str, path: &str) -> Vec<String> {
        let merged = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "log",
                    "--merge",
                    "--format=%s",
                    "--max-count=20",
                    "--",
                    path
                ],
            )
            .await
            .unwrap_or_default();
        let source = if merged.trim().is_empty() {
            self.git
                .try_exec(
                    repo,
                    &git_args!["log", "--format=%s", "--max-count=5", "--", path],
                )
                .await
                .unwrap_or_default()
        } else {
            merged
        };
        source
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    }
}

fn io_error(action: &str, path: &str, e: std::io::Error) -> DomainError {
    DomainError::new("conflict.io", format!("No se pudo {action} «{path}»: {e}"))
}

#[async_trait]
impl ConflictGateway for GitConflict {
    async fn read(&self, repo: &str, path: &str) -> AppResult<String> {
        let full = Self::path_in(repo, path);
        tokio::fs::read_to_string(&full)
            .await
            .map_err(|e| io_error("leer", path, e))
    }

    async fn write(&self, repo: &str, path: &str, content: &str) -> AppResult<()> {
        let full = Self::path_in(repo, path);
        tokio::fs::write(&full, content)
            .await
            .map_err(|e| io_error("escribir", path, e))
    }

    async fn versions(&self, repo: &str, path: &str) -> AppResult<ConflictVersions> {
        RepoRelativePath::parse(
            path,
            "vc.invalid-ref",
            format!("Referencia no válida: {path}"),
        )?;
        let base = self.show(repo, 1, path).await;
        let ours = self.show(repo, 2, path).await.unwrap_or_default();
        let theirs = self.show(repo, 3, path).await.unwrap_or_default();
        Ok(ConflictVersions {
            base,
            ours,
            theirs,
            ours_label: self.branch_name(repo).await,
            theirs_label: self.other_label(repo).await,
            commit_messages: self.commit_messages(repo, path).await,
        })
    }

    async fn stage(&self, repo: &str, path: &str) -> AppResult<()> {
        self.git
            // A1 (#412): ruta literal; `--` no desactiva la magia de pathspec (`[x]` casaría `x`).
            .exec(repo, &git_args!["--literal-pathspecs", "add", "--", path])
            .await
            .map(drop)
    }

    async fn result_diff(&self, repo: &str, path: &str) -> AppResult<String> {
        RepoRelativePath::parse(
            path,
            "vc.invalid-ref",
            format!("Referencia no válida: {path}"),
        )?;
        self.git
            .exec(repo, &git_args!["diff", "--no-color", "HEAD", "--", path])
            .await
    }
}

#[async_trait]
impl ConflictContextSource for GitConflict {
    async fn context(
        &self,
        repo: &str,
        path: &str,
        block: Option<u32>,
    ) -> AppResult<ConflictContext> {
        let versions = self.versions(repo, path).await?;
        let Some(block) = block else {
            return Ok(ConflictContext {
                path: path.to_string(),
                ours: versions.ours,
                theirs: versions.theirs,
                base: versions.base,
                ours_label: versions.ours_label,
                theirs_label: versions.theirs_label,
                commit_messages: versions.commit_messages,
            });
        };
        let raw = self.read(repo, path).await?;
        let file = ConflictFile::parse(&raw);
        let Some(found) = file.block(block as usize) else {
            return fail(
                "conflict.unknown-block",
                format!("El bloque {block} no existe en «{path}»."),
            );
        };
        Ok(ConflictContext {
            path: path.to_string(),
            ours: found.ours().to_string(),
            theirs: found.theirs().to_string(),
            base: found.base().map(str::to_string),
            ours_label: found.ours_label().to_string(),
            theirs_label: found.theirs_label().to_string(),
            commit_messages: versions.commit_messages,
        })
    }

    async fn conflicted_files(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args!["diff", "--name-only", "--diff-filter=U", "-z"],
            )
            .await?;
        let mut files: Vec<String> = Vec::new();
        for path in out.split('\0').map(str::trim).filter(|p| !p.is_empty()) {
            if !files.iter().any(|x| x == path) {
                files.push(path.to_string());
            }
        }
        Ok(files)
    }
}
