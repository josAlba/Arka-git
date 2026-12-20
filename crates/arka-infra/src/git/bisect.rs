//! F-35: adaptador de `git bisect`. El estado lo guarda git en `.git/BISECT_*`, así que un bisect
//! a medias sobrevive a cerrar Arka; aquí solo se ejecuta git y se devuelven salidas crudas.

use arka_contract::BisectVerdictDto;
use arka_core::shared::{AppResult, GitRevision, fail};
use arka_core::version_control::application::ports::BisectGateway;
use arka_core::version_control::domain::BISECT_LOG_FORMAT;
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner};
use super::version_control::absolute_git_dir;
use crate::git_args;

#[derive(Clone)]
pub struct GitBisect {
    git: GitRunner,
}

impl GitBisect {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    async fn bisecting(&self, repo: &str) -> bool {
        match absolute_git_dir(&self.git, repo).await {
            Some(dir) => tokio::fs::try_exists(dir.join("BISECT_START"))
                .await
                .unwrap_or(false),
            None => false,
        }
    }
}

#[async_trait]
impl BisectGateway for GitBisect {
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
                "bisect.unknown-ref",
                format!("No existe la rama, tag o commit «{reference}»"),
            ),
        }
    }

    async fn is_ancestor(&self, repo: &str, ancestor: &str, descendant: &str) -> AppResult<bool> {
        let a = GitRevision::parse(
            ancestor,
            "vc.invalid-ref",
            format!("Referencia no válida: {ancestor}"),
        )?;
        let d = GitRevision::parse(
            descendant,
            "vc.invalid-ref",
            format!("Referencia no válida: {descendant}"),
        )?;
        Ok(self
            .git
            .try_exec(
                repo,
                &git_args!["merge-base", "--is-ancestor", a.value(), d.value()],
            )
            .await
            .is_some())
    }

    async fn count_range(&self, repo: &str, good: &str, bad: &str) -> AppResult<u32> {
        let g = GitRevision::parse(
            good,
            "vc.invalid-ref",
            format!("Referencia no válida: {good}"),
        )?;
        let b = GitRevision::parse(
            bad,
            "vc.invalid-ref",
            format!("Referencia no válida: {bad}"),
        )?;
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "rev-list",
                    "--count",
                    format!("{}..{}", g.value(), b.value()),
                    "--"
                ],
            )
            .await?;
        Ok(out.trim().parse().unwrap_or(0))
    }

    async fn log(&self, repo: &str) -> AppResult<Option<String>> {
        if !self.bisecting(repo).await {
            return Ok(None);
        }
        Ok(Some(
            self.git
                .try_exec(repo, &git_args!["bisect", "log"])
                .await
                .unwrap_or_default(),
        ))
    }

    async fn original_head(&self, repo: &str) -> AppResult<Option<String>> {
        let Some(dir) = absolute_git_dir(&self.git, repo).await else {
            return Ok(None);
        };
        Ok(tokio::fs::read_to_string(dir.join("BISECT_START"))
            .await
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()))
    }

    async fn describe(&self, repo: &str, rev: &str) -> AppResult<String> {
        let r = GitRevision::parse(
            rev,
            "vc.invalid-ref",
            format!("Referencia no válida: {rev}"),
        )?;
        Ok(self
            .git
            .try_exec(
                repo,
                &git_args![
                    "log",
                    "-1",
                    format!("--format={BISECT_LOG_FORMAT}"),
                    r.value(),
                    "--"
                ],
            )
            .await
            .unwrap_or_default())
    }

    async fn range(&self, repo: &str, bad: &str, good: &[String]) -> AppResult<String> {
        let bad = GitRevision::parse(
            bad,
            "vc.invalid-ref",
            format!("Referencia no válida: {bad}"),
        )?;
        let mut args = git_args![
            "log",
            format!("--format={BISECT_LOG_FORMAT}"),
            bad.value(),
            "--not"
        ];
        for g in good {
            let g = GitRevision::parse(g, "vc.invalid-ref", format!("Referencia no válida: {g}"))?;
            args.push(g.into_inner());
        }
        args.push("--".into());
        self.git.exec(repo, &args).await
    }

    async fn start(&self, repo: &str, bad: &str, good: &str) -> AppResult<()> {
        let b = GitRevision::parse(
            bad,
            "vc.invalid-ref",
            format!("Referencia no válida: {bad}"),
        )?;
        let g = GitRevision::parse(
            good,
            "vc.invalid-ref",
            format!("Referencia no válida: {good}"),
        )?;
        self.git
            .exec(
                repo,
                &git_args!["bisect", "start", b.value(), g.value(), "--"],
            )
            .await
            .map(drop)
    }

    async fn mark(&self, repo: &str, verdict: BisectVerdictDto) -> AppResult<()> {
        let term = match verdict {
            BisectVerdictDto::Good => "good",
            BisectVerdictDto::Bad => "bad",
            BisectVerdictDto::Skip => "skip",
        };
        // Código 2: solo quedan commits saltados (git lista los posibles culpables en el log).
        let opts = GitOptions {
            ok_codes: Some(vec![0, 2]),
            ..Default::default()
        };
        self.git
            .exec_with(Some(repo), &git_args!["bisect", term], &opts)
            .await
            .map(drop)
    }

    async fn reset(&self, repo: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["bisect", "reset"])
            .await
            .map(drop)
    }
}
