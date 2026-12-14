//! Contexto de repositorio para el chat de IA (F-12.7): git + `gh`.
//!
//! El chat nunca ejecuta acciones: solo lee diffs, ramas y la PR actual para adjuntarlos.

use std::sync::Arc;

use arka_core::assistant::application::ports::{CommitContext, RepoTextSource};
use arka_core::github::application::GitHubGateway;
use arka_core::github::domain::PullRequestDetail;
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;

use crate::git::GitRepoTextSource;

/// `RepoTextSource` completo: delega git en `GitRepoTextSource` y la PR en `gh`.
#[derive(Clone)]
pub struct ChatRepoTextSource {
    git: GitRepoTextSource,
    github: Arc<dyn GitHubGateway>,
}

impl ChatRepoTextSource {
    pub fn new(git: GitRepoTextSource, github: Arc<dyn GitHubGateway>) -> Self {
        Self { git, github }
    }

    /// PR abierta de la rama actual (si existe).
    async fn current_pull_request(&self, repo: &str) -> AppResult<Option<u32>> {
        let branch = self.git.current_branch(repo).await?;
        let prs = self.github.list_pull_requests(repo).await?;
        Ok(prs
            .into_iter()
            .find(|pr| pr.head_ref == branch)
            .map(|pr| pr.number))
    }
}

/// Texto legible y compacto de una PR para el contexto del chat.
pub fn format_pull_request(detail: &PullRequestDetail) -> String {
    let pr = &detail.pull_request;
    let mut out = vec![
        format!("PR #{}: {}", pr.number, pr.title),
        format!("Autor: {}", pr.author),
        format!("Rama: {} → {}", pr.head_ref, pr.base_ref),
    ];
    if !pr.labels.is_empty() {
        out.push(format!("Etiquetas: {}", pr.labels.join(", ")));
    }
    if !detail.body.trim().is_empty() {
        out.push(String::new());
        out.push(detail.body.clone());
    }
    if !detail.commits.is_empty() {
        out.push(String::new());
        out.push("Commits:".into());
        for commit in &detail.commits {
            out.push(format!("- {} {}", commit.oid, commit.message));
        }
    }
    out.push(String::new());
    out.push(format!(
        "Cambios: {} archivo(s), +{} / -{}",
        detail.changed_files, detail.additions, detail.deletions
    ));
    out.join("\n")
}

#[async_trait]
impl RepoTextSource for ChatRepoTextSource {
    async fn staged_diff(&self, repo: &str) -> AppResult<String> {
        self.git.staged_diff(repo).await
    }
    async fn unstaged_diff(&self, repo: &str) -> AppResult<String> {
        self.git.unstaged_diff(repo).await
    }
    async fn working_tree_status(&self, repo: &str) -> AppResult<String> {
        self.git.working_tree_status(repo).await
    }
    async fn commit_patch(&self, repo: &str, hash: &str) -> AppResult<String> {
        self.git.commit_patch(repo, hash).await
    }
    async fn commit_context(&self, repo: &str, hash: &str) -> AppResult<CommitContext> {
        self.git.commit_context(repo, hash).await
    }
    async fn commits_between(&self, repo: &str, base: &str, head: &str) -> AppResult<Vec<String>> {
        self.git.commits_between(repo, base, head).await
    }
    async fn file_content(&self, repo: &str, path: &str) -> AppResult<String> {
        self.git.file_content(repo, path).await
    }
    async fn branch_diff(&self, repo: &str, base: &str, head: &str) -> AppResult<String> {
        self.git.branch_diff(repo, base, head).await
    }
    async fn current_branch(&self, repo: &str) -> AppResult<String> {
        self.git.current_branch(repo).await
    }
    async fn recent_commits(&self, repo: &str) -> AppResult<String> {
        self.git.recent_commits(repo).await
    }
    async fn conflicted_files(&self, repo: &str) -> AppResult<Vec<String>> {
        self.git.conflicted_files(repo).await
    }
    async fn pull_request_text(&self, repo: &str, number: Option<u32>) -> AppResult<String> {
        let number = match number {
            Some(n) => n,
            None => self.current_pull_request(repo).await?.ok_or_else(|| {
                DomainError::new(
                    "gh.pr-not-found",
                    "No hay ninguna PR abierta para la rama actual",
                )
            })?,
        };
        let detail = self.github.pull_request(repo, number).await?;
        Ok(format_pull_request(&detail))
    }
}

#[cfg(test)]
mod tests {
    use arka_core::github::domain::{
        CheckSummary, PullRequest, PullRequestCommit, PullRequestDetail,
    };

    use super::*;

    fn detail() -> PullRequestDetail {
        PullRequestDetail {
            pull_request: PullRequest {
                number: 42,
                title: "Arregla el login".into(),
                author: "monalisa".into(),
                author_avatar: None,
                author_email: None,
                head_ref: "feature/login".into(),
                base_ref: "main".into(),
                is_draft: false,
                url: "https://x/42".into(),
                labels: vec!["bug".into()],
                reviewers: vec![],
                review_decision: None,
                updated_at: "2026-12-05T10:00:00Z".into(),
                checks: CheckSummary::default(),
            },
            body: "Detalle de la PR".into(),
            checks: vec![],
            commits: vec![PullRequestCommit {
                oid: "abc1234".into(),
                message: "feat: login".into(),
                author: "monalisa".into(),
                date: "2026-12-05T09:00:00Z".into(),
            }],
            mergeable: None,
            additions: 10,
            deletions: 2,
            changed_files: 3,
        }
    }

    #[test]
    fn f_12_7_formatea_la_pr_para_adjuntarla_al_chat() {
        let text = format_pull_request(&detail());
        assert!(text.contains("PR #42: Arregla el login"));
        assert!(text.contains("Rama: feature/login → main"));
        assert!(text.contains("Etiquetas: bug"));
        assert!(text.contains("Detalle de la PR"));
        assert!(text.contains("- abc1234 feat: login"));
        assert!(text.contains("Cambios: 3 archivo(s), +10 / -2"));
    }
}
