//! Dominio de GitHub (F-13): estado de `gh`, PRs, issues y validaciones puras.

pub mod issue;
pub mod pull_request;
pub mod status;

pub use issue::{Issue, IssueBranchDraft, IssueDetail, IssueDraft, validate_issue_number};
pub use pull_request::{
    CheckSummary, CreatedItem, PullRequest, PullRequestCheck, PullRequestCommit, PullRequestDetail,
    PullRequestDraft, validate_pull_request_number,
};
pub use status::ForgeStatus;
