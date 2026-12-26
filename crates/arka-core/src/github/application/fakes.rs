//! Doble in-memory de los puertos `GitHubReader` y `GitHubWriter` para los tests del núcleo.

use std::sync::Mutex;

use async_trait::async_trait;

use crate::github::application::ports::{GitHubReader, GitHubWriter};
use crate::github::domain::{
    CreateRepositoryOptions, CreatedItem, CreatedRepository, ForgeStatus, Issue, IssueDetail,
    IssueDraft, Notification, PullRequest, PullRequestDetail, PullRequestDraft, RemoteRepository,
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
    pub repositories: Mutex<Vec<RemoteRepository>>,
    pub repositories_failure: Option<DomainError>,
    pub owners: Mutex<Vec<String>>,
    pub owners_failure: Option<DomainError>,
    pub create_repository_failure: Option<DomainError>,
    pub create_repository_calls: Mutex<Vec<CreateRepositoryOptions>>,
    pub notifications: Mutex<Vec<Notification>>,
    pub notifications_failure: Option<DomainError>,
    pub notification_filters: Mutex<Vec<bool>>,
    pub mark_notification_failure: Option<DomainError>,
    pub marked_notifications: Mutex<Vec<String>>,
    pub mark_all_failure: Option<DomainError>,
    pub mark_all_calls: Mutex<u32>,
    pub ssh_key_failure: Option<DomainError>,
    /// F-32.3: `(ruta de la .pub, título)` de cada `gh ssh-key add`.
    pub ssh_keys_added: Mutex<Vec<(String, String)>>,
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
impl GitHubReader for FakeGitHub {
    async fn status(&self) -> AppResult<ForgeStatus> {
        Self::maybe_fail(&self.status_failure)?;
        Ok(self.status.clone())
    }

    async fn list_pull_requests(&self, _repo: &str) -> AppResult<Vec<PullRequest>> {
        Self::maybe_fail(&self.list_failure)?;
        Ok(self.pull_requests.lock().unwrap().clone())
    }

    async fn current_pull_request(&self, _repo: &str) -> AppResult<Option<u32>> {
        let prs = self.pull_requests.lock().unwrap();
        Ok(prs.first().map(|pr| pr.number))
    }

    async fn pull_request(&self, _repo: &str, _number: u32) -> AppResult<PullRequestDetail> {
        self.detail
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| DomainError::new("gh.pr-not-found", "No se encontró la PR"))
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

    async fn list_own_repositories(
        &self,
        owner: Option<&str>,
        _limit: u32,
    ) -> AppResult<Vec<RemoteRepository>> {
        Self::maybe_fail(&self.repositories_failure)?;
        let owner = owner.map(str::to_ascii_lowercase);
        Ok(self
            .repositories
            .lock()
            .unwrap()
            .iter()
            .filter(|r| {
                owner
                    .as_deref()
                    .is_none_or(|owner| r.owner.eq_ignore_ascii_case(owner))
            })
            .cloned()
            .collect())
    }

    async fn list_owners(&self) -> AppResult<Vec<String>> {
        Self::maybe_fail(&self.owners_failure)?;
        Ok(self.owners.lock().unwrap().clone())
    }

    async fn list_notifications(&self, all: bool) -> AppResult<Vec<Notification>> {
        Self::maybe_fail(&self.notifications_failure)?;
        self.notification_filters.lock().unwrap().push(all);
        let list = self.notifications.lock().unwrap();
        Ok(list
            .iter()
            .filter(|notification| all || notification.unread)
            .cloned()
            .collect())
    }
}

#[async_trait]
impl GitHubWriter for FakeGitHub {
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

    async fn create_repository(
        &self,
        options: &CreateRepositoryOptions,
    ) -> AppResult<CreatedRepository> {
        Self::maybe_fail(&self.create_repository_failure)?;
        self.create_repository_calls
            .lock()
            .unwrap()
            .push(options.clone());
        let name_with_owner = options.name_with_owner();
        Ok(CreatedRepository {
            url: format!("https://github.com/{name_with_owner}"),
            name_with_owner,
            pushed: options.push,
        })
    }

    async fn mark_notification_read(&self, id: &str) -> AppResult<()> {
        Self::maybe_fail(&self.mark_notification_failure)?;
        self.marked_notifications
            .lock()
            .unwrap()
            .push(id.to_string());
        for notification in self.notifications.lock().unwrap().iter_mut() {
            if notification.id == id {
                notification.unread = false;
            }
        }
        Ok(())
    }

    async fn mark_all_notifications_read(&self) -> AppResult<()> {
        Self::maybe_fail(&self.mark_all_failure)?;
        *self.mark_all_calls.lock().unwrap() += 1;
        for notification in self.notifications.lock().unwrap().iter_mut() {
            notification.unread = false;
        }
        Ok(())
    }

    async fn add_ssh_key(&self, public_key_path: &str, title: &str) -> AppResult<()> {
        Self::maybe_fail(&self.ssh_key_failure)?;
        self.ssh_keys_added
            .lock()
            .unwrap()
            .push((public_key_path.to_string(), title.to_string()));
        Ok(())
    }
}
