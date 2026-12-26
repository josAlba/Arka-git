//! Adaptador `GhCli`: ejecuta `gh` sin shell, con argumentos en array, timeout y errores estables.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use arka_core::audit::domain::AuditOrigin;
use arka_core::github::application::{GitHubReader, GitHubWriter};
use arka_core::github::domain::{
    CreateRepositoryOptions, CreatedItem, CreatedRepository, ForgeStatus, Issue, IssueDetail,
    IssueDraft, Notification, PullRequest, PullRequestDetail, PullRequestDraft, RemoteRepository,
};
use arka_core::review::application::{
    PublishedComment, PullRequestReviewGateway, ReviewSubmission,
};
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;

use super::{parser, review};
use crate::env::parse_gh_version;
use crate::git::{CommandAudit, CommandRecord, GitRunner};
use crate::git_args;
use crate::process::{self, Interrupted, ProcessOutput, RunOptions};

/// Tiempo máximo por defecto de una consulta de red de `gh`.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(25);
/// `gh --version` y `gh auth status` no deberían tardar.
const LOCAL_TIMEOUT: Duration = Duration::from_secs(10);
/// Crear un repositorio y publicar una carpeta local puede tardar más que una consulta.
const CREATE_TIMEOUT: Duration = Duration::from_secs(120);

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_string()).collect()
}

fn gh_env() -> Vec<(String, String)> {
    vec![
        ("GH_PROMPT_DISABLED".into(), "1".into()),
        ("GH_NO_UPDATE_NOTIFIER".into(), "1".into()),
        ("GH_PAGER".into(), "cat".into()),
        ("NO_COLOR".into(), "1".into()),
        ("CLICOLOR".into(), "0".into()),
        ("LC_ALL".into(), "C".into()),
    ]
}

/// Cliente de GitHub basado en el binario `gh` (ADR-0005).
#[derive(Clone)]
pub struct GhCli {
    path: Arc<RwLock<String>>,
    timeout: Duration,
    /// Solo se usa como reserva de `gh issue develop` y para exigir árbol limpio.
    git: GitRunner,
    audit: Option<CommandAudit>,
}

impl Default for GhCli {
    fn default() -> Self {
        Self::new()
    }
}

impl GhCli {
    /// Usa `gh` del `PATH`.
    pub fn new() -> Self {
        Self {
            path: Arc::new(RwLock::new("gh".into())),
            timeout: DEFAULT_TIMEOUT,
            git: GitRunner::new(),
            audit: None,
        }
    }

    /// Comparte la ruta del binario con los Ajustes y el `GitRunner` de la aplicación.
    pub fn with_shared_path(path: Arc<RwLock<String>>) -> Self {
        Self {
            path,
            timeout: DEFAULT_TIMEOUT,
            git: GitRunner::new(),
            audit: None,
        }
    }

    /// Comparte el mismo `GitRunner` (ruta de git y auditoría) que el resto de la app.
    pub fn with_git(mut self, git: GitRunner) -> Self {
        self.git = git;
        self
    }

