//! Doble in-memory del puerto `GitHubGateway` para los tests del núcleo.

use std::sync::Mutex;

use async_trait::async_trait;

use crate::github::application::ports::GitHubGateway;
use crate::github::domain::{
    CreatedItem, ForgeStatus, Issue, IssueDetail, IssueDraft, PullRequest, PullRequestDetail,
    PullRequestDraft,
};
use crate::shared::{AppResult, DomainError, fail};

#[derive(Default)]
pub struct FakeGitHub {
    pub status: ForgeStatus,
    pub status_failure: Option<DomainError>,
    pub pull_requests: Mutex<Vec<PullRequest>>,
    pub list_failure: Option<DomainError>,
    pub detail: Mutex<Option<PullRequestDetail>>,
    pub issues: Mutex<Vec<Issue>>,
    pub issues_failure: Option<DomainError>,
    pub issue_detail: Mutex<Option<IssueDetail>>,
    pub issue_detail_failure: Option<DomainError>,
    pub create_pr_failure: Option<DomainError>,
    pub create_pr_calls: Mutex<Vec<(String, PullRequestDraft)>>,
    pub checkout_failure: Option<DomainError>,
    pub checkouts: Mutex<Vec<(String, u32)>>,
    pub issue_calls: Mutex<Vec<(String, IssueDraft)>>,
    pub issue_branch_failure: Option<DomainError>,
    pub issue_branch_calls: Mutex<Vec<(String, u32, String, String)>>,
}

impl FakeGitHub {
    /// Estado listo para usar con un usuario visible.
    pub fn ready() -> Self {
        Self {
            status: ForgeStatus {
                installed: true,
                authenticated: true,
                version: Some("2.60.1".into()),
                user: Some("monalisa".into()),
                host: Some("github.com".into()),
                detail: None,
            },
            ..Self::default()
        }
    }

    fn maybe_fail(failure: &Option<DomainError>) -> AppResult<()> {
        match failure {
            Some(e) => fail(&e.code, e.message.clone()),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl GitHubGateway for FakeGitHub {
    async fn status(&self) -> AppResult<ForgeStatus> {
        Self::maybe_fail(&self.status_failure)?;
        Ok(self.status.clone())
    }

    async fn list_pull_requests(&self, _repo: &str) -> AppResult<Vec<PullRequest>> {
        Self::maybe_fail(&self.list_failure)?;
        Ok(self.pull_requests.lock().unwrap().clone())
    }

    async fn pull_request(&self, _repo: &str, _number: u32) -> AppResult<PullRequestDetail> {
        self.detail
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| DomainError::new("gh.pr-not-found", "No se encontró la PR"))
    }

    async fn create_pull_request(
        &self,
        repo: &str,
        draft: &PullRequestDraft,
    ) -> AppResult<CreatedItem> {
        Self::maybe_fail(&self.create_pr_failure)?;
        self.create_pr_calls
            .lock()
            .unwrap()
            .push((repo.to_string(), draft.clone()));
        Ok(CreatedItem {
            number: 1,
            url: "https://github.com/o/r/pull/1".into(),
        })
    }

    async fn checkout_pull_request(&self, repo: &str, number: u32) -> AppResult<()> {
        Self::maybe_fail(&self.checkout_failure)?;
        self.checkouts
            .lock()
            .unwrap()
            .push((repo.to_string(), number));
        Ok(())
    }

    async fn list_issues(&self, _repo: &str) -> AppResult<Vec<Issue>> {
        Self::maybe_fail(&self.issues_failure)?;
        Ok(self.issues.lock().unwrap().clone())
    }

    async fn issue(&self, _repo: &str, _number: u32) -> AppResult<IssueDetail> {
        Self::maybe_fail(&self.issue_detail_failure)?;
        self.issue_detail
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| DomainError::new("gh.issue-not-found", "No se encontró la issue"))
    }

    async fn create_issue(&self, repo: &str, draft: &IssueDraft) -> AppResult<CreatedItem> {
        self.issue_calls
            .lock()
            .unwrap()
            .push((repo.to_string(), draft.clone()));
        Ok(CreatedItem {
            number: 1,
            url: "https://github.com/o/r/issues/1".into(),
        })
    }

    async fn create_issue_branch(
        &self,
        repo: &str,
        number: u32,
        branch: &str,
        base: &str,
    ) -> AppResult<()> {
        Self::maybe_fail(&self.issue_branch_failure)?;
        self.issue_branch_calls.lock().unwrap().push((
            repo.to_string(),
            number,
            branch.to_string(),
            base.to_string(),
        ));
        Ok(())
    }
}
