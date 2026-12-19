//! Casos de uso de GitHub (un handler por mensaje, constitución IV).

use std::sync::Arc;

use arka_contract::{
    GhCheckoutPullRequest, GhCreateIssue, GhCreateIssueBranch, GhCreatePullRequest,
    GhCreateRepository, GhCreatedDto, GhIssue, GhIssues, GhMarkAllNotificationsRead,
    GhMarkNotificationRead, GhNotificationDto, GhNotifications, GhOwners, GhPullRequest,
    GhPullRequests, GhRepositories, GhRepositoryCreatedDto, GhStatus, GhStatusDto, IssueDetailDto,
    IssueDto, PullRequestCheckDto, PullRequestChecksDto, PullRequestCommitDto,
    PullRequestDetailDto, PullRequestDto, RemoteRepositoryDto,
};
use async_trait::async_trait;

use super::ports::{GitHubReader, GitHubWriter};
use crate::github::domain::{
    CreateRepositoryOptions, CreatedItem, CreatedRepository, ForgeStatus, Issue, IssueBranchDraft,
    IssueDetail, IssueDraft, Notification, PullRequest, PullRequestDetail, PullRequestDraft,
    RemoteRepository, validate_issue_number, validate_notification_id,
    validate_pull_request_number,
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
            author_avatar: p.author_avatar,
            author_email: p.author_email,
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
            author_avatar: i.author_avatar,
            author_email: i.author_email,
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

impl From<RemoteRepository> for RemoteRepositoryDto {
    fn from(r: RemoteRepository) -> Self {
        Self {
            name: r.name,
            name_with_owner: r.name_with_owner,
            owner: r.owner,
            description: r.description,
            url: r.url,
            clone_url: r.clone_url,
            is_private: r.is_private,
            updated_at: r.updated_at,
            language: r.language,
        }
    }
}

impl From<CreatedRepository> for GhRepositoryCreatedDto {
    fn from(r: CreatedRepository) -> Self {
        Self {
            full_name: r.name_with_owner,
            url: r.url,
            pushed: r.pushed,
        }
    }
}

impl From<Notification> for GhNotificationDto {
    fn from(n: Notification) -> Self {
        Self {
            id: n.id,
            reason: n.reason,
            title: n.title,
            item_type: n.item_type,
            url: n.url,
            repository: n.repository,
            unread: n.unread,
            updated_at: n.updated_at,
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
    gateway: Arc<dyn GitHubReader>,
}

impl StatusQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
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
    gateway: Arc<dyn GitHubReader>,
}

impl PullRequestsQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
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
    gateway: Arc<dyn GitHubReader>,
}

impl PullRequestQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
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
    gateway: Arc<dyn GitHubReader>,
}

impl IssuesQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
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
    gateway: Arc<dyn GitHubReader>,
}

impl IssueQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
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

/// F-13.6/F-01.4: repositorios para «Mis repos».
pub struct RepositoriesQueryHandler {
    gateway: Arc<dyn GitHubReader>,
}