    /// F-15: registra cada ejecución de `gh` en el mismo registro que git.
    pub fn with_audit(mut self, audit: CommandAudit) -> Self {
        self.audit = Some(audit);
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn gh_path(&self) -> String {
        self.path
            .read()
            .map(|p| p.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn set_gh_path(&self, path: impl Into<String>) {
        let path = path.into();
        match self.path.write() {
            Ok(mut p) => *p = path,
            Err(e) => *e.into_inner() = path,
        }
    }

    async fn run(
        &self,
        cwd: Option<&str>,
        args: Vec<String>,
        input: Option<String>,
        timeout: Duration,
    ) -> ProcessOutput {
        let started = Instant::now();
        let out = process::run(
            &crate::binary::resolve_program(&self.gh_path()),
            &args,
            RunOptions {
                cwd: cwd.map(PathBuf::from),
                input,
                env: gh_env(),
                timeout: Some(timeout),
                ..Default::default()
            },
        )
        .await;
        if let Some(audit) = &self.audit {
            audit(&CommandRecord {
                origin: AuditOrigin::Gh,
                command: "gh".into(),
                args,
                cwd: cwd.map(str::to_string),
                code: out.code,
                duration: started.elapsed(),
                stdout: crate::audit::audit_excerpt(&out.stdout),
                stderr: crate::audit::audit_excerpt(&out.stderr),
            });
        }
        out
    }

    async fn exec(
        &self,
        cwd: Option<&str>,
        args: Vec<String>,
        input: Option<String>,
        timeout: Option<Duration>,
    ) -> AppResult<String> {
        let out = self
            .run(cwd, args, input, timeout.unwrap_or(self.timeout))
            .await;
        check(out)
    }

    /// `gh auth status`: primero JSON (versiones nuevas) y si no, texto estable.
    async fn auth(&self) -> AppResult<Option<(String, String)>> {
        let json = self
            .run(
                None,
                args(&["auth", "status", "--json", "hosts"]),
                None,
                LOCAL_TIMEOUT,
            )
            .await;
        if json.code == 0
            && let Some(pair) = parser::parse_auth_json(&json.stdout)
        {
            return Ok(Some(pair));
        }
        let text = self
            .run(
                None,
                args(&["auth", "status", "--hostname", "github.com"]),
                None,
                LOCAL_TIMEOUT,
            )
            .await;
        if text.interrupted.is_some() {
            return Err(check(text).unwrap_err());
        }
        let combined = format!("{}\n{}", text.stdout, text.stderr);
        if let Some(pair) = parser::parse_auth_text(&combined) {
            return Ok(Some(pair));
        }
        if text.code != 0 && !parser::says_not_logged_in(&combined) {
            // Un fallo real de `gh auth status` (binario roto, permisos…) no debe
            // disfrazarse de sesión ausente.
            return Err(map_gh_error(&combined, text.code));
        }
        Ok(None)
    }

    /// F-13.5: no se crea una rama arrastrando cambios locales sin commit.
    async fn ensure_clean(&self, repo: &str) -> AppResult<()> {
        let status = self
            .git
            .exec(repo, &git_args!["status", "--porcelain"])
            .await?;
        if status.trim().is_empty() {
            Ok(())
        } else {
            Err(DomainError::new(
                "gh.dirty-tree",
                "Tienes cambios sin commit. Haz commit o guárdalos en el stash antes de crear la rama.",
            ))
        }
    }

    /// Reserva para versiones de `gh` sin `issue develop`.
    async fn branch_with_git(&self, repo: &str, branch: &str, base: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["switch", "-c", branch, base])
            .await
            .map(drop)
            .map_err(|e| {
                if e.code == "git.already-exists" {
                    DomainError::new(
                        "gh.branch-exists",
                        format!("Ya existe una rama llamada {branch}. Elige otro nombre."),
                    )
                } else {
                    e
                }
            })
    }

    /// Usuario autenticado, para completar `owner/name` cuando el owner va vacío.
    async fn current_login(&self) -> AppResult<String> {
        let login = self
            .exec(
                None,
                args(&["api", "user", "--jq", ".login"]),
                None,
                Some(LOCAL_TIMEOUT),
            )
            .await?;
        let login = login.trim();
        if login.is_empty() {
            return Err(DomainError::new(
                "gh.invalid-output",
                "gh no devolvió el usuario autenticado",
            ));
        }
        Ok(login.to_string())
    }

    async fn full_name(&self, options: &CreateRepositoryOptions) -> AppResult<String> {
        if options.owner.is_empty() {
            Ok(format!("{}/{}", self.current_login().await?, options.name))
        } else {
            Ok(options.name_with_owner())
        }
    }

    /// `gh repo view <owner/repo>` solo necesita la URL y los datos de clonado.
    async fn repository(&self, name_with_owner: &str) -> AppResult<RemoteRepository> {
        let out = self
            .exec(
                None,
                args(&[
                    "repo",
                    "view",
                    name_with_owner,
                    "--json",
                    "name,nameWithOwner,owner,description,url,sshUrl,isPrivate,updatedAt,primaryLanguage",
                ]),
                None,
                None,
            )
            .await?;
        parser::parse_repository(&out)
    }

    async fn origin(&self, path: &str) -> Option<String> {
        self.git
            .try_exec(path, &git_args!["remote", "get-url", "origin"])
            .await
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty())
    }

    /// Antes de crear el remoto: es un repo git, tiene commits y no tiene `origin`.
    async fn ensure_publishable(&self, path: &str) -> AppResult<()> {
        self.git
            .exec(path, &git_args!["rev-parse", "--show-toplevel"])
            .await?;
        if self
            .git
            .exec(path, &git_args!["rev-parse", "--verify", "HEAD"])
            .await
            .is_err()
        {
            return Err(DomainError::new(
                "gh.no-commits",
                "La carpeta no tiene commits. Haz un commit inicial antes de publicarla en GitHub.",
            ));
        }
        if self.origin(path).await.is_some() {
            return Err(DomainError::new(
                "gh.remote-exists",
                "Esa carpeta ya tiene un remoto «origin». Quita el remoto o publica desde ese repositorio.",
            ));
        }
        Ok(())
    }

    /// Publica una carpeta local con el `git` configurado (no con el que encuentre `gh`).
    async fn attach_and_push(&self, path: &str, url: &str) -> AppResult<()> {
        self.git
            .exec(path, &git_args!["remote", "add", "origin", url])
            .await?;
        self.git
            .exec(path, &git_args!["push", "-u", "origin", "HEAD"])
            .await
            .map(drop)
    }
}

fn check(out: ProcessOutput) -> AppResult<String> {
    match out.interrupted {
        Some(Interrupted::Cancelled) => {
            return Err(DomainError::new("gh.cancelled", "Operación cancelada"));
        }
        Some(Interrupted::TimedOut) => {
            return Err(DomainError::new(
                "gh.timeout",
                "gh ha tardado demasiado y se ha detenido",
            ));
        }
        None => {}
    }
    if out.code == 0 {
        return Ok(out.stdout);
    }
    let text = if out.stderr.trim().is_empty() {
        &out.stdout
    } else {
        &out.stderr
    };
    Err(map_gh_error(text, out.code))
}

fn is_missing(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("enoent")
        || lower.contains("command not found")
        || lower.contains("not recognized")
        || (lower.contains("no such file") && lower.contains("spawn"))
}

/// Traduce errores de `gh` a códigos de dominio estables y mensajes accionables.
pub fn map_gh_error(stderr: &str, code: i32) -> DomainError {
    let text = stderr.trim();
    let lower = text.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let rule: Option<(&str, &str)> = if is_missing(text) {
        Some((
            "gh.not-installed",
            "No se encuentra GitHub CLI. Instálalo desde https://cli.github.com o indica su ruta en Ajustes.",
        ))
    } else if has(&[
        "gh auth login",
        "not logged in",
        "authentication required",
        "bad credentials",
        "http 401",
        "to get started with github cli",
    ]) {
        Some((
            "gh.not-authenticated",
            "No hay sesión de GitHub. Ejecuta `gh auth login` en una terminal.",
        ))
    } else if has(&[
        "notifications scope",
        "read:notifications",
        "missing the notifications",
    ]) || (has(&["http 403", "resource not accessible"])
        && lower.contains("notification"))
    {
        Some((
            "gh.notifications-forbidden",
            "Tu sesión de gh no puede leer las notificaciones. Ejecuta `gh auth refresh -s notifications` y vuelve a intentarlo.",
        ))
    } else if has(&["admin:public_key"]) {
        Some((
            "gh.ssh-key-scope",
            "Tu sesión de gh no puede añadir claves SSH. Ejecuta `gh auth refresh -h github.com -s admin:public_key` y vuelve a intentarlo.",
        ))
    } else if has(&["key is already in use"]) {
        Some((
            "gh.ssh-key-exists",
            "Esa clave SSH ya está registrada en GitHub (en tu cuenta o en otra).",
        ))
    } else if has(&["not a git repository"]) {
        Some((
            "gh.not-a-repository",
            "Esta carpeta no es un repositorio git con remoto de GitHub.",
        ))
    } else if has(&["no commits between"]) {
        Some((
            "gh.no-commits",
            "La rama propuesta no tiene commits que no estén ya en la base.",
        ))
    } else if has(&["must first push", "no upstream branch"]) {
        Some((
            "gh.no-upstream",
            "La rama aún no está publicada. Haz push de la rama antes de crear la PR.",
        ))
    } else if has(&[
        "pull request already exists",
        "a pull request already exists",
        "a pull request for branch",
    ]) {
        Some((
            "gh.pr-exists",
            "Ya existe una PR para esas ramas. Ábrela en vez de crear otra.",
        ))
    } else if has(&["no pull requests found", "could not find pull request"]) {
        Some((
            "gh.pr-not-found",
            "No se encontró esa PR en el repositorio.",
        ))
    } else if lower
        .lines()
        .any(|l| l.contains("branch") && l.contains("already exists"))
    {
        Some((
            "gh.branch-exists",
            "Ya existe una rama con ese nombre. Elige otro nombre para la rama.",
        ))
    } else if has(&["no such issue", "could not find issue", "issue not found"]) {
        Some((
            "gh.issue-not-found",
            "No se encontró esa issue en el repositorio.",
        ))
    } else if has(&[
        "could not resolve host",
        "dial tcp",
        "connection refused",
        "network is unreachable",
        "i/o timeout",
        "tls handshake timeout",
        "connection reset",
    ]) {
        Some((
            "gh.network",
            "No se puede conectar con GitHub. Revisa tu conexión.",
        ))
    } else if has(&["unknown flag", "unknown command", "unrecognized"]) {
        Some((
            "gh.unsupported",
            "Tu versión de GitHub CLI no admite esta operación. Actualízala con `gh upgrade`.",
        ))
    } else {
        None
    };
    match rule {
        Some((c, m)) => DomainError::new(c, m),
        None => {
            let last = text.lines().rfind(|l| !l.trim().is_empty());
            DomainError::new(
                "gh.failed",
                last.map_or_else(|| format!("gh terminó con código {code}"), str::to_string),
            )
        }
    }
}

#[async_trait]
impl GitHubReader for GhCli {
    async fn status(&self) -> AppResult<ForgeStatus> {
        let version_out = self
            .run(None, args(&["--version"]), None, LOCAL_TIMEOUT)
            .await;
        if version_out.code != 0 {
            let text = if version_out.stderr.trim().is_empty() {
                &version_out.stdout
            } else {
                &version_out.stderr
            };
            if is_missing(text) {
                return Ok(ForgeStatus::missing());
            }
            return Err(map_gh_error(text, version_out.code));
        }
        let version = parse_gh_version(&version_out.stdout);
        match self.auth().await? {
            Some((host, user)) => Ok(ForgeStatus {
                installed: true,
                authenticated: true,
                version,
                user: Some(user),
                host: Some(host),
                detail: None,
            }),
            None => Ok(ForgeStatus::unauthenticated(version)),
        }
    }

