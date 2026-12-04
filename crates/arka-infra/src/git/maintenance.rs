//! Adaptador de `RepositoryMaintenance` (F-17.1) sobre `git count-objects` y `git gc`.

use arka_core::shared::{AppResult, Progress};
use arka_core::version_control::application::ports::{CancelToken, RepositoryMaintenance};
use arka_core::version_control::domain::RepositorySize;
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner};
use crate::git_args;

/// Argumentos de `git gc` (siempre en array, nunca a través de un shell).
pub(crate) fn gc_args(aggressive: bool) -> Vec<String> {
    let mut args = git_args!["gc", "--prune=now"];
    if aggressive {
        args.push("--aggressive".into());
    }
    args
}

#[derive(Clone)]
pub struct GitRepositoryMaintenance {
    git: GitRunner,
}

impl GitRepositoryMaintenance {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

#[async_trait]
impl RepositoryMaintenance for GitRepositoryMaintenance {
    async fn size(&self, repo: &str) -> AppResult<RepositorySize> {
        let out = self
            .git
            .exec(repo, &git_args!["count-objects", "-v"])
            .await?;
        RepositorySize::parse(&out)
    }

    async fn optimize(
        &self,
        repo: &str,
        aggressive: bool,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        if let Some(p) = &progress {
            p("Analizando objetos sueltos…".into());
        }
        let opts = GitOptions {
            progress: progress.clone(),
            cancel,
            ..Default::default()
        };
        let result = self
            .git
            .exec_with(Some(repo), &gc_args(aggressive), &opts)
            .await;
        if result.is_ok()
            && let Some(p) = &progress
        {
            p("Objetos empaquetados".into());
        }
        result.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_17_1_los_argumentos_de_gc_van_en_array() {
        assert_eq!(gc_args(false), vec!["gc", "--prune=now"]);
        assert_eq!(gc_args(true), vec!["gc", "--prune=now", "--aggressive"]);
    }
}
