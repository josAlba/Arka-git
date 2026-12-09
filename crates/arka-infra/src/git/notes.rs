//! F-38.2–F-38.5: notas de commit con la CLI de git (`refs/notes/commits`, explícito con `--ref`).
//!
//! Solo ejecuta git (args en array, texto de la nota por stdin) y devuelve la salida cruda; el
//! dominio la interpreta (`version_control::domain::notes`).

use arka_core::shared::{AppResult, Progress};
use arka_core::version_control::application::ports::NotesGateway;
use arka_core::version_control::domain::{NOTES_LOG_FORMAT, NOTES_PUSH_REFSPEC, NOTES_REF};
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner, check};
use super::version_control::safe_ref;
use crate::git_args;

#[derive(Clone)]
pub struct GitNotes {
    git: GitRunner,
}

impl GitNotes {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    fn notes_args(sub: &[&str]) -> Vec<String> {
        let mut args = git_args!["notes", format!("--ref={NOTES_REF}")];
        args.extend(sub.iter().map(|s| s.to_string()));
        args
    }

    async fn has_notes_ref(&self, repo: &str) -> bool {
        self.git
            .try_exec(
                repo,
                &git_args!["rev-parse", "--verify", "--quiet", NOTES_REF],
            )
            .await
            .is_some_and(|o| !o.trim().is_empty())
    }
}

#[async_trait]
impl NotesGateway for GitNotes {
    async fn show(&self, repo: &str, hash: &str) -> AppResult<String> {
        let hash = safe_ref(hash)?;
        if !self.has_notes_ref(repo).await {
            return Ok(String::new());
        }
        let out = self
            .git
            .run_raw(
                Some(repo),
                &Self::notes_args(&["show", hash]),
                &GitOptions::default(),
            )
            .await;
        // Código 1 con «no note found» = el commit no tiene nota.
        if out.code != 0 && out.stderr.to_lowercase().contains("no note found") {
            return Ok(String::new());
        }
        check(out, &[0])
    }

    async fn set(&self, repo: &str, hash: &str, text: &str) -> AppResult<()> {
        let hash = safe_ref(hash)?;
        self.git
            .exec_with(
                Some(repo),
                &Self::notes_args(&["add", "-f", "-F", "-", hash]),
                &GitOptions {
                    input: Some(text.to_string()),
                    ..Default::default()
                },
            )
            .await
            .map(|_| ())
    }

    async fn remove(&self, repo: &str, hash: &str) -> AppResult<()> {
        let hash = safe_ref(hash)?;
        self.git
            .exec(
                repo,
                &Self::notes_args(&["remove", "--ignore-missing", hash]),
            )
            .await
            .map(|_| ())
    }

    async fn list(&self, repo: &str) -> AppResult<String> {
        if !self.has_notes_ref(repo).await {
            return Ok(String::new());
        }
        self.git.exec(repo, &Self::notes_args(&["list"])).await
    }

    async fn log(&self, repo: &str, hashes: &[String]) -> AppResult<String> {
        let mut input = String::new();
        for h in hashes {
            input.push_str(safe_ref(h)?);
            input.push('\n');
        }
        self.git
            .exec_with(
                Some(repo),
                &git_args![
                    "log",
                    "--no-walk=unsorted",
                    format!("--notes={NOTES_REF}"),
                    format!("--format={NOTES_LOG_FORMAT}"),
                    "--stdin"
                ],
                &GitOptions {
                    input: Some(input),
                    ..Default::default()
                },
            )
            .await
    }

    async fn push(&self, repo: &str, remote: &str, progress: Option<Progress>) -> AppResult<()> {
        let remote = safe_ref(remote)?;
        self.git
            .exec_with(
                Some(repo),
                &git_args!["push", "--progress", remote, NOTES_PUSH_REFSPEC],
                &GitOptions::with_progress(progress),
            )
            .await
            .map(|_| ())
    }
}
