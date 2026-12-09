//! F-33: lecturas de git propias de la revisión de código.
//!
//! Solo ejecuta git con argumentos en array; los blobs y los hallazgos se interpretan en `arka-core`
//! (`review::domain`).

use arka_core::review::application::ReviewGitReader;
use arka_core::shared::AppResult;
use async_trait::async_trait;

use super::runner::GitRunner;
use super::version_control::safe_ref;
use crate::git_args;

#[derive(Clone)]
pub struct GitReview {
    git: GitRunner,
}

impl GitReview {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

#[async_trait]
impl ReviewGitReader for GitReview {
    async fn raw_diff(&self, repo: &str, from: &str, to: &str) -> AppResult<String> {
        let (f, t) = (safe_ref(from)?, safe_ref(to)?);
        self.git
            .exec(
                repo,
                &git_args!["diff", "--raw", "-z", "--no-abbrev", "-M", f, t, "--"],
            )
            .await
    }

    async fn full_diff(&self, repo: &str, from: &str, to: &str) -> AppResult<String> {
        let (f, t) = (safe_ref(from)?, safe_ref(to)?);
        self.git
            .exec(repo, &git_args!["diff", "-M", f, t, "--"])
            .await
    }
}
