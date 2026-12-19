//! F-33: lecturas de git propias de la revisión de código.
//! F-41: diff y mensajes de un commit, y `git apply` de diffs sugeridos (por stdin).
//!
//! Solo ejecuta git con argumentos en array; los blobs y los hallazgos se interpretan en `arka-core`
//! (`review::domain`).

use arka_core::review::application::{ReviewGitReader, SuggestedPatchGateway};
use arka_core::shared::{AppResult, GitRevision};
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner, check};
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
        let f = GitRevision::parse(
            from,
            "vc.invalid-ref",
            format!("Referencia no válida: {from}"),
        )?;
        let t = GitRevision::parse(to, "vc.invalid-ref", format!("Referencia no válida: {to}"))?;
        self.git
            .exec(
                repo,
                &git_args![
                    "diff",
                    "--raw",
                    "-z",
                    "--no-abbrev",
                    "-M",
                    f.value(),
                    t.value(),
                    "--"
                ],
            )
            .await
    }

    async fn full_diff(&self, repo: &str, from: &str, to: &str) -> AppResult<String> {
        let f = GitRevision::parse(
            from,
            "vc.invalid-ref",
            format!("Referencia no válida: {from}"),
        )?;
        let t = GitRevision::parse(to, "vc.invalid-ref", format!("Referencia no válida: {to}"))?;
        self.git
            .exec(repo, &git_args!["diff", "-M", f.value(), t.value(), "--"])
            .await
    }

    async fn commit_diff(&self, repo: &str, hash: &str) -> AppResult<String> {
        let h = GitRevision::parse(
            hash,
            "vc.invalid-ref",
            format!("Referencia no válida: {hash}"),
        )?;
        self.git
            .exec(
                repo,
                &git_args!["show", "--format=", "--no-color", "-M", h.value(), "--"],
            )
            .await
    }

    async fn commit_messages(
        &self,
        repo: &str,
        from: Option<&str>,
        to: &str,
    ) -> AppResult<Vec<String>> {
        let t = GitRevision::parse(to, "vc.invalid-ref", format!("Referencia no válida: {to}"))?;
        let range = match from {
            Some(f) => {
                let f =
                    GitRevision::parse(f, "vc.invalid-ref", format!("Referencia no válida: {f}"))?;
                format!("{}..{}", f.value(), t.value())
            }
            None => t.value().to_string(),
        };
        let limit = if from.is_some() { "200" } else { "1" };
        let out = self
            .git
            .exec(
                repo,
                &git_args!["log", "--format=%B%x00", "-n", limit, range, "--"],
            )
            .await?;
        Ok(out
            .split('\0')
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string)
            .collect())
    }
}

/// Argumentos de `git apply` (tolerante con los recuentos de líneas que dan los modelos).
fn apply_args(check_only: bool) -> Vec<String> {
    let mut args = git_args!["apply", "--recount", "--whitespace=nowarn"];
    if check_only {
        args.push("--check".into());
    }
    args.push("-".into());
    args
}

#[async_trait]
impl SuggestedPatchGateway for GitReview {
    async fn check(&self, repo: &str, patch: &str) -> AppResult<Option<String>> {
        let out = self
            .git
            .run_raw(
                Some(repo),
                &apply_args(true),
                &GitOptions {
                    input: Some(patch.to_string()),
                    ..Default::default()
                },
            )
            .await;
        if out.code == 0 && out.interrupted.is_none() {
            return Ok(None);
        }
        if out.interrupted.is_some() {
            return check(out, &[0]).map(|_| None);
        }
        let reason = if out.stderr.trim().is_empty() {
            out.stdout
        } else {
            out.stderr
        };
        Ok(Some(reason.trim().to_string()))
    }

    async fn apply(&self, repo: &str, patch: &str) -> AppResult<()> {
        self.git
            .exec_with(
                Some(repo),
                &apply_args(false),
                &GitOptions {
                    input: Some(patch.to_string()),
                    ..Default::default()
                },
            )
            .await
            .map(|_| ())
    }
}