    async fn list_pull_requests(&self, repo: &str) -> AppResult<Vec<PullRequest>> {
        let out = self
            .exec(
                Some(repo),
                args(&[
                    "pr",
                    "list",
                    "--state",
                    "open",
                    "--limit",
                    "50",
                    "--json",
                    "number,title,author,headRefName,baseRefName,isDraft,url,labels,statusCheckRollup,reviewDecision,updatedAt,reviewRequests",
                ]),
                None,
                None,
            )
            .await?;
        parser::parse_pull_requests(&out)
    }

    /// `gh pr view` sin número resuelve la PR de la rama actual, también desde un fork o en
    /// repositorios con más PRs abiertas de las que caben en una lista.
    async fn current_pull_request(&self, repo: &str) -> AppResult<Option<u32>> {
        let viewed = self
            .exec(
                Some(repo),
                args(&["pr", "view", "--json", "number,state"]),
                None,
                None,
            )
            .await;
        let out = match viewed {
            Ok(out) => out,
            Err(e) if e.code == "gh.pr-not-found" => return Ok(None),
            Err(e) => return Err(e),
        };
        let pr: serde_json::Value = serde_json::from_str(&out).unwrap_or_default();
        Ok(pr["number"]
            .as_u64()
            .filter(|_| pr["state"] == "OPEN")
            .and_then(|n| u32::try_from(n).ok()))
    }

    async fn pull_request(&self, repo: &str, number: u32) -> AppResult<PullRequestDetail> {
        let number = number.to_string();
        let out = self
            .exec(
                Some(repo),
                args(&[
                    "pr",
                    "view",
                    &number,
                    "--json",
                    "number,title,author,headRefName,baseRefName,isDraft,url,labels,statusCheckRollup,reviewDecision,updatedAt,reviewRequests,body,commits,files,additions,deletions,changedFiles,mergeable",
                ]),
                None,
                None,
            )
            .await?;
        parser::parse_pull_request_detail(&out)
    }

    async fn list_issues(&self, repo: &str) -> AppResult<Vec<Issue>> {
        let out = self
            .exec(
                Some(repo),
                args(&[
                    "issue",
                    "list",
                    "--state",
                    "open",
                    "--limit",
                    "50",
                    "--json",
                    "number,title,author,labels,assignees,url,updatedAt",
                ]),
                None,
                None,
            )
            .await?;
        parser::parse_issues(&out)
    }

    async fn issue(&self, repo: &str, number: u32) -> AppResult<IssueDetail> {
        let number = number.to_string();
        let out = self
            .exec(
                Some(repo),
                args(&[
                    "issue",
                    "view",
                    &number,
                    "--json",
                    "number,title,author,labels,assignees,url,updatedAt,body",
                ]),
                None,
                None,
            )
            .await?;
        parser::parse_issue_detail(&out)
    }

    async fn list_own_repositories(
        &self,
        owner: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<RemoteRepository>> {
        let limit = limit.clamp(1, 100).to_string();
        let mut command = args(&["repo", "list"]);
        if let Some(owner) = owner.map(str::trim).filter(|o| !o.is_empty()) {
            command.push(owner.to_string());
        }
        command.extend(args(&[
            "--limit",
            &limit,
            "--json",
            "name,nameWithOwner,owner,description,url,sshUrl,isPrivate,updatedAt,primaryLanguage",
        ]));
        let out = self.exec(None, command, None, None).await?;
        parser::parse_repositories(&out)
    }

    async fn list_owners(&self) -> AppResult<Vec<String>> {
        let user = self.current_login().await?;
        // Las organizaciones son best-effort: un token sin `read:org` no debe romper «Mis repos».
        let orgs = self
            .exec(
                None,
                args(&["api", "user/orgs", "--jq", ".[].login"]),
                None,
                None,
            )
            .await
            .unwrap_or_default();
        let mut owners = vec![user];
        for owner in parser::parse_owners(&orgs) {
            if !owners.iter().any(|o| o.eq_ignore_ascii_case(&owner)) {
                owners.push(owner);
            }
        }
        Ok(owners)
    }

    async fn list_notifications(&self, all: bool) -> AppResult<Vec<Notification>> {
        // `gh api` acepta la query dentro del endpoint; así no dependemos de `-f`.
        let endpoint = format!("notifications?all={all}&per_page=50");
        let out = self
            .exec(None, args(&["api", &endpoint]), None, None)
            .await?;
        parser::parse_notifications(&out)
    }
}

#[async_trait]
impl GitHubWriter for GhCli {
    async fn create_pull_request(
        &self,
        repo: &str,
        draft: &PullRequestDraft,
    ) -> AppResult<CreatedItem> {
        let mut command = args(&[
            "pr",
            "create",
            "--base",
            &draft.base,
            "--head",
            &draft.head,
            "--title",
            &draft.title,
            "--body-file",
            "-",
        ]);
        if draft.draft {
            command.push("--draft".into());
        }
        for reviewer in &draft.reviewers {
            command.push("--reviewer".into());
            command.push(reviewer.clone());
        }
        for label in &draft.labels {
            command.push("--label".into());
            command.push(label.clone());
        }
        let out = self
            .exec(Some(repo), command, Some(draft.body.clone()), None)
            .await?;
        Ok(parser::parse_created(&out))
    }

    async fn checkout_pull_request(&self, repo: &str, number: u32) -> AppResult<()> {
        let number = number.to_string();
        self.exec(Some(repo), args(&["pr", "checkout", &number]), None, None)
            .await
            .map(|_| ())
    }

    async fn create_issue_branch(
        &self,
        repo: &str,
        number: u32,
        branch: &str,
        base: &str,
    ) -> AppResult<()> {
        self.ensure_clean(repo).await?;
        let number = number.to_string();
        let out = self
            .run(
                Some(repo),
                args(&[
                    "issue",
                    "develop",
                    &number,
                    "--name",
                    branch,
                    "--base",
                    base,
                    "--checkout",
                ]),
                None,
                self.timeout,
            )
            .await;
        match check(out) {
            Ok(_) => Ok(()),
            Err(e) if e.code == "gh.unsupported" => self.branch_with_git(repo, branch, base).await,
            Err(e) => Err(e),
        }
    }

