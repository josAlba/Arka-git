//! Dominio de GitHub (F-13): estado de `gh`, PRs, issues y validaciones puras.

pub mod issue;
pub mod notification;
pub mod pull_request;
pub mod repository;
pub mod status;

pub use issue::{Issue, IssueBranchDraft, IssueDetail, IssueDraft, validate_issue_number};
pub use notification::{Notification, unread_count, validate_notification_id};
pub use pull_request::{
    CheckSummary, CreatedItem, PullRequest, PullRequestCheck, PullRequestCommit, PullRequestDetail,
    PullRequestDraft, validate_pull_request_number,
};
pub use repository::{
    CreateRepositoryOptions, CreatedRepository, RemoteRepository, RepositoryVisibility,
    repository_name_ok, repository_owner_ok,
};
pub use status::ForgeStatus;
