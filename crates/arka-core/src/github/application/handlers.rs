//! Casos de uso de GitHub (un handler por mensaje, constitución IV).

use std::sync::Arc;

use arka_contract::{
    GhCheckoutPullRequest, GhCreateIssue, GhCreateIssueBranch, GhCreatePullRequest, GhCreatedDto,
    GhIssue, GhIssues, GhPullRequest, GhPullRequests, GhStatus, GhStatusDto, IssueDetailDto,
    IssueDto, PullRequestCheckDto, PullRequestChecksDto, PullRequestCommitDto,
    PullRequestDetailDto, PullRequestDto,
};
use async_trait::async_trait;

use super::ports::GitHubGateway;
use crate::github::domain::{
    CreatedItem, ForgeStatus, Issue, IssueBranchDraft, IssueDetail, IssueDraft, PullRequest,
    PullRequestDetail, PullRequestDraft, validate_issue_number, validate_pull_request_number,
};
use crate::shared::{AppResult, Ctx, Handler, fail};

fn repo_path(repo: &str) -> AppResult<&str> {
    let repo = repo.trim();
    if repo.is_empty() {
        return fail("gh.repo-required", "Abre un repositorio para usar GitHub");
    }
    Ok(repo)
}

impl From<ForgeStatus> for GhStatusDto {
    fn from(s: ForgeStatus) -> Self {
        Self {
            installed: s.installed,
            authenticated: s.authenticated,
            version: s.version,
            user: s.user,
            host: s.host,
            detail: s.detail,
        }
    }
}

impl From<PullRequest> for PullRequestDto {
    fn from(p: PullRequest) -> Self {
        Self {
            number: p.number,
            title: p.title,
            author: p.author,
            head_ref: p.head_ref,
            base_ref: p.base_ref,
            is_draft: p.is_draft,
            url: p.url,
            labels: p.labels,
            reviewers: p.reviewers,
            review_decision: p.review_decision,
            updated_at: p.updated_at,
            checks: PullRequestChecksDto {
                state: p.checks.state,
                total: p.checks.total,
                passed: p.checks.passed,
                failed: p.checks.failed,
                pending: p.checks.pending,
            },
        }
    }
}

impl From<PullRequestDetail> for PullRequestDetailDto {
    fn from(d: PullRequestDetail) -> Self {
        Self {
            pull_request: d.pull_request.into(),
            body: d.body,
            checks: d
                .checks
                .into_iter()
                .map(|c| PullRequestCheckDto {
                    name: c.name,
                    state: c.state,
                    url: c.url,
                    description: c.description,
                })
                .collect(),
            commits: d
                .commits
                .into_iter()
                .map(|c| PullRequestCommitDto {
                    oid: c.oid,
                    message: c.message,
                    author: c.author,
                    date: c.date,
                })
                .collect(),
            mergeable: d.mergeable,
            additions: d.additions,
            deletions: d.deletions,
            changed_files: d.changed_files,
        }
    }
}

impl From<Issue> for IssueDto {
    fn from(i: Issue) -> Self {
        Self {
            number: i.number,
            title: i.title,
            author: i.author,
            url: i.url,
            updated_at: i.updated_at,
            labels: i.labels,
            assignees: i.assignees,
        }
    }
}

impl From<IssueDetail> for IssueDetailDto {
    fn from(d: IssueDetail) -> Self {
        Self {
            issue: d.issue.into(),
            body: d.body,
        }
    }
}

fn created(item: CreatedItem) -> GhCreatedDto {
    GhCreatedDto {
        number: item.number,
        url: item.url,
    }
}

// ─────────────── Queries ───────────────

/// F-13.1: estado de `gh`.
pub struct StatusQueryHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl StatusQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhStatus> for StatusQueryHandler {
    async fn handle(&self, _msg: GhStatus, _ctx: &Ctx) -> AppResult<GhStatusDto> {
        Ok(self.gateway.status().await?.into())
    }
}