    async fn create_issue(&self, repo: &str, draft: &IssueDraft) -> AppResult<CreatedItem> {
        let mut command = args(&[
            "issue",
            "create",
            "--title",
            &draft.title,
            "--body-file",
            "-",
        ]);
        for label in &draft.labels {
            command.push("--label".into());
            command.push(label.clone());
        }
        for assignee in &draft.assignees {
            command.push("--assignee".into());
            command.push(assignee.clone());
        }
        let out = self
            .exec(Some(repo), command, Some(draft.body.clone()), None)
            .await?;
        Ok(parser::parse_created(&out))
    }

    async fn create_repository(
        &self,
        options: &CreateRepositoryOptions,
    ) -> AppResult<CreatedRepository> {
        let local_path = options.local_path.as_deref().filter(|_| options.push);
        // Se comprueba antes de crear el remoto para no dejar un repo huérfano en GitHub.
        if let Some(path) = local_path {
            self.ensure_publishable(path).await?;
        }

        let mut command = args(&[
            "repo",
            "create",
            &options.name_with_owner(),
            &format!("--{}", options.visibility.flag()),
        ]);
        if !options.description.is_empty() {
            command.push("--description".into());
            command.push(options.description.clone());
        }
        if local_path.is_none() && options.with_readme {
            command.push("--add-readme".into());
        }
        self.exec(None, command, None, Some(CREATE_TIMEOUT)).await?;

        let full_name = self.full_name(options).await?;
        let repository = self.repository(&full_name).await?;
        if let Some(path) = local_path {
            self.attach_and_push(path, &repository.url).await?;
        }
        Ok(CreatedRepository {
            name_with_owner: repository.name_with_owner,
            url: repository.url,
            pushed: local_path.is_some(),
        })
    }

    async fn mark_notification_read(&self, id: &str) -> AppResult<()> {
        let endpoint = format!("notifications/threads/{id}");
        self.exec(None, args(&["api", "-X", "PATCH", &endpoint]), None, None)
            .await
            .map(drop)
    }

    async fn mark_all_notifications_read(&self) -> AppResult<()> {
        self.exec(
            None,
            args(&["api", "-X", "PUT", "notifications"]),
            None,
            None,
        )
        .await
        .map(drop)
    }

    async fn add_ssh_key(&self, public_key_path: &str, title: &str) -> AppResult<()> {
        self.exec(
            None,
            args(&["ssh-key", "add", public_key_path, "--title", title]),
            None,
            None,
        )
        .await
        .map(drop)
    }
}

/// F-33.4/F-33.5: revisiones de PR con `gh api`, en el `cwd` del repositorio para que `gh` resuelva
/// `{owner}/{repo}`. El cuerpo de la revisión va por stdin, nunca interpolado en los argumentos.
#[async_trait]
impl PullRequestReviewGateway for GhCli {
    async fn review_comments(&self, repo: &str, number: u32) -> AppResult<Vec<PublishedComment>> {
        let out = self
            .exec(
                Some(repo),
                args(&["api", "--paginate", &review::comments_endpoint(number)]),
                None,
                None,
            )
            .await?;
        review::parse_review_comments(&out)
    }

    async fn publish_review(
        &self,
        repo: &str,
        number: u32,
        submission: &ReviewSubmission,
    ) -> AppResult<()> {
        self.exec(
            Some(repo),
            args(&[
                "api",
                "-X",
                "POST",
                &review::reviews_endpoint(number),
                "--input",
                "-",
            ]),
            Some(review::review_payload(submission)),
            None,
        )
        .await
        .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_13_mapea_errores_de_gh_a_codigos_estables() {
        let cases = [
            ("spawn gh ENOENT", "gh.not-installed"),
            (
                "To get started with GitHub CLI, please run: gh auth login",
                "gh.not-authenticated",
            ),
            ("HTTP 401: Bad credentials", "gh.not-authenticated"),
            (
                "fatal: not a git repository (or any parent)",
                "gh.not-a-repository",
            ),
            ("No commits between main and feature/x", "gh.no-commits"),
            (
                "must first push the current branch to a remote, or use the --head flag",
                "gh.no-upstream",
            ),
            (
                "a pull request for branch \"feature/x\" into branch \"main\" already exists",
                "gh.pr-exists",
            ),
            ("no pull requests found for branch", "gh.pr-not-found"),
            (
                "a branch named 'feature/7-x' already exists",
                "gh.branch-exists",
            ),
            ("no such issue: 7", "gh.issue-not-found"),
            (
                "HTTP 403: You need the notifications scope to read notifications",
                "gh.notifications-forbidden",
            ),
            ("Could not resolve host: api.github.com", "gh.network"),
            (
                "HTTP 404: Not Found (https://api.github.com/user/keys)\nThis API operation needs the \"admin:public_key\" scope. To request it, run:  gh auth refresh -h github.com -s admin:public_key",
                "gh.ssh-key-scope",
            ),
            (
                "HTTP 422: Validation Failed (https://api.github.com/user/keys)\nkey is already in use",
                "gh.ssh-key-exists",
            ),
            ("unknown flag: --json", "gh.unsupported"),
            ("algo raro", "gh.failed"),
        ];
        for (stderr, code) in cases {
            assert_eq!(map_gh_error(stderr, 1).code, code, "{stderr}");
        }
        assert_eq!(
            map_gh_error("uno\ndos\n\n", 4).message,
            "dos",
            "el error genérico usa la última línea"
        );
    }

    #[cfg(unix)]
    mod stub {
        use std::path::Path;

        use super::*;

        fn script(dir: &Path, body: &str) -> (Arc<RwLock<String>>, PathBuf) {
            script_named(dir, "gh", body)
        }

        /// Crea un stub ejecutable `dir/name` sin que este proceso lo abra nunca para escribir.
        ///
        /// #257: si escribiéramos el stub aquí, cualquier `fork` de otro hilo de la suite
        /// heredaría el descriptor de escritura hasta su `exec`; mientras tanto, ejecutar el
        /// stub falla con `ETXTBSY` («Text file busy»). Renombrar no ayuda (el inodo es el
        /// mismo) y esperar solo estrecha la ventana. Por eso el texto se escribe en un
        /// fichero fuente que nunca se ejecuta y el ejecutable lo crea `install` en su propio
        /// proceso: ningún hijo nuestro puede heredar un descriptor de escritura sobre él.
        fn script_named(dir: &Path, name: &str, body: &str) -> (Arc<RwLock<String>>, PathBuf) {
            let path = dir.join(name);
            let source = dir.join(format!(".{name}.src"));
            let tmp = dir.join(format!(".{name}.tmp"));
            std::fs::write(&source, format!("#!/bin/sh\n{body}\n")).unwrap();
            let status = std::process::Command::new("install")
                .args(["-m", "755"])
                .arg(&source)
                .arg(&tmp)
                .status()
                .expect("install");
            assert!(status.success(), "install {}", tmp.display());
            // `rename` sustituye de forma atómica un stub anterior con el mismo nombre.
            std::fs::rename(&tmp, &path).unwrap();
            (
                Arc::new(RwLock::new(path.to_string_lossy().into_owned())),
                path,
            )
        }

        /// #257: un stub recién creado se puede ejecutar aunque otros hilos lancen procesos
        /// a la vez (como hace el resto de la suite en paralelo). Antes fallaba con
        /// `ETXTBSY` («Text file busy») varias veces por cada centenar de stubs.
        #[test]
        fn f_13_un_stub_recien_creado_se_ejecuta_aunque_otros_hilos_lancen_procesos() {
            use std::sync::atomic::{AtomicBool, Ordering};

            let stop = Arc::new(AtomicBool::new(false));
            let forkers: Vec<_> = (0..16)
                .map(|_| {
                    let stop = Arc::clone(&stop);
                    std::thread::spawn(move || {
                        while !stop.load(Ordering::Relaxed) {
                            let _ = std::process::Command::new("true").status();
                        }
                    })
                })
                .collect();

            let dir = tempfile::tempdir().unwrap();
            let mut failures = Vec::new();
            for i in 0..200 {
                let (_, path) = script_named(dir.path(), &format!("stub-{i}"), "exit 0");
                if let Err(e) = std::process::Command::new(&path).status() {
                    failures.push(e.to_string());
                }
            }

            stop.store(true, Ordering::Relaxed);
            for forker in forkers {
                forker.join().unwrap();
            }
            assert!(
                failures.is_empty(),
                "{} fallos: {failures:?}",
                failures.len()
            );
        }

        #[tokio::test]
        async fn f_13_1_el_estado_usa_json_y_detecta_sesion() {
            let dir = tempfile::tempdir().unwrap();
            let (path, _) = script(
                dir.path(),
                r#"case "$1 $2" in
  "--version "*) echo "gh version 2.60.1 (2024-10-24)";;
  "auth status") echo '{"hosts":{"github.com":[{"state":"success","active":true,"login":"monalisa","host":"github.com"}]}}';;
esac"#,
            );
            let status = GhCli::with_shared_path(path).status().await.unwrap();
            assert!(status.installed && status.authenticated);
            assert_eq!(status.version.as_deref(), Some("2.60.1 (2024-10-24)"));
            assert_eq!(status.user.as_deref(), Some("monalisa"));
            assert_eq!(status.host.as_deref(), Some("github.com"));
        }

