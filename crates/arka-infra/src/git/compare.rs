//! F-30: lecturas de git para comparar dos ramas, tags o commits.
//!
//! Solo ejecuta git y devuelve la salida cruda; el recuento, el estado y el merge base se
//! interpretan en `arka-core` (`version_control::domain::compare`).

use arka_contract::CommitFileDto;
use arka_core::shared::{AppResult, GitRevision, fail};
use arka_core::version_control::application::ports::RefCompareGateway;
use arka_core::version_control::domain::COMPARE_LOG_FORMAT;
use async_trait::async_trait;

use super::parsers::parse_commit_files;
use super::runner::GitRunner;
use crate::git_args;

#[derive(Clone)]
pub struct GitRefCompare {
    git: GitRunner,
}

impl GitRefCompare {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    async fn side_log(
        &self,
        repo: &str,
        range: &str,
        side: &str,
        limit: usize,
    ) -> AppResult<String> {
        self.git
            .exec(
                repo,
                &git_args![
                    "log",
                    "--left-right",
                    side,
                    "--name-only",
                    "-z",
                    "-M",
                    format!("--max-count={limit}"),
                    format!("--format={COMPARE_LOG_FORMAT}"),
                    range,
                    "--"
                ],
            )
            .await
    }
}

#[async_trait]
impl RefCompareGateway for GitRefCompare {
    async fn resolve(&self, repo: &str, reference: &str) -> AppResult<String> {
        let r = GitRevision::parse(
            reference,
            "vc.invalid-ref",
            format!("Referencia no válida: {reference}"),
        )?;
        match self
            .git
            .try_exec(
                repo,
                &git_args![
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    format!("{}^{{commit}}", r.value())
                ],
            )
            .await
        {
            Some(out) if !out.trim().is_empty() => Ok(out.trim().to_string()),
            _ => fail(
                "compare.unknown-ref",
                format!("No existe la rama, tag o commit «{reference}»"),
            ),
        }
    }

    async fn left_right_count(&self, repo: &str, base: &str, compared: &str) -> AppResult<String> {
        let b = GitRevision::parse(
            base,
            "vc.invalid-ref",
            format!("Referencia no válida: {base}"),
        )?;
        let c = GitRevision::parse(
            compared,
            "vc.invalid-ref",
            format!("Referencia no válida: {compared}"),
        )?;
        self.git
            .exec(
                repo,
                &git_args![
                    "rev-list",
                    "--left-right",
                    "--count",
                    format!("{}...{}", b.value(), c.value()),
                    "--"
                ],
            )
            .await
    }

    async fn merge_base(&self, repo: &str, base: &str, compared: &str) -> AppResult<String> {
        let b = GitRevision::parse(
            base,
            "vc.invalid-ref",
            format!("Referencia no válida: {base}"),
        )?;
        let c = GitRevision::parse(
            compared,
            "vc.invalid-ref",
            format!("Referencia no válida: {compared}"),
        )?;
        // Código 1 sin salida = no hay ancestro común.
        Ok(self
            .git
            .try_exec(repo, &git_args!["merge-base", b.value(), c.value()])
            .await
            .unwrap_or_default())
    }

    async fn exclusive_log(
        &self,
        repo: &str,
        base: &str,
        compared: &str,
        limit: usize,
    ) -> AppResult<String> {
        let base = GitRevision::parse(
            base,
            "vc.invalid-ref",
            format!("Referencia no válida: {base}"),
        )?;
        let compared = GitRevision::parse(
            compared,
            "vc.invalid-ref",
            format!("Referencia no válida: {compared}"),
        )?;
        let range = format!("{}...{}", base.value(), compared.value());
        // Un límite por lado: con un único `--max-count` un lado muy largo taparía al otro.
        let (right, left) = tokio::join!(
            self.side_log(repo, &range, "--right-only", limit),
            self.side_log(repo, &range, "--left-only", limit)
        );
        Ok(format!("{}{}", right?, left?))
    }

    async fn changed_files(
        &self,
        repo: &str,
        from: &str,
        to: &str,
    ) -> AppResult<Vec<CommitFileDto>> {
        let f = GitRevision::parse(
            from,
            "vc.invalid-ref",
            format!("Referencia no válida: {from}"),
        )?;
        let t = GitRevision::parse(to, "vc.invalid-ref", format!("Referencia no válida: {to}"))?;
        let ns_args = git_args![
            "diff",
            "--name-status",
            "-z",
            "-M",
            f.value(),
            t.value(),
            "--"
        ];
        let num_args = git_args!["diff", "--numstat", "-z", "-M", f.value(), t.value(), "--"];
        let (ns, num) = tokio::join!(
            self.git.exec(repo, &ns_args),
            self.git.exec(repo, &num_args)
        );
        Ok(parse_commit_files(&ns?, &num?))
    }

    async fn changed_paths(&self, repo: &str, from: &str, to: &str) -> AppResult<Vec<String>> {
        let f = GitRevision::parse(
            from,
            "vc.invalid-ref",
            format!("Referencia no válida: {from}"),
        )?;
        let t = GitRevision::parse(to, "vc.invalid-ref", format!("Referencia no válida: {to}"))?;
        let out = self
            .git
            .exec(
                repo,
                &git_args!["diff", "--name-only", "-z", f.value(), t.value(), "--"],
            )
            .await?;
        Ok(out
            .split('\0')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect())
    }

    async fn file_diff(&self, repo: &str, from: &str, to: &str, path: &str) -> AppResult<String> {
        let f = GitRevision::parse(
            from,
            "vc.invalid-ref",
            format!("Referencia no válida: {from}"),
        )?;
        let t = GitRevision::parse(to, "vc.invalid-ref", format!("Referencia no válida: {to}"))?;
        self.git
            .exec(
                repo,
                &git_args!["diff", "-M", f.value(), t.value(), "--", path],
            )
            .await
    }
}