/// F-13.2: PRs abiertas.
pub struct PullRequestsQueryHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl PullRequestsQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhPullRequests> for PullRequestsQueryHandler {
    async fn handle(&self, msg: GhPullRequests, _ctx: &Ctx) -> AppResult<Vec<PullRequestDto>> {
        let repo = repo_path(&msg.repo)?;
        Ok(self
            .gateway
            .list_pull_requests(repo)
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

/// F-13.2: detalle de una PR.
pub struct PullRequestQueryHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl PullRequestQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhPullRequest> for PullRequestQueryHandler {
    async fn handle(&self, msg: GhPullRequest, _ctx: &Ctx) -> AppResult<PullRequestDetailDto> {
        let repo = repo_path(&msg.repo)?;
        let number = validate_pull_request_number(msg.number)?;
        Ok(self.gateway.pull_request(repo, number).await?.into())
    }
}

/// F-13.5: issues abiertas.
pub struct IssuesQueryHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl IssuesQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhIssues> for IssuesQueryHandler {
    async fn handle(&self, msg: GhIssues, _ctx: &Ctx) -> AppResult<Vec<IssueDto>> {
        let repo = repo_path(&msg.repo)?;
        Ok(self
            .gateway
            .list_issues(repo)
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

/// F-13.5: detalle de una issue.
pub struct IssueQueryHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl IssueQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhIssue> for IssueQueryHandler {
    async fn handle(&self, msg: GhIssue, _ctx: &Ctx) -> AppResult<IssueDetailDto> {
        let repo = repo_path(&msg.repo)?;
        let number = validate_issue_number(msg.number)?;
        Ok(self.gateway.issue(repo, number).await?.into())
    }
}

// ─────────────── Commands ───────────────

/// F-13.3: valida el borrador y crea la PR.
pub struct CreatePullRequestHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl CreatePullRequestHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhCreatePullRequest> for CreatePullRequestHandler {
    async fn handle(&self, msg: GhCreatePullRequest, _ctx: &Ctx) -> AppResult<GhCreatedDto> {
        let repo = repo_path(&msg.repo)?;
        let draft = PullRequestDraft::validated(
            &msg.base,
            &msg.head,
            &msg.title,
            &msg.body,
            msg.draft,
            &msg.reviewers,
            &msg.labels,
        )?;
        Ok(created(
            self.gateway.create_pull_request(repo, &draft).await?,
        ))
    }
}

/// F-13.4: checkout de la PR.
pub struct CheckoutPullRequestHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl CheckoutPullRequestHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhCheckoutPullRequest> for CheckoutPullRequestHandler {
    async fn handle(&self, msg: GhCheckoutPullRequest, _ctx: &Ctx) -> AppResult<()> {
        let repo = repo_path(&msg.repo)?;
        let number = validate_pull_request_number(msg.number)?;
        self.gateway.checkout_pull_request(repo, number).await
    }
}

/// F-13.5: validación y creación de issues.
pub struct CreateIssueHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl CreateIssueHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhCreateIssue> for CreateIssueHandler {
    async fn handle(&self, msg: GhCreateIssue, _ctx: &Ctx) -> AppResult<GhCreatedDto> {
        let repo = repo_path(&msg.repo)?;
        let draft = IssueDraft::validated(&msg.title, &msg.body, &msg.labels, &msg.assignees)?;
        Ok(created(self.gateway.create_issue(repo, &draft).await?))
    }
}

/// F-13.5: valida y crea la rama local desde una issue.
pub struct CreateIssueBranchHandler {
    gateway: Arc<dyn GitHubGateway>,
}

impl CreateIssueBranchHandler {
    pub fn new(gateway: Arc<dyn GitHubGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhCreateIssueBranch> for CreateIssueBranchHandler {
    async fn handle(&self, msg: GhCreateIssueBranch, _ctx: &Ctx) -> AppResult<()> {
        let repo = repo_path(&msg.repo)?;
        let draft = IssueBranchDraft::validated(msg.number, &msg.branch, &msg.base)?;
        self.gateway
            .create_issue_branch(repo, draft.number, &draft.branch, &draft.base)
            .await
    }
}

#[cfg(test)]
mod tests {
    use futures::executor::block_on;

    use super::*;
    use crate::github::application::fakes::FakeGitHub;
    use crate::github::domain::{CheckSummary, PullRequestCheck, PullRequestCommit};
    use crate::shared::testing::run;

    fn sample_pr() -> PullRequest {
        PullRequest {
            number: 42,
            title: "Arregla el login".into(),
            author: "monalisa".into(),
            head_ref: "feature/login".into(),
            base_ref: "main".into(),
            is_draft: false,
            url: "https://github.com/o/r/pull/42".into(),
            labels: vec!["bug".into()],
            reviewers: vec!["hubot".into()],
            review_decision: Some("APPROVED".into()),
            updated_at: "2026-12-05T10:00:00Z".into(),
            checks: CheckSummary {
                state: "success".into(),
                total: 1,
                passed: 1,
                ..Default::default()
            },
        }
    }

    #[test]
    fn f_13_2_las_queries_de_pr_e_issues_mapean_al_contrato() {
        let gateway = Arc::new(FakeGitHub::default());
        gateway.pull_requests.lock().unwrap().push(sample_pr());
        gateway.detail.lock().unwrap().replace(PullRequestDetail {
            pull_request: sample_pr(),
            body: "Detalle".into(),
            checks: vec![PullRequestCheck {
                name: "ci".into(),
                state: "success".into(),
                url: None,
                description: None,
            }],
            commits: vec![PullRequestCommit {
                oid: "abc1234".into(),
                message: "Arregla".into(),
                author: "monalisa".into(),
                date: "2026-12-05T09:00:00Z".into(),
            }],
            mergeable: Some("MERGEABLE".into()),
            additions: 3,
            deletions: 1,
            changed_files: 2,
        });

        let list = run(
            &PullRequestsQueryHandler::new(gateway.clone()),
            GhPullRequests { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(list[0].number, 42);
        assert_eq!(list[0].checks.state, "success");
        assert_eq!(list[0].reviewers, vec!["hubot"]);

        let detail = run(
            &PullRequestQueryHandler::new(gateway.clone()),
            GhPullRequest {
                repo: "/r".into(),
                number: 42,
            },
        )
        .unwrap();
        assert_eq!(detail.body, "Detalle");
        assert_eq!(detail.checks[0].name, "ci");
        assert_eq!(detail.commits[0].oid, "abc1234");
        assert_eq!(detail.additions, 3);

        gateway.issues.lock().unwrap().push(Issue {
            number: 7,
            title: "Bug".into(),
            author: "hubot".into(),
            url: "https://github.com/o/r/issues/7".into(),
            updated_at: "2026-12-04T10:00:00Z".into(),
            labels: vec!["bug".into()],
            assignees: vec![],
        });
        let issues = run(
            &IssuesQueryHandler::new(gateway),
            GhIssues { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(issues[0].number, 7);
        assert_eq!(issues[0].labels, vec!["bug"]);
    }

    #[test]
    fn f_13_3_crear_pr_valida_y_entrega_el_borrador_normalizado() {
        let gateway = Arc::new(FakeGitHub::default());
        let out = run(
            &CreatePullRequestHandler::new(gateway.clone()),
            GhCreatePullRequest {
                repo: " /r ".into(),
                base: " main ".into(),
                head: " feature/x ".into(),
                title: " Nueva PR ".into(),
                body: "cuerpo".into(),
                draft: true,
                reviewers: vec![" hubot ".into()],
                labels: vec![" bug ".into()],
            },
        )
        .unwrap();
        assert_eq!(out.number, 1);
        assert_eq!(out.url, "https://github.com/o/r/pull/1");
        let calls = gateway.create_pr_calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "/r");
        assert_eq!(calls[0].1.base, "main");
        assert_eq!(calls[0].1.head, "feature/x");
        assert_eq!(calls[0].1.title, "Nueva PR");
        assert_eq!(calls[0].1.reviewers, vec!["hubot"]);
        drop(calls);

        let e = run(
            &CreatePullRequestHandler::new(gateway),
            GhCreatePullRequest {
                repo: "/r".into(),
                base: "main".into(),
                head: "main".into(),
                title: "x".into(),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "gh.same-branch");
    }

    #[test]
    fn f_13_4_checkout_y_f_13_5_crear_issue_delegan_en_el_puerto() {
        let gateway = Arc::new(FakeGitHub::default());
        run(
            &CheckoutPullRequestHandler::new(gateway.clone()),
            GhCheckoutPullRequest {
                repo: "/r".into(),
                number: 42,
            },
        )
        .unwrap();
        assert_eq!(
            *gateway.checkouts.lock().unwrap(),
            vec![(String::from("/r"), 42)]
        );
        let e = run(
            &CheckoutPullRequestHandler::new(gateway.clone()),
            GhCheckoutPullRequest {
                repo: "/r".into(),
                number: 0,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "gh.invalid-number");

        let out = run(
            &CreateIssueHandler::new(gateway.clone()),
            GhCreateIssue {
                repo: "/r".into(),
                title: " Fallo ".into(),
                body: "detalle".into(),
                labels: vec!["bug".into()],
                assignees: vec![],
            },
        )
        .unwrap();
        assert_eq!(out.number, 1);
        assert_eq!(gateway.issue_calls.lock().unwrap()[0].1.title, "Fallo");
    }

    #[test]
    fn f_13_5_el_detalle_y_la_rama_desde_issue_se_validan_y_delegan() {
        let gateway = Arc::new(FakeGitHub::default());
        gateway.issue_detail.lock().unwrap().replace(IssueDetail {
            issue: Issue {
                number: 7,
                title: "Bug".into(),
                author: "hubot".into(),
                url: "https://github.com/o/r/issues/7".into(),
                updated_at: "2026-12-04T10:00:00Z".into(),
                labels: vec!["bug".into()],
                assignees: vec!["monalisa".into()],
            },
            body: "**Detalle**\n\n```sh\ncargo test\n```".into(),
        });

        let detail = run(
            &IssueQueryHandler::new(gateway.clone()),
            GhIssue {
                repo: "/r".into(),
                number: 7,
            },
        )
        .unwrap();
        assert_eq!(detail.issue.number, 7);
        assert_eq!(detail.body, "**Detalle**\n\n```sh\ncargo test\n```");
        let e = run(
            &IssueQueryHandler::new(gateway.clone()),
            GhIssue {
                repo: "/r".into(),
                number: 0,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "gh.invalid-number");

        run(
            &CreateIssueBranchHandler::new(gateway.clone()),
            GhCreateIssueBranch {
                repo: " /r ".into(),
                number: 7,
                branch: " feature/7-bug ".into(),
                base: " develop ".into(),
            },
        )
        .unwrap();
        assert_eq!(
            gateway.issue_branch_calls.lock().unwrap().as_slice(),
            &[(
                "/r".to_string(),
                7,
                "feature/7-bug".into(),
                "develop".into()
            )]
        );

        let e = run(
            &CreateIssueBranchHandler::new(gateway.clone()),
            GhCreateIssueBranch {
                repo: "/r".into(),
                number: 7,
                branch: "mal nombre".into(),
                base: "develop".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "branch.invalid-name");
        assert_eq!(gateway.issue_branch_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn f_13_1_el_estado_se_mapea_y_las_queries_exigen_repositorio() {
        let gateway = Arc::new(FakeGitHub::ready());
        let status = run(&StatusQueryHandler::new(gateway.clone()), GhStatus).unwrap();
        assert!(status.installed && status.authenticated);
        assert_eq!(status.user.as_deref(), Some("monalisa"));

        let e = block_on(
            PullRequestsQueryHandler::new(gateway)
                .handle(GhPullRequests { repo: "  ".into() }, &Ctx::default()),
        )
        .unwrap_err();
        assert_eq!(e.code, "gh.repo-required");
    }
}