        #[tokio::test]
        async fn f_13_1_sin_sesion_devuelve_guia_no_error() {
            let dir = tempfile::tempdir().unwrap();
            let (path, _) = script(
                dir.path(),
                r#"case "$1 $2" in
  "--version "*) echo "gh version 2.46.0 (2025-12-13)";;
  "auth status") echo "You are not logged in to any GitHub hosts. To log in, run: gh auth login" >&2; exit 1;;
esac"#,
            );
            let status = GhCli::with_shared_path(path).status().await.unwrap();
            assert!(status.installed);
            assert!(!status.authenticated);
            assert!(status.detail.unwrap().contains("gh auth login"));
        }

        #[tokio::test]
        async fn f_32_3_sube_la_clave_publica_con_gh_ssh_key_add() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("args.log");
            let (path, _) = script(
                dir.path(),
                &format!(
                    r#"for a in "$@"; do printf '%s\n' "$a" >> '{}'; done
case "$1 $2" in
  "ssh-key add") [ "$5" = "Clave rota" ] && {{ echo 'HTTP 422: Validation Failed\nkey is already in use' >&2; exit 1; }}; exit 0;;
esac"#,
                    log.display()
                ),
            );
            let client = GhCli::with_shared_path(path);
            client
                .add_ssh_key("/home/ana/.ssh/id ed.pub", "Portátil de Ana")
                .await
                .unwrap();
            let args = std::fs::read_to_string(&log).unwrap();
            assert_eq!(
                args.lines().collect::<Vec<_>>(),
                [
                    "ssh-key",
                    "add",
                    "/home/ana/.ssh/id ed.pub",
                    "--title",
                    "Portátil de Ana"
                ]
            );
            let e = client
                .add_ssh_key("/k.pub", "Clave rota")
                .await
                .unwrap_err();
            assert_eq!(e.code, "gh.ssh-key-exists");
        }

        #[tokio::test]
        async fn f_13_1_el_binario_ausente_se_detecta_sin_romper() {
            let client =
                GhCli::with_shared_path(Arc::new(RwLock::new("/tmp/arka-gh-que-no-existe".into())));
            let status = client.status().await.unwrap();
            assert!(!status.installed);
            assert!(status.detail.unwrap().contains("cli.github.com"));
            let e = client.list_pull_requests(".").await.unwrap_err();
            assert_eq!(e.code, "gh.not-installed");
        }

        #[tokio::test]
        async fn f_13_2_el_stub_lista_prs_y_detalle_sin_red() {
            let dir = tempfile::tempdir().unwrap();
            let (path, _) = script(
                dir.path(),
                r#"case "$1 $2" in
  "pr list") cat <<'JSON'
[{"number":42,"title":"Arregla","author":{"login":"monalisa"},"headRefName":"feature/x","baseRefName":"main","isDraft":false,"url":"https://github.com/o/r/pull/42","updatedAt":"2026-12-05T10:00:00Z","statusCheckRollup":[{"name":"ci","conclusion":"SUCCESS"}]}]
JSON
  ;;
  "pr view") cat <<'JSON'
{"number":42,"title":"Arregla","author":{"login":"monalisa"},"headRefName":"feature/x","baseRefName":"main","url":"https://github.com/o/r/pull/42","body":"Detalle","updatedAt":"2026-12-05T10:00:00Z","statusCheckRollup":[{"name":"ci","conclusion":"SUCCESS"}],"commits":[{"oid":"abc1234","messageHeadline":"Arregla","committedDate":"2026-12-05T09:00:00Z","authors":[{"login":"monalisa"}]}],"additions":2,"deletions":1,"changedFiles":1}
JSON
  ;;
esac"#,
            );
            let gh = GhCli::with_shared_path(path);
            let repo = dir.path().to_string_lossy().into_owned();
            let prs = gh.list_pull_requests(&repo).await.unwrap();
            assert_eq!(prs[0].number, 42);
            assert_eq!(prs[0].checks.state, "success");
            let detail = gh.pull_request(&repo, 42).await.unwrap();
            assert_eq!(detail.body, "Detalle");
            assert_eq!(detail.commits[0].oid, "abc1234");
        }

        #[tokio::test]
        async fn f_13_3_f_13_4_crear_pr_y_checkout_pasan_argumentos_y_stdin() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("args.log");
            let body = dir.path().join("body.txt");
            let (path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$@" >> '{}'
case "$1 $2" in
  "pr create") cat > '{}'; echo "https://github.com/o/r/pull/7";;
  "pr checkout") echo "Switched to branch feature/x";;
  "issue create") cat > '{}'; echo "https://github.com/o/r/issues/9";;