impl RepositoriesQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhRepositories> for RepositoriesQueryHandler {
    async fn handle(&self, msg: GhRepositories, _ctx: &Ctx) -> AppResult<Vec<RemoteRepositoryDto>> {
        let owner = msg
            .owner
            .as_deref()
            .map(str::trim)
            .filter(|o| !o.is_empty());
        let limit = msg.limit.unwrap_or(100).clamp(1, 100);
        Ok(self
            .gateway
            .list_own_repositories(owner, limit)
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

/// F-13.6: propietarios disponibles (usuario y organizaciones).
pub struct OwnersQueryHandler {
    gateway: Arc<dyn GitHubReader>,
}

impl OwnersQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhOwners> for OwnersQueryHandler {
    async fn handle(&self, _msg: GhOwners, _ctx: &Ctx) -> AppResult<Vec<String>> {
        Ok(self.gateway.list_owners().await?)
    }
}

/// F-13.1: centro de notificaciones (por defecto, hilos sin leer).
pub struct NotificationsQueryHandler {
    gateway: Arc<dyn GitHubReader>,
}

impl NotificationsQueryHandler {
    pub fn new(gateway: Arc<dyn GitHubReader>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhNotifications> for NotificationsQueryHandler {
    async fn handle(&self, msg: GhNotifications, _ctx: &Ctx) -> AppResult<Vec<GhNotificationDto>> {
        Ok(self
            .gateway
            .list_notifications(msg.all)
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

// ─────────────── Commands ───────────────

/// F-01.3/F-13.6: valida y crea el repositorio remoto.
pub struct CreateRepositoryHandler {
    gateway: Arc<dyn GitHubWriter>,
}

impl CreateRepositoryHandler {
    pub fn new(gateway: Arc<dyn GitHubWriter>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhCreateRepository> for CreateRepositoryHandler {
    async fn handle(
        &self,
        msg: GhCreateRepository,
        _ctx: &Ctx,
    ) -> AppResult<GhRepositoryCreatedDto> {
        let options = CreateRepositoryOptions::validated(
            &msg.owner,
            &msg.name,
            &msg.description,
            msg.private,
            msg.with_readme,
            msg.local_path.as_deref(),
            msg.push,
        )?;
        Ok(self.gateway.create_repository(&options).await?.into())
    }
}

/// F-13.3: valida el borrador y crea la PR.
pub struct CreatePullRequestHandler {
    gateway: Arc<dyn GitHubWriter>,
}

impl CreatePullRequestHandler {
    pub fn new(gateway: Arc<dyn GitHubWriter>) -> Self {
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
    gateway: Arc<dyn GitHubWriter>,
}

impl CheckoutPullRequestHandler {
    pub fn new(gateway: Arc<dyn GitHubWriter>) -> Self {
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
    gateway: Arc<dyn GitHubWriter>,
}

impl CreateIssueHandler {
    pub fn new(gateway: Arc<dyn GitHubWriter>) -> Self {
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
    gateway: Arc<dyn GitHubWriter>,
}

impl CreateIssueBranchHandler {
    pub fn new(gateway: Arc<dyn GitHubWriter>) -> Self {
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

/// F-13.1: marca un hilo como leído.
pub struct MarkNotificationReadHandler {
    gateway: Arc<dyn GitHubWriter>,
}

impl MarkNotificationReadHandler {
    pub fn new(gateway: Arc<dyn GitHubWriter>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhMarkNotificationRead> for MarkNotificationReadHandler {
    async fn handle(&self, msg: GhMarkNotificationRead, _ctx: &Ctx) -> AppResult<()> {
        let id = validate_notification_id(&msg.id)?;
        self.gateway.mark_notification_read(id).await
    }
}

/// F-13.1: marca todas las notificaciones como leídas.
pub struct MarkAllNotificationsReadHandler {
    gateway: Arc<dyn GitHubWriter>,
}

impl MarkAllNotificationsReadHandler {
    pub fn new(gateway: Arc<dyn GitHubWriter>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<GhMarkAllNotificationsRead> for MarkAllNotificationsReadHandler {
    async fn handle(&self, _msg: GhMarkAllNotificationsRead, _ctx: &Ctx) -> AppResult<()> {
        self.gateway.mark_all_notifications_read().await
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
            author_avatar: None,
            author_email: None,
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
            author_avatar: None,
            author_email: None,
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
                author_avatar: None,
                author_email: None,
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
    fn f_01_3_f_13_6_lista_repositorios_y_crea_remotos_validados() {
        let gateway = Arc::new(FakeGitHub::ready());
        gateway.repositories.lock().unwrap().extend([
            RemoteRepository {
                name: "arka-git".into(),
                name_with_owner: "josAlba/arka-git".into(),
                owner: "josAlba".into(),
                description: Some("Cliente git".into()),
                url: "https://github.com/josAlba/arka-git".into(),
                clone_url: "git@github.com:josAlba/arka-git.git".into(),
                is_private: true,
                updated_at: "2026-12-05T10:00:00Z".into(),
                language: Some("Rust".into()),
            },
            RemoteRepository {
                name: "web".into(),
                name_with_owner: "Arka-Labs/web".into(),
                owner: "Arka-Labs".into(),
                description: None,
                url: "https://github.com/Arka-Labs/web".into(),
                clone_url: "https://github.com/Arka-Labs/web".into(),
                is_private: false,
                updated_at: "2026-12-04T10:00:00Z".into(),
                language: None,
            },
        ]);
        gateway
            .owners
            .lock()
            .unwrap()
            .extend(["monalisa".into(), "Arka-Labs".into()]);

        let list = run(
            &RepositoriesQueryHandler::new(gateway.clone()),
            GhRepositories {
                owner: Some(" arka-labs ".into()),
                limit: Some(500),
            },
        )
        .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name_with_owner, "Arka-Labs/web");
        assert!(list[0].clone_url.ends_with("/web"));
        let owners = run(&OwnersQueryHandler::new(gateway.clone()), GhOwners).unwrap();
        assert_eq!(owners, ["monalisa", "Arka-Labs"]);

        let created = run(
            &CreateRepositoryHandler::new(gateway.clone()),
            GhCreateRepository {
                owner: " Arka-Labs ".into(),
                name: " nueva ".into(),
                description: " Demo ".into(),
                private: true,
                with_readme: true,
                local_path: Some(" /tmp/nueva ".into()),
                push: true,
            },
        )
        .unwrap();
        assert_eq!(created.full_name, "Arka-Labs/nueva");
        assert!(created.pushed);
        let calls = gateway.create_repository_calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].owner, "Arka-Labs");
        assert_eq!(calls[0].name, "nueva");
        assert_eq!(calls[0].description, "Demo");
        assert_eq!(calls[0].local_path.as_deref(), Some("/tmp/nueva"));
        drop(calls);

        let e = run(
            &CreateRepositoryHandler::new(gateway.clone()),
            GhCreateRepository {
                name: "repo.git".into(),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "gh.invalid-repository-name");
        assert_eq!(gateway.create_repository_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn f_13_1_las_notificaciones_se_filtran_y_se_marcan_como_leidas() {
        let gateway = Arc::new(FakeGitHub::ready());
        gateway.notifications.lock().unwrap().extend([
            Notification {
                id: "1".into(),
                reason: "review_requested".into(),
                title: "Arregla el login".into(),
                item_type: "PullRequest".into(),
                url: "https://github.com/o/r/pull/42".into(),
                repository: "o/r".into(),
                unread: true,
                updated_at: "2026-12-05T10:00:00Z".into(),
            },
            Notification {
                id: "2".into(),
                reason: "mention".into(),
                title: "Bug en la caja".into(),
                item_type: "Issue".into(),
                url: "https://github.com/o/r/issues/7".into(),
                repository: "o/r".into(),
                unread: false,
                updated_at: "2026-12-04T10:00:00Z".into(),
            },
        ]);

        let unread = run(
            &NotificationsQueryHandler::new(gateway.clone()),
            GhNotifications { all: false },
        )
        .unwrap();
        assert_eq!(unread.len(), 1);
        assert_eq!(unread[0].id, "1");
        assert_eq!(unread[0].item_type, "PullRequest");
        assert_eq!(unread[0].url, "https://github.com/o/r/pull/42");
        assert!(unread[0].unread);

        let all = run(
            &NotificationsQueryHandler::new(gateway.clone()),
            GhNotifications { all: true },
        )
        .unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(*gateway.notification_filters.lock().unwrap(), [false, true]);

        run(
            &MarkNotificationReadHandler::new(gateway.clone()),
            GhMarkNotificationRead { id: " 1 ".into() },
        )
        .unwrap();
        assert_eq!(
            gateway.marked_notifications.lock().unwrap().as_slice(),
            ["1"]
        );
        let e = run(
            &MarkNotificationReadHandler::new(gateway.clone()),
            GhMarkNotificationRead {
                id: "../threads".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "gh.invalid-notification-id");
        assert_eq!(gateway.marked_notifications.lock().unwrap().len(), 1);

        run(
            &MarkAllNotificationsReadHandler::new(gateway.clone()),
            GhMarkAllNotificationsRead,
        )
        .unwrap();
        assert_eq!(*gateway.mark_all_calls.lock().unwrap(), 1);
        assert!(
            gateway
                .notifications
                .lock()
                .unwrap()
                .iter()
                .all(|n| !n.unread)
        );
    }

    /// Auditoría #417 (ISP): las queries de GitHub se construyen con el puerto de solo lectura;
    /// no pueden crear PRs, issues ni repositorios ni marcar notificaciones.
    #[test]
    fn audit_isp_las_queries_de_github_solo_reciben_el_lector() {
        let reader: Arc<dyn GitHubReader> = Arc::new(FakeGitHub::ready());
        assert!(run(&StatusQueryHandler::new(reader.clone()), GhStatus).is_ok());
        let repo = || "/r".to_string();
        assert!(
            run(
                &PullRequestsQueryHandler::new(reader.clone()),
                GhPullRequests { repo: repo() },
            )
            .is_ok()
        );
        assert!(
            run(
                &IssuesQueryHandler::new(reader.clone()),
                GhIssues { repo: repo() },
            )
            .is_ok()
        );
        assert!(run(&OwnersQueryHandler::new(reader.clone()), GhOwners).is_ok());
        assert!(
            run(
                &NotificationsQueryHandler::new(reader.clone()),
                GhNotifications { all: false },
            )
            .is_ok()
        );
        let _ = (
            PullRequestQueryHandler::new(reader.clone()),
            IssueQueryHandler::new(reader.clone()),
            RepositoriesQueryHandler::new(reader),
        );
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
