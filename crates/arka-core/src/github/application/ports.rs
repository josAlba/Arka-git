//! Puerto `GitHubGateway`: toda la integración con GitHub queda detrás de `gh` (ADR-0005).

use async_trait::async_trait;

use crate::github::domain::{
    CreatedItem, ForgeStatus, Issue, IssueDetail, IssueDraft, PullRequest, PullRequestDetail,
    PullRequestDraft,
};
use crate::shared::AppResult;

#[async_trait]
pub trait GitHubGateway: Send + Sync {
    /// F-13.1: instalación, versión y sesión activa.
    async fn status(&self) -> AppResult<ForgeStatus>;
    /// F-13.2: PRs abiertas del repositorio.
    async fn list_pull_requests(&self, repo: &str) -> AppResult<Vec<PullRequest>>;
    /// F-13.2: detalle con cuerpo, checks y commits.
    async fn pull_request(&self, repo: &str, number: u32) -> AppResult<PullRequestDetail>;
    /// F-13.3: `gh pr create`.
    async fn create_pull_request(
        &self,
        repo: &str,
        draft: &PullRequestDraft,
    ) -> AppResult<CreatedItem>;
    /// F-13.4: `gh pr checkout <n>`.
    async fn checkout_pull_request(&self, repo: &str, number: u32) -> AppResult<()>;
    /// F-13.5: issues abiertas.
    async fn list_issues(&self, repo: &str) -> AppResult<Vec<Issue>>;
    /// F-13.5: detalle con cuerpo Markdown.
    async fn issue(&self, repo: &str, number: u32) -> AppResult<IssueDetail>;
    /// F-13.5: `gh issue create`.
    async fn create_issue(&self, repo: &str, draft: &IssueDraft) -> AppResult<CreatedItem>;
    /// F-13.5: `gh issue develop` con reserva a `git switch -c`.
    async fn create_issue_branch(
        &self,
        repo: &str,
        number: u32,
        branch: &str,
        base: &str,
    ) -> AppResult<()>;
}