esac"#,
                    log.display(),
                    body.display(),
                    body.display()
                ),
            );
            let gh = GhCli::with_shared_path(path);
            let repo = dir.path().to_string_lossy().into_owned();
            let draft = PullRequestDraft {
                base: "main".into(),
                head: "feature/x".into(),
                title: "Nueva PR".into(),
                body: "Cuerpo de la PR".into(),
                draft: true,
                reviewers: vec!["hubot".into()],
                labels: vec!["bug".into()],
            };
            let created = gh.create_pull_request(&repo, &draft).await.unwrap();
            assert_eq!(created.number, 7);
            assert_eq!(created.url, "https://github.com/o/r/pull/7");
            assert_eq!(std::fs::read_to_string(&body).unwrap(), "Cuerpo de la PR");
            let logged = std::fs::read_to_string(&log).unwrap();
            let line = logged.lines().find(|l| l.starts_with("pr create")).unwrap();
            assert!(line.contains("--base main"), "{line}");
            assert!(line.contains("--head feature/x"), "{line}");
            assert!(line.contains("--title Nueva PR"), "{line}");
            assert!(line.contains("--body-file -"), "{line}");
            assert!(line.contains("--draft"), "{line}");
            assert!(line.contains("--reviewer hubot"), "{line}");
            assert!(line.contains("--label bug"), "{line}");

            gh.checkout_pull_request(&repo, 7).await.unwrap();
            assert!(
                std::fs::read_to_string(&log)
                    .unwrap()
                    .lines()
                    .any(|l| l == "pr checkout 7")
            );

            let issue = IssueDraft {
                title: "Fallo".into(),
                body: "detalle".into(),
                labels: vec!["bug".into()],
                assignees: vec!["monalisa".into()],
            };
            let created = gh.create_issue(&repo, &issue).await.unwrap();
            assert_eq!(created.number, 9);
            let logged = std::fs::read_to_string(&log).unwrap();
            let line = logged
                .lines()
                .find(|l| l.starts_with("issue create"))
                .unwrap();
            assert!(line.contains("--assignee monalisa"), "{line}");
        }

        #[tokio::test]
        async fn f_13_3_el_stub_propaga_errores_comprensibles() {
            let dir = tempfile::tempdir().unwrap();
            let (path, _) = script(
                dir.path(),
                r#"echo "a pull request for branch \"x\" into branch \"main\" already exists" >&2; exit 1"#,
            );
            let gh = GhCli::with_shared_path(path);
            let repo = dir.path().to_string_lossy().into_owned();
            let draft = PullRequestDraft {
                base: "main".into(),
                head: "x".into(),
                title: "t".into(),
                body: String::new(),
                draft: false,
                reviewers: vec![],
                labels: vec![],
            };
            let e = gh.create_pull_request(&repo, &draft).await.unwrap_err();
            assert_eq!(e.code, "gh.pr-exists");
            assert!(e.message.contains("Ya existe"));
        }

        #[tokio::test]
        async fn f_13_5_el_stub_ve_una_issue_y_crea_la_rama_con_gh() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("gh.log");
            let (gh_path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$@" >> '{}'
case "$1 $2" in
  "issue view") echo '{{"number":7,"title":"Bug","author":{{"login":"hubot"}},"url":"https://github.com/o/r/issues/7","body":"Cuerpo","labels":[{{"name":"bug"}}],"assignees":[{{"login":"monalisa"}}]}}';;
  "issue develop") echo "Created branch";;
esac"#,
                    log.display()
                ),
            );
            let (git_path, _) = script_named(
                dir.path(),
                "git",
                r#"case "$*" in
  *"status --porcelain"*) exit 0;;
  *) echo "git $*" >> "${0%/*}/git.log";;
esac"#,
            );
            let gh = GhCli::with_shared_path(gh_path).with_git(GitRunner::with_git_path(git_path));
            let repo = dir.path().to_string_lossy().into_owned();

            let detail = gh.issue(&repo, 7).await.unwrap();
            assert_eq!(detail.body, "Cuerpo");
            assert_eq!(detail.issue.labels, ["bug"]);

            gh.create_issue_branch(&repo, 7, "feature/7-bug", "develop")
                .await
                .unwrap();
            let calls = std::fs::read_to_string(&log).unwrap();
            assert!(
                calls
                    .lines()
                    .any(|l| l == "issue develop 7 --name feature/7-bug --base develop --checkout"),
                "{calls}"
            );
        }

        #[tokio::test]
        async fn f_13_5_la_rama_exige_arbol_limpio_y_mapea_conflictos() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("gh.log");
            let (gh_path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$@" >> '{}'
echo "a branch named 'feature/7-bug' already exists" >&2
exit 1"#,
                    log.display()
                ),
            );
            let (git_path, _) = script_named(
                dir.path(),
                "git",
                r#"case "$*" in
  *"status --porcelain"*) echo " M archivo";;
esac"#,
            );
            let gh = GhCli::with_shared_path(gh_path).with_git(GitRunner::with_git_path(git_path));
            let repo = dir.path().to_string_lossy().into_owned();
            let e = gh
                .create_issue_branch(&repo, 7, "feature/7-bug", "develop")
                .await
                .unwrap_err();
            assert_eq!(e.code, "gh.dirty-tree");
            assert!(!log.exists(), "no se debe llamar a gh con el árbol sucio");

            let (gh_path, _) = script(
                dir.path(),
                r#"echo "a branch named 'feature/7-bug' already exists" >&2
exit 1"#,
            );
            let (git_path, _) = script_named(
                dir.path(),
                "git",
                r#"case "$*" in *"status --porcelain"*) exit 0;; esac"#,
            );
            let gh = GhCli::with_shared_path(gh_path).with_git(GitRunner::with_git_path(git_path));
            let e = gh
                .create_issue_branch(&repo, 7, "feature/7-bug", "develop")
                .await
                .unwrap_err();
            assert_eq!(e.code, "gh.branch-exists");
        }

        #[tokio::test]
        async fn f_13_5_si_gh_no_admite_issue_develop_se_usa_git() {
            let dir = tempfile::tempdir().unwrap();
            let git_log = dir.path().join("git.log");
            let (gh_path, _) = script(
                dir.path(),
                r#"echo "unknown command \"develop\" for \"gh issue\"" >&2
exit 1"#,
            );
            let (git_path, _) = script_named(
                dir.path(),
                "git",
                &format!(
                    r#"case "$*" in
  *"status --porcelain"*) exit 0;;
  *) echo "$*" >> '{}';;
esac"#,
                    git_log.display()
                ),
            );
            let gh = GhCli::with_shared_path(gh_path).with_git(GitRunner::with_git_path(git_path));
            let repo = dir.path().to_string_lossy().into_owned();
            gh.create_issue_branch(&repo, 7, "feature/7-bug", "develop")
                .await
                .unwrap();
            let calls = std::fs::read_to_string(&git_log).unwrap();
            assert!(calls.contains("switch -c feature/7-bug develop"), "{calls}");
        }

        #[tokio::test]
        async fn f_13_1_el_stub_lista_y_marca_notificaciones() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("gh.log");
            let (path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$@" >> '{}'
case "$1 $2" in
  "api notifications?all=true&per_page=50") cat <<'JSON'
[{{"id":"101","unread":true,"reason":"review_requested","updated_at":"2026-12-05T10:00:00Z","subject":{{"title":"Arregla el login","url":"https://api.github.com/repos/o/r/pulls/42","type":"PullRequest"}},"repository":{{"full_name":"o/r","html_url":"https://github.com/o/r"}}}}]
JSON
  ;;
  "api notifications?all=false&per_page=50") cat <<'JSON'
