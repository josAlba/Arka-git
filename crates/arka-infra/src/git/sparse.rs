//! F-40: `git sparse-checkout` en cono, filtro de clonado parcial y cambios sin commit.

use arka_core::shared::AppResult;
use arka_core::version_control::application::ports::SparseGateway;
use arka_core::version_control::domain::{
    SparseState, parse_partial_filter, parse_sparse_list, parse_status_z_paths,
};
use async_trait::async_trait;

use super::runner::GitRunner;
use crate::git_args;

#[derive(Clone)]
pub struct GitSparseCheckout {
    git: GitRunner,
}

impl GitSparseCheckout {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    /// Valor booleano de configuración (`None` si no está definido).
    async fn config_bool(&self, repo: &str, key: &str) -> Option<bool> {
        self.git
            .try_exec(repo, &git_args!["config", "--type=bool", "--get", key])
            .await
            .map(|out| out.trim() == "true")
    }
}

#[async_trait]
impl SparseGateway for GitSparseCheckout {
    async fn state(&self, repo: &str) -> AppResult<SparseState> {
        // Comprueba que es un repositorio (si no, el error de git llega a la UI).
        self.git
            .exec(repo, &git_args!["rev-parse", "--git-dir"])
            .await?;
        let sparse = self
            .config_bool(repo, "core.sparseCheckout")
            .await
            .unwrap_or(false);
        let cone = sparse
            && self
                .config_bool(repo, "core.sparseCheckoutCone")
                .await
                .unwrap_or(false);
        let partial = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "config",
                    "--get-regexp",
                    r"^remote\..*\.partialclonefilter$"
                ],
            )
            .await
            .and_then(|out| parse_partial_filter(&out));
        let paths = if cone {
            self.git
                .exec(repo, &git_args!["sparse-checkout", "list"])
                .await
                .map(|out| parse_sparse_list(&out))?
        } else {
            Vec::new()
        };
        Ok(SparseState {
            sparse,
            cone,
            partial,
            paths,
        })
    }

    async fn top_level_dirs(&self, repo: &str) -> AppResult<Vec<String>> {
        // Sin commits no hay HEAD: no hay carpetas que mostrar.
        let Some(out) = self
            .git
            .try_exec(
                repo,
                &git_args!["ls-tree", "-d", "--name-only", "-z", "HEAD"],
            )
            .await
        else {
            return Ok(Vec::new());
        };
        Ok(out
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect())
    }

    async fn dirty_paths(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args!["status", "--porcelain=v1", "-z", "--untracked-files=all"],
            )
            .await?;
        Ok(parse_status_z_paths(&out))
    }

    async fn set(&self, repo: &str, dirs: &[String]) -> AppResult<()> {
        let mut args = git_args!["sparse-checkout", "set", "--cone", "--"];
        args.extend(dirs.iter().cloned());
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn add(&self, repo: &str, dirs: &[String]) -> AppResult<()> {
        let mut args = git_args!["sparse-checkout", "add", "--end-of-options"];
        args.extend(dirs.iter().cloned());
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn disable(&self, repo: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["sparse-checkout", "disable"])
            .await
            .map(drop)
    }
}