[{{"id":"101","unread":true,"reason":"review_requested","updated_at":"2026-12-05T10:00:00Z","subject":{{"title":"Arregla el login","url":"https://api.github.com/repos/o/r/pulls/42","type":"PullRequest"}},"repository":{{"full_name":"o/r","html_url":"https://github.com/o/r"}}}}]
JSON
  ;;
  "api -X") exit 0;;
esac"#,
                    log.display()
                ),
            );
            let gh = GhCli::with_shared_path(path);
            let all = gh.list_notifications(true).await.unwrap();
            assert_eq!(all[0].id, "101");
            assert_eq!(all[0].url, "https://github.com/o/r/pull/42");
            let unread = gh.list_notifications(false).await.unwrap();
            assert_eq!(unread.len(), 1);

            gh.mark_notification_read("101").await.unwrap();
            gh.mark_all_notifications_read().await.unwrap();
            let calls = std::fs::read_to_string(&log).unwrap();
            assert!(
                calls
                    .lines()
                    .any(|l| l == "api -X PATCH notifications/threads/101"),
                "{calls}"
            );
            assert!(
                calls.lines().any(|l| l == "api -X PUT notifications"),
                "{calls}"
            );
            assert!(
                calls
                    .lines()
                    .any(|l| l == "api notifications?all=false&per_page=50"),
                "{calls}"
            );
        }

        #[tokio::test]
        async fn f_13_1_sin_permiso_de_notificaciones_se_explica_el_scope() {
            let dir = tempfile::tempdir().unwrap();
            let (path, _) = script(
                dir.path(),
                r#"echo "HTTP 403: You need the notifications scope to read notifications" >&2
exit 1"#,
            );
            let gh = GhCli::with_shared_path(path);
            let e = gh.list_notifications(false).await.unwrap_err();
            assert_eq!(e.code, "gh.notifications-forbidden");
            assert!(e.message.contains("gh auth refresh -s notifications"));
        }

        #[tokio::test]
        async fn f_12_7_la_pr_actual_es_la_abierta_de_la_rama() {
            for (reply, expected) in [
                (r#"echo '{"number":120,"state":"OPEN"}'"#, Some(120)),
                (r#"echo '{"number":7,"state":"MERGED"}'"#, None),
                (
                    r#"echo 'no pull requests found for branch "x"' >&2; exit 1"#,
                    None,
                ),
            ] {
                let dir = tempfile::tempdir().unwrap();
                let body = format!(
                    r#"case "$*" in "pr view --json number,state") {reply};; *) exit 9;; esac"#
                );
                let (path, _) = script(dir.path(), &body);
                let gh = GhCli::with_shared_path(path);
                let repo = dir.path().to_string_lossy().to_string();
                assert_eq!(gh.current_pull_request(&repo).await.unwrap(), expected);
            }
        }

        #[tokio::test]
        async fn f_13_6_el_stub_lista_repositorios_y_owners() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("gh.log");
            let (path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$@" >> '{}'
case "$1 $2" in
  "repo list") cat <<'JSON'
[{{"name":"arka-git","nameWithOwner":"josAlba/arka-git","owner":{{"login":"josAlba"}},"description":"Cliente git","url":"https://github.com/josAlba/arka-git","sshUrl":"git@github.com:josAlba/arka-git.git","isPrivate":true,"updatedAt":"2026-12-05T10:00:00Z","primaryLanguage":{{"name":"Rust"}}}}]
JSON
  ;;
  "api user") echo "monalisa";;
  "api user/orgs") echo "Arka-Labs";;
esac"#,
                    log.display()
                ),
            );
            let gh = GhCli::with_shared_path(path);
            let repos = gh.list_own_repositories(None, 50).await.unwrap();
            assert_eq!(repos[0].name_with_owner, "josAlba/arka-git");
            assert_eq!(repos[0].language.as_deref(), Some("Rust"));
            assert_eq!(repos[0].clone_url, "git@github.com:josAlba/arka-git.git");

            let org_repos = gh
                .list_own_repositories(Some("Arka-Labs"), 10)
                .await
                .unwrap();
            assert_eq!(org_repos.len(), 1);
            assert_eq!(gh.list_owners().await.unwrap(), ["monalisa", "Arka-Labs"]);

            let calls = std::fs::read_to_string(&log).unwrap();
            assert!(
                calls
                    .lines()
                    .any(|l| l.starts_with("repo list Arka-Labs --limit 10")),
                "{calls}"
            );
            assert!(
                calls.lines().any(|l| l == "api user/orgs --jq .[].login"),
                "{calls}"
            );
        }

        #[tokio::test]
        async fn f_01_3_crea_un_repositorio_vacio_con_readme_y_descripcion() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("gh.log");
            let (path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$@" >> '{}'
case "$1 $2" in
  "repo create") echo "✓ Created repository monalisa/demo on GitHub";;
  "repo view") echo '{{"name":"demo","nameWithOwner":"monalisa/demo","owner":{{"login":"monalisa"}},"url":"https://github.com/monalisa/demo","sshUrl":"git@github.com:monalisa/demo.git","isPrivate":true,"updatedAt":"2026-12-05T10:00:00Z"}}';;
esac"#,
                    log.display()
                ),
            );
            let gh = GhCli::with_shared_path(path);
            let options = CreateRepositoryOptions::validated(
                "monalisa", "demo", "Demo", true, true, None, false,
            )
            .unwrap();
            let created = gh.create_repository(&options).await.unwrap();
            assert_eq!(created.name_with_owner, "monalisa/demo");
            assert_eq!(created.url, "https://github.com/monalisa/demo");
            assert!(!created.pushed);
            let calls = std::fs::read_to_string(&log).unwrap();
            let line = calls
                .lines()
                .find(|l| l.starts_with("repo create"))
                .unwrap();
            assert_eq!(
                line,
                "repo create monalisa/demo --private --description Demo --add-readme"
            );
            assert!(
                calls
                    .lines()
                    .any(|l| l.starts_with("repo view monalisa/demo"))
            );
        }

        #[tokio::test]
        async fn f_01_3_publica_una_carpeta_local_con_el_git_configurado() {
            let dir = tempfile::tempdir().unwrap();
            let gh_log = dir.path().join("gh.log");
            let git_log = dir.path().join("git.log");
            let (gh_path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$@" >> '{}'
case "$1 $2" in
  "repo create") echo "✓ Created repository monalisa/demo on GitHub";;
  "repo view") echo '{{"name":"demo","nameWithOwner":"monalisa/demo","owner":{{"login":"monalisa"}},"url":"https://github.com/monalisa/demo","sshUrl":"git@github.com:monalisa/demo.git","isPrivate":false,"updatedAt":"2026-12-05T10:00:00Z"}}';;
esac"#,
                    gh_log.display()
                ),
            );
            let (git_path, _) = script_named(
                dir.path(),
                "git",
                &format!(
                    r#"case "$*" in
  *"remote get-url origin"*) exit 1;;
  *) echo "$*" >> '{}';;
esac"#,
                    git_log.display()
                ),
            );
            let local = dir.path().join("demo");
            std::fs::create_dir_all(&local).unwrap();
            let gh = GhCli::with_shared_path(gh_path).with_git(GitRunner::with_git_path(git_path));
            let options = CreateRepositoryOptions::validated(
                "monalisa",
                "demo",
                "",
                false,
                false,
                Some(local.to_string_lossy().as_ref()),
                true,
            )
            .unwrap();
            let created = gh.create_repository(&options).await.unwrap();
            assert!(created.pushed);
            let gh_calls = std::fs::read_to_string(&gh_log).unwrap();
            let line = gh_calls
                .lines()
                .find(|l| l.starts_with("repo create"))
                .unwrap();
            assert_eq!(line, "repo create monalisa/demo --public");
            let git_calls = std::fs::read_to_string(&git_log).unwrap();
            assert!(
                git_calls
                    .lines()
                    .any(|l| l.ends_with("remote add origin https://github.com/monalisa/demo")),
                "{git_calls}"
            );
            assert!(
                git_calls
                    .lines()
                    .any(|l| l.ends_with("push -u origin HEAD")),
                "{git_calls}"
            );
        }

        #[tokio::test]
        async fn f_01_3_un_origin_existente_impide_crear_y_publicar() {
            let dir = tempfile::tempdir().unwrap();
            let gh_log = dir.path().join("gh.log");
            let (gh_path, _) = script(
                dir.path(),
                &format!(r#"echo "$@" >> '{}'"#, gh_log.display()),
            );
            let (git_path, _) = script_named(
                dir.path(),
                "git",
                r#"case "$*" in *"remote get-url origin"*) echo "git@github.com:o/old.git";; esac"#,
            );
            let local = dir.path().join("demo");
            std::fs::create_dir_all(&local).unwrap();
            let gh = GhCli::with_shared_path(gh_path).with_git(GitRunner::with_git_path(git_path));
            let options = CreateRepositoryOptions::validated(
                "monalisa",
                "demo",
                "",
                false,
                false,
                Some(local.to_string_lossy().as_ref()),
                true,
            )
            .unwrap();
            let e = gh.create_repository(&options).await.unwrap_err();
            assert_eq!(e.code, "gh.remote-exists");
            assert!(e.message.contains("origin"));
            assert!(
                !gh_log.exists() || std::fs::read_to_string(&gh_log).unwrap().is_empty(),
                "no se debe llamar a gh si el remoto local ya existe"
            );
        }

        #[tokio::test]
        async fn f_01_3_una_carpeta_sin_commits_no_crea_el_remoto() {
            let dir = tempfile::tempdir().unwrap();
            let gh_log = dir.path().join("gh.log");
            let (gh_path, _) = script(
                dir.path(),
                &format!(r#"echo "$@" >> '{}'"#, gh_log.display()),
            );
            let (git_path, _) = script_named(
                dir.path(),
                "git",
                r#"case "$*" in *"rev-parse --verify HEAD"*) exit 1;; *) exit 0;; esac"#,
            );
            let gh = GhCli::with_shared_path(gh_path).with_git(GitRunner::with_git_path(git_path));
            let options = CreateRepositoryOptions::validated(
                "monalisa",
                "demo",
                "",
                false,
                false,
                Some(dir.path().to_string_lossy().as_ref()),
                true,
            )
            .unwrap();
            let e = gh.create_repository(&options).await.unwrap_err();
            assert_eq!(e.code, "gh.no-commits");
            assert!(
                !gh_log.exists() || std::fs::read_to_string(&gh_log).unwrap().is_empty(),
                "no se debe crear el repositorio remoto sin commits locales"
            );
        }

        #[tokio::test]
        async fn el_timeout_y_la_salida_invalida_se_mapean() {
            let dir = tempfile::tempdir().unwrap();
            let (path, _) = script(dir.path(), r#"echo "no es json""#);
            let gh = GhCli::with_shared_path(path).with_timeout(Duration::from_secs(2));
            let repo = dir.path().to_string_lossy().into_owned();
            let e = gh.list_pull_requests(&repo).await.unwrap_err();
            assert_eq!(e.code, "gh.invalid-output");
        }

        #[tokio::test]
        async fn f_15_gh_audita_sus_comandos_con_origen_y_salida() {
            use arka_core::audit::application::ports::AuditTrail;

            let dir = tempfile::tempdir().unwrap();
            let (path, _) = script(dir.path(), r#"echo "gh version 2.60.1""#);
            let log = Arc::new(crate::audit::AuditLog::new(10));
            let gh = GhCli::with_shared_path(path).with_audit(log.hook());
            let repo = dir.path().to_string_lossy().into_owned();
            gh.exec(Some(&repo), args(&["--version"]), None, None)
                .await
                .unwrap();

            let entries = log.list(&Default::default());
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].origin, AuditOrigin::Gh);
            assert_eq!(entries[0].args, ["--version"]);
            assert_eq!(entries[0].cwd.as_deref(), Some(repo.as_str()));
            assert!(entries[0].summary.contains("gh version"), "{entries:?}");
        }

        #[tokio::test]
        async fn f_33_publica_la_revision_por_stdin_y_lee_comentarios_en_el_repo() {
            use arka_contract::ReviewSideDto;
            use arka_core::review::application::SubmissionComment;

            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("gh.log");
            let input = dir.path().join("input.json");
            let (path, _) = script(
                dir.path(),
                &format!(
                    r#"echo "$PWD|$@" >> '{}'
case "$*" in
  *"--input -"*) cat > '{}'; echo '{{"id":1}}';;
  *comments*) echo '[{{"id":5,"path":"a.rs","line":2,"original_line":2,"side":"RIGHT","body":"b","user":{{"login":"luis"}},"original_commit_id":"abc"}}]';;
esac"#,
                    log.display(),
                    input.display()
                ),
            );
            let gh = GhCli::with_shared_path(path);
            let repo = dir.path().to_string_lossy().into_owned();
            let comments = gh.review_comments(&repo, 7).await.unwrap();
            assert_eq!(comments[0].author, "luis");
            gh.publish_review(
                &repo,
                7,
                &ReviewSubmission {
                    commit_id: "abc".into(),
                    body: String::new(),
                    comments: vec![SubmissionComment {
                        path: "a.rs".into(),
                        line: 2,
                        side: ReviewSideDto::Right,
                        body: "x; rm -rf /".into(),
                    }],
                },
            )
            .await
            .unwrap();
            let calls = std::fs::read_to_string(&log).unwrap();
            let canonical = std::fs::canonicalize(dir.path()).unwrap();
            assert!(
                calls.contains(&format!(
                    "{}|api --paginate repos/{{owner}}/{{repo}}/pulls/7/comments?per_page=100",
                    canonical.display()
                )),
                "{calls}"
            );
            assert!(
                calls.contains("api -X POST repos/{owner}/{repo}/pulls/7/reviews --input -"),
                "{calls}"
            );
            assert!(
                !calls.contains("rm -rf"),
                "el cuerpo no va en los argumentos"
            );
            let sent: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&input).unwrap()).unwrap();
            assert_eq!(sent["event"], "COMMENT");
            assert_eq!(sent["comments"][0]["body"], "x; rm -rf /");
        }
    }
}
