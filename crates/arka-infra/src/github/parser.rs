//! Parseo tolerante de la salida `--json` de `gh` (capa anticorrupción, ADR-0005).
//!
//! Los campos desconocidos se ignoran y los ausentes toman valores neutros: una versión nueva de
//! `gh` no debe romper la vista por añadir datos, pero un JSON que no es una lista/objeto sí es un
//! error estable (`gh.invalid-output`).

use arka_core::github::domain::{
    CheckSummary, CreatedItem, Issue, IssueDetail, Notification, PullRequest, PullRequestCheck,
    PullRequestCommit, PullRequestDetail, RemoteRepository,
};
use arka_core::shared::AppResult;
use serde_json::Value;

fn invalid(detail: &str) -> arka_core::shared::DomainError {
    arka_core::shared::DomainError::new(
        "gh.invalid-output",
        format!("gh devolvió una respuesta inesperada: {detail}"),
    )
}

fn parse_json(raw: &str) -> AppResult<Value> {
    serde_json::from_str(raw.trim()).map_err(|e| invalid(&e.to_string()))
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn number(value: &Value, key: &str) -> u32 {
    value
        .get(key)
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .unwrap_or_default()
        .try_into()
        .unwrap_or(u32::MAX)
}

/// Nombres de una lista de objetos (`labels`, `reviewRequests`, `assignees`).
fn names(value: Option<&Value>, keys: &[&str]) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let found = keys.iter().find_map(|k| text(item, k));
        if let Some(name) = found
            && !out.iter().any(|n| n.eq_ignore_ascii_case(&name))
        {
            out.push(name);
        }
    }
    out
}

fn author(value: &Value) -> String {
    value
        .get("author")
        .and_then(|a| text(a, "login").or_else(|| text(a, "name")))
        .or_else(|| text(value, "author"))
        .unwrap_or_default()
}

/// Traduce el estado crudo de GitHub Actions/Status API a nuestros cinco estados.
pub fn check_state(raw: &str) -> &'static str {
    match raw.to_ascii_uppercase().as_str() {
        "SUCCESS" | "PASSED" => "success",
        "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "CANCELED" | "ACTION_REQUIRED"
        | "STARTUP_FAILURE" => "failure",
        "PENDING" | "IN_PROGRESS" | "QUEUED" | "REQUESTED" | "WAITING" | "EXPECTED" => "pending",
        "SKIPPED" => "skipped",
        "NEUTRAL" | "STALE" => "neutral",
        _ => "neutral",
    }
}

fn check_from_value(item: &Value) -> PullRequestCheck {
    let raw = item
        .get("conclusion")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| item.get("state").and_then(Value::as_str))
        .or_else(|| item.get("status").and_then(Value::as_str))
        .unwrap_or_default();
    PullRequestCheck {
        name: text(item, "name")
            .or_else(|| text(item, "context"))
            .or_else(|| text(item, "title"))
            .unwrap_or_else(|| "check".into()),
        state: check_state(raw).into(),
        url: text(item, "detailsUrl").or_else(|| text(item, "targetUrl")),
        description: text(item, "description").or_else(|| text(item, "text")),
    }
}

fn checks(value: Option<&Value>) -> (CheckSummary, Vec<PullRequestCheck>) {
    let items = match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(check_from_value)
            .collect::<Vec<PullRequestCheck>>(),
        _ => Vec::new(),
    };
    let mut summary = CheckSummary::none();
    summary.total = items.len().try_into().unwrap_or(u32::MAX);
    for item in &items {
        match item.state.as_str() {
            "success" => summary.passed += 1,
            "failure" => summary.failed += 1,
            "pending" => summary.pending += 1,
            _ => {}
        }
    }
    summary.state = if summary.failed > 0 {
        "failure"
    } else if summary.pending > 0 {
        "pending"
    } else if summary.passed > 0 {
        "success"
    } else if summary.total > 0 {
        "neutral"
    } else {
        "none"
    }
    .into();
    (summary, items)
}

fn pull_request(value: &Value) -> PullRequest {
    let (checks, _) = checks(value.get("statusCheckRollup"));
    PullRequest {
        number: number(value, "number"),
        title: text(value, "title").unwrap_or_default(),
        author: author(value),
        author_avatar: value.get("author").and_then(|a| {
            text(a, "avatarUrl")
                .or_else(|| text(a, "avatar_url"))
                .or_else(|| a.pointer("/links/avatar/href")?.as_str().map(str::to_owned))
        }),
        author_email: value.get("author").and_then(|a| text(a, "email")),
        head_ref: text(value, "headRefName").unwrap_or_default(),
        base_ref: text(value, "baseRefName").unwrap_or_default(),
        is_draft: value
            .get("isDraft")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        url: text(value, "url").unwrap_or_default(),
        labels: names(value.get("labels"), &["name"]),
        reviewers: names(value.get("reviewRequests"), &["login", "name", "slug"]),
        review_decision: text(value, "reviewDecision"),
        updated_at: text(value, "updatedAt")
            .or_else(|| text(value, "updated_at"))
            .unwrap_or_default(),
        checks,
    }
}

/// `gh pr list --json …`.
pub fn parse_pull_requests(raw: &str) -> AppResult<Vec<PullRequest>> {
    let value = parse_json(raw)?;
    match value {
        Value::Array(items) => Ok(items.iter().map(pull_request).collect()),
        Value::Null => Ok(Vec::new()),
        _ => Err(invalid("se esperaba una lista de PRs")),
    }
}

fn commit(value: &Value) -> PullRequestCommit {
    let message = text(value, "messageHeadline")
        .or_else(|| text(value, "message"))
        .unwrap_or_default();
    let author = value
        .get("authors")
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .and_then(|a| text(a, "name").or_else(|| text(a, "login")))
        .or_else(|| Some(author(value)));
    PullRequestCommit {
        oid: text(value, "oid").unwrap_or_default(),
        message,
        author: author.unwrap_or_default(),
        date: text(value, "committedDate")
            .or_else(|| text(value, "authoredDate"))
            .unwrap_or_default(),
    }
}

/// `gh pr view <n> --json …`.
pub fn parse_pull_request_detail(raw: &str) -> AppResult<PullRequestDetail> {
    let value = parse_json(raw)?;
    if !value.is_object() {
        return Err(invalid("se esperaba el detalle de una PR"));
    }
    let (_, check_list) = checks(value.get("statusCheckRollup"));
    let commits = value
        .get("commits")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(commit).collect())
        .unwrap_or_default();
    let changed_files = value
        .get("changedFiles")
        .and_then(Value::as_u64)
        .map(|n| n as u32)
        .or_else(|| {
            value
                .get("files")
                .and_then(Value::as_array)
                .map(|f| f.len() as u32)
        })
        .unwrap_or_default();
    Ok(PullRequestDetail {
        pull_request: pull_request(&value),
        body: text(&value, "body").unwrap_or_default(),
        checks: check_list,
        commits,
        mergeable: text(&value, "mergeable"),
        additions: number(&value, "additions"),
        deletions: number(&value, "deletions"),
        changed_files,
    })
}

fn issue(value: &Value) -> Issue {
    Issue {
        number: number(value, "number"),
        title: text(value, "title").unwrap_or_default(),
        author: author(value),
        author_avatar: value.get("author").and_then(|a| {
            text(a, "avatarUrl")
                .or_else(|| text(a, "avatar_url"))
                .or_else(|| a.pointer("/links/avatar/href")?.as_str().map(str::to_owned))
        }),
        author_email: value.get("author").and_then(|a| text(a, "email")),
        url: text(value, "url").unwrap_or_default(),
        updated_at: text(value, "updatedAt").unwrap_or_default(),
        labels: names(value.get("labels"), &["name"]),
        assignees: names(value.get("assignees"), &["login", "name"]),
    }
}

/// `gh issue list --json …`.
pub fn parse_issues(raw: &str) -> AppResult<Vec<Issue>> {
    let value = parse_json(raw)?;
    let items = match value {
        Value::Array(items) => items,
        Value::Null => return Ok(Vec::new()),
        _ => return Err(invalid("se esperaba una lista de issues")),
    };
    Ok(items.iter().map(issue).collect())
}

/// `gh issue view <n> --json …`.
pub fn parse_issue_detail(raw: &str) -> AppResult<IssueDetail> {
    let value = parse_json(raw)?;
    if !value.is_object() {
        return Err(invalid("se esperaba el detalle de una issue"));
    }
    Ok(IssueDetail {
        issue: issue(&value),
        body: text(&value, "body").unwrap_or_default(),
    })
}

/// URL impresa por `gh pr create` / `gh issue create` (`https://…/pull/42`).
pub fn parse_created(stdout: &str) -> CreatedItem {
    let url = stdout
        .split_whitespace()
        .find(|s| s.starts_with("https://") || s.starts_with("http://"))
        .map(|s| s.trim_end_matches(['.', ',', ')']).to_string())
        .unwrap_or_default();
    let number = url
        .rsplit(['/', '='])
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_default();
    CreatedItem { number, url }
}

fn repository(value: &Value) -> RemoteRepository {
    let owner = value
        .get("owner")
        .and_then(|o| text(o, "login").or_else(|| text(o, "name")))
        .or_else(|| text(value, "owner"))
        .unwrap_or_default();
    let name = text(value, "name").unwrap_or_default();
    let name_with_owner = text(value, "nameWithOwner")
        .or_else(|| text(value, "name_with_owner"))
        .unwrap_or_else(|| {
            if owner.is_empty() {
                name.clone()
            } else {
                format!("{owner}/{name}")
            }
        });
    let owner = if owner.is_empty() {
        name_with_owner
            .split_once('/')
            .map(|(owner, _)| owner.to_string())
            .unwrap_or_default()
    } else {
        owner
    };
    let language = value
        .get("primaryLanguage")
        .and_then(|l| {
            text(l, "name")
                .or_else(|| text(l, "id"))
                .or_else(|| l.as_str().map(str::to_string))
        })
        .or_else(|| text(value, "language"));
    let url = text(value, "url").unwrap_or_default();
    let clone_url = text(value, "sshUrl")
        .or_else(|| text(value, "cloneUrl"))
        .unwrap_or_else(|| url.clone());
    RemoteRepository {
        name,
        name_with_owner,
        owner,
        description: text(value, "description"),
        url,
        clone_url,
        is_private: value
            .get("isPrivate")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        updated_at: text(value, "updatedAt")
            .or_else(|| text(value, "updated_at"))
            .unwrap_or_default(),
        language,
    }
}

/// `gh repo list --json …`.
pub fn parse_repositories(raw: &str) -> AppResult<Vec<RemoteRepository>> {
    let value = parse_json(raw)?;
    match value {
        Value::Array(items) => Ok(items.iter().map(repository).collect()),
        Value::Null => Ok(Vec::new()),
        _ => Err(invalid("se esperaba una lista de repositorios")),
    }
}

/// `gh repo view <owner/repo> --json …` (respuesta de un único repositorio).
pub fn parse_repository(raw: &str) -> AppResult<RemoteRepository> {
    let value = parse_json(raw)?;
    if !value.is_object() {
        return Err(invalid("se esperaba el detalle de un repositorio"));
    }
    Ok(repository(&value))
}

/// Salida de `gh api user --jq .login` y `gh api user/orgs --jq .[].login`.
pub fn parse_owners(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |login: String| {
        let login = login.trim().to_string();
        if !login.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&login)) {
            out.push(login);
        }
    };
    if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw.trim()) {
        for item in items {
            let login = text(&item, "login")
                .or_else(|| item.as_str().map(str::to_string))
                .unwrap_or_default();
            push(login);
        }
        return out;
    }
    for line in raw.lines() {
        push(line.to_string());
    }
    out
}

fn id_text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_default()
}

/// Convierte una ruta de la API (`repos/o/r/pulls/42`) en su equivalente web.
fn subject_web_path(rest: &str) -> Option<String> {
    let mut segments = rest.split('/');
    let kind = segments.next()?;
    let id = segments.next().unwrap_or_default();
    let path = match kind {
        "pulls" if !id.is_empty() => format!("pull/{id}"),
        "issues" if !id.is_empty() => format!("issues/{id}"),
        "commits" if !id.is_empty() => format!("commit/{id}"),
        "discussions" if !id.is_empty() => format!("discussions/{id}"),
        "releases" => "releases".to_string(),
        _ => return None,
    };
    Some(path)
}

/// URL web del hilo. La API entrega URLs `api.github.com`; nunca abrimos esas en el navegador.
fn notification_web_url(subject_url: &str, repo_html_url: &str) -> String {
    if let Some(rest) = subject_url.strip_prefix("https://api.github.com/repos/") {
        let mut parts = rest.splitn(3, '/');
        if let (Some(owner), Some(repo), Some(path)) = (parts.next(), parts.next(), parts.next())
            && let Some(web) = subject_web_path(path)
        {
            return format!("https://github.com/{owner}/{repo}/{web}");
        }
        if let (Some(owner), Some(repo)) = (rest.split('/').next(), rest.split('/').nth(1)) {
            return format!("https://github.com/{owner}/{repo}");
        }
    }
    if subject_url.starts_with("https://github.com/") {
        return subject_url.to_string();
    }
    repo_html_url.trim_end_matches('/').to_string()
}

fn notification(value: &Value) -> Notification {
    let subject = value.get("subject").unwrap_or(&Value::Null);
    let repository = value.get("repository").unwrap_or(&Value::Null);
    let subject_url = text(subject, "url").unwrap_or_default();
    let repo_html_url = text(repository, "html_url")
        .or_else(|| text(repository, "htmlUrl"))
        .unwrap_or_default();
    let full_name = text(repository, "full_name")
        .or_else(|| text(repository, "fullName"))
        .or_else(|| text(repository, "nameWithOwner"))
        .unwrap_or_else(|| {
            subject_url
                .strip_prefix("https://api.github.com/repos/")
                .and_then(|rest| {
                    let mut parts = rest.split('/');
                    Some(format!("{}/{}", parts.next()?, parts.next()?))
                })
                .unwrap_or_default()
        });
    Notification {
        id: id_text(value, "id"),
        reason: text(value, "reason").unwrap_or_default(),
        title: text(subject, "title").unwrap_or_default(),
        item_type: text(subject, "type").unwrap_or_default(),
        url: notification_web_url(&subject_url, &repo_html_url),
        repository: full_name,
        unread: value
            .get("unread")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        updated_at: text(value, "updated_at")
            .or_else(|| text(value, "updatedAt"))
            .unwrap_or_default(),
    }
}

/// `gh api notifications` (lista de hilos de la API REST de GitHub).
pub fn parse_notifications(raw: &str) -> AppResult<Vec<Notification>> {
    let value = parse_json(raw)?;
    match value {
        Value::Array(items) => Ok(items.iter().map(notification).collect()),
        Value::Null => Ok(Vec::new()),
        _ => Err(invalid("se esperaba una lista de notificaciones")),
    }
}

/// Primera cuenta activa de `gh auth status --json hosts`.
pub fn parse_auth_json(raw: &str) -> Option<(String, String)> {
    let value: Value = serde_json::from_str(raw.trim()).ok()?;
    let hosts = value.get("hosts")?.as_object()?;
    for (host, accounts) in hosts {
        let Some(accounts) = accounts.as_array() else {
            continue;
        };
        let account = accounts
            .iter()
            .find(|a| a.get("active").and_then(Value::as_bool).unwrap_or(false))
            .or_else(|| accounts.first())?;
        if let Some(login) = text(account, "login") {
            return Some((host.clone(), login));
        }
    }
    None
}

/// Salida de texto de `gh auth status --hostname github.com` (gh < 2.58).
pub fn parse_auth_text(raw: &str) -> Option<(String, String)> {
    for line in raw.lines() {
        let clean: String = line
            .chars()
            .filter(|c| !matches!(c, '✓' | '✗' | '×' | '!' | '✔' | '✘'))
            .collect();
        let lower = clean.to_ascii_lowercase();
        let Some(pos) = lower.find("logged in to ") else {
            continue;
        };
        let rest = clean[pos + "logged in to ".len()..].trim();
        let mut tokens = rest.split_whitespace();
        let host = tokens.next()?.trim_end_matches([':', ',']).to_string();
        let mut user = None;
        if let Some(pos) = rest.to_ascii_lowercase().find(" account ") {
            user = rest[pos + " account ".len()..]
                .split_whitespace()
                .next()
                .map(str::to_string);
        }
        if user.is_none()
            && let Some(pos) = rest.to_ascii_lowercase().find(" as ")
        {
            user = rest[pos + " as ".len()..]
                .split_whitespace()
                .next()
                .map(str::to_string);
        }
        if let Some(user) = user {
            let user = user.trim_matches(['(', ')', ',', ';']).to_string();
            if !user.is_empty() {
                return Some((host, user));
            }
        }
    }
    None
}

/// ¿La salida de `gh auth status` dice explícitamente que no hay sesión?
pub fn says_not_logged_in(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.contains("not logged in")
        || lower.contains("no accounts")
        || lower.contains("gh auth login")
        || lower.contains("authentication required")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PR_LIST: &str = r#"[
      {
        "number": 42,
        "title": "Arregla el login",
        "author": {"login": "monalisa"},
        "headRefName": "feature/login",
        "baseRefName": "main",
        "isDraft": false,
        "url": "https://github.com/o/r/pull/42",
        "labels": [{"name": "bug"}, {"name": "ui"}],
        "reviewRequests": [{"login": "hubot"}, {"name": "Core", "slug": "core"}],
        "reviewDecision": "APPROVED",
        "updatedAt": "2026-12-05T10:00:00Z",
        "statusCheckRollup": [
          {"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": "https://ci/1"},
          {"__typename": "StatusContext", "context": "lint", "state": "PENDING", "targetUrl": "https://ci/2"}
        ],
        "campoDesconocido": {"no": "rompe"}
      },
      {
        "number": 43,
        "title": "Sin checks",
        "author": {"login": "hubot"},
        "headRefName": "fix/x",
        "baseRefName": "develop",
        "url": "https://github.com/o/r/pull/43",
        "updatedAt": "2026-12-04T10:00:00Z"
      }
    ]"#;

    #[test]
    fn f_13_2_parsea_prs_abiertas_con_checks_revisores_y_campos_ausentes() {
        let prs = parse_pull_requests(PR_LIST).unwrap();
        assert_eq!(prs.len(), 2);
        assert_eq!(prs[0].number, 42);
        assert_eq!(prs[0].author, "monalisa");
        assert_eq!(prs[0].labels, ["bug", "ui"]);
        assert_eq!(prs[0].reviewers, ["hubot", "Core"]);
        assert_eq!(prs[0].review_decision.as_deref(), Some("APPROVED"));
        assert_eq!(prs[0].checks.total, 2);
        assert_eq!(prs[0].checks.passed, 1);
        assert_eq!(prs[0].checks.pending, 1);
        assert_eq!(prs[0].checks.state, "pending");
        assert_eq!(prs[1].checks.state, "none");
        assert!(!prs[1].is_draft);
        assert!(prs[1].labels.is_empty());
    }

    #[test]
    fn f_13_2_el_detalle_incluye_cuerpo_checks_y_commits() {
        let raw = r#"{
          "number": 42,
          "title": "Arregla el login",
          "author": {"login": "monalisa"},
          "headRefName": "feature/login",
          "baseRefName": "main",
          "url": "https://github.com/o/r/pull/42",
          "body": "Cuerpo\ncon líneas",
          "updatedAt": "2026-12-05T10:00:00Z",
          "statusCheckRollup": [
            {"name": "build", "conclusion": "FAILURE", "detailsUrl": "https://ci/1"}
          ],
          "commits": [
            {"oid": "abc1234", "messageHeadline": "Arregla", "committedDate": "2026-12-05T09:00:00Z", "authors": [{"login": "monalisa", "name": "Mona Lisa"}]}
          ],
          "additions": 10,
          "deletions": 3,
          "changedFiles": 2,
          "mergeable": "MERGEABLE",
          "files": [{"path": "a"}, {"path": "b"}]
        }"#;
        let d = parse_pull_request_detail(raw).unwrap();
        assert_eq!(d.body, "Cuerpo\ncon líneas");
        assert_eq!(d.checks[0].state, "failure");
        assert_eq!(d.checks[0].url.as_deref(), Some("https://ci/1"));
        assert_eq!(d.commits[0].oid, "abc1234");
        assert_eq!(d.commits[0].author, "Mona Lisa");
        assert_eq!(d.changed_files, 2);
        assert_eq!(d.mergeable.as_deref(), Some("MERGEABLE"));
        assert_eq!(d.pull_request.checks.state, "failure");
    }

    #[test]
    fn f_13_2_el_parser_no_rompe_con_json_invalido_o_inesperado() {
        assert_eq!(
            parse_pull_requests("no es json").unwrap_err().code,
            "gh.invalid-output"
        );
        assert_eq!(
            parse_pull_requests("{}").unwrap_err().code,
            "gh.invalid-output"
        );
        assert!(parse_pull_requests("null").unwrap().is_empty());
        assert!(
            parse_pull_request_detail("[]")
                .unwrap_err()
                .code
                .eq("gh.invalid-output")
        );
    }

    #[test]
    fn f_13_5_parsea_issues_y_crea_desde_url() {
        let issues = parse_issues(
            r#"[{"number":7,"title":"Bug","author":{"login":"hubot"},"url":"https://github.com/o/r/issues/7","updatedAt":"2026-12-04T10:00:00Z","labels":[{"name":"bug"}],"assignees":[{"login":"monalisa"}]}]"#,
        )
        .unwrap();
        assert_eq!(issues[0].number, 7);
        assert_eq!(issues[0].labels, ["bug"]);
        assert_eq!(issues[0].assignees, ["monalisa"]);

        let created = parse_created("https://github.com/o/r/pull/42\n");
        assert_eq!(created.number, 42);
        assert_eq!(created.url, "https://github.com/o/r/pull/42");
        assert_eq!(parse_created("sin url").number, 0);
    }

    #[test]
    fn f_13_5_el_detalle_de_issue_incluye_cuerpo_y_campos_tolerantes() {
        let detail = parse_issue_detail(
            "{\"number\":7,\"title\":\"Bug\",\"author\":{\"login\":\"hubot\"},\"url\":\"https://github.com/o/r/issues/7\",\"updatedAt\":\"2026-12-04T10:00:00Z\",\"body\":\"## Pasos\\n\\n```sh\\ncargo test\\n```\",\"labels\":[{\"name\":\"bug\"}],\"assignees\":[{\"login\":\"monalisa\"}],\"campoDesconocido\":true}",
        )
        .unwrap();
        assert_eq!(detail.issue.number, 7);
        assert_eq!(detail.issue.assignees, ["monalisa"]);
        assert!(detail.body.contains("cargo test"));
        assert_eq!(
            parse_issue_detail("[]").unwrap_err().code,
            "gh.invalid-output"
        );
    }

    #[test]
    fn f_13_6_parsea_repositorios_visibilidad_lenguaje_y_urls() {
        let repos = parse_repositories(
            r#"[
              {
                "name": "arka-git",
                "nameWithOwner": "josAlba/arka-git",
                "owner": {"login": "josAlba"},
                "description": "Cliente git",
                "url": "https://github.com/josAlba/arka-git",
                "sshUrl": "git@github.com:josAlba/arka-git.git",
                "isPrivate": true,
                "updatedAt": "2026-12-05T10:00:00Z",
                "primaryLanguage": {"name": "Rust"},
                "campoDesconocido": true
              },
              {
                "name": "web",
                "owner": {"login": "Arka-Labs"},
                "url": "https://github.com/Arka-Labs/web",
                "updatedAt": "2026-12-04T10:00:00Z"
              }
            ]"#,
        )
        .unwrap();
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0].name_with_owner, "josAlba/arka-git");
        assert_eq!(repos[0].owner, "josAlba");
        assert_eq!(repos[0].language.as_deref(), Some("Rust"));
        assert_eq!(repos[0].clone_url, "git@github.com:josAlba/arka-git.git");
        assert!(repos[0].is_private);
        assert_eq!(repos[1].name_with_owner, "Arka-Labs/web");
        assert_eq!(repos[1].clone_url, "https://github.com/Arka-Labs/web");
        assert!(!repos[1].is_private);
        assert_eq!(repos[1].description, None);

        let one = parse_repository(
            r#"{"name":"demo","nameWithOwner":"monalisa/demo","url":"https://github.com/monalisa/demo","sshUrl":"git@github.com:monalisa/demo.git"}"#,
        )
        .unwrap();
        assert_eq!(one.name_with_owner, "monalisa/demo");
        assert_eq!(
            parse_repositories("{}").unwrap_err().code,
            "gh.invalid-output"
        );
        assert!(parse_repositories("null").unwrap().is_empty());
    }

    #[test]
    fn f_13_6_parsea_owners_en_texto_o_json() {
        assert_eq!(
            parse_owners("monalisa\nArka-Labs\n"),
            ["monalisa", "Arka-Labs"]
        );
        assert_eq!(
            parse_owners(r#"[{"login":"monalisa"},{"login":"Arka-Labs"}]"#),
            ["monalisa", "Arka-Labs"]
        );
        assert_eq!(parse_owners("monalisa\nmonalisa\n\n"), ["monalisa"]);
        assert!(parse_owners("").is_empty());
    }

    #[test]
    fn f_13_1_parsea_notificaciones_y_deriva_su_url_web() {
        let raw = r#"[
          {
            "id": "101",
            "unread": true,
            "reason": "review_requested",
            "updated_at": "2026-12-05T10:00:00Z",
            "subject": {
              "title": "Arregla el login",
              "url": "https://api.github.com/repos/o/r/pulls/42",
              "latest_comment_url": "https://api.github.com/repos/o/r/pulls/42",
              "type": "PullRequest"
            },
            "repository": {
              "id": 9,
              "name": "r",
              "full_name": "o/r",
              "html_url": "https://github.com/o/r",
              "owner": {"login": "o"}
            },
            "url": "https://api.github.com/notifications/threads/101",
            "campoDesconocido": true
          },
          {
            "id": 202,
            "unread": false,
            "reason": "mention",
            "updated_at": "2026-12-04T10:00:00Z",
            "subject": {
              "title": "Bug en la caja",
              "url": "https://api.github.com/repos/o/r/issues/7",
              "type": "Issue"
            },
            "repository": {"full_name": "o/r", "html_url": "https://github.com/o/r"}
          },
          {
            "id": "303",
            "unread": true,
            "reason": "release",
            "subject": {
              "title": "v1.2.0",
              "url": "https://api.github.com/repos/o/r/releases/99",
              "type": "Release"
            },
            "repository": {"full_name": "o/r", "html_url": "https://github.com/o/r"}
          },
          {
            "id": "404",
            "unread": true,
            "reason": "subscribed",
            "subject": {
              "title": "Hilo sin URL reconocida",
              "url": "https://api.github.com/repos/o/r/check-suites/5",
              "type": "CheckSuite"
            },
            "repository": {"full_name": "o/r", "html_url": "https://github.com/o/r"}
          }
        ]"#;
        let list = parse_notifications(raw).unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].id, "101");
        assert_eq!(list[0].reason, "review_requested");
        assert_eq!(list[0].item_type, "PullRequest");
        assert_eq!(list[0].url, "https://github.com/o/r/pull/42");
        assert_eq!(list[0].repository, "o/r");
        assert!(list[0].unread);
        assert_eq!(list[1].id, "202");
        assert_eq!(list[1].url, "https://github.com/o/r/issues/7");
        assert!(!list[1].unread);
        assert_eq!(list[2].url, "https://github.com/o/r/releases");
        // Un sujeto sin ruta web conocida cae al repositorio, nunca a `api.github.com`.
        assert_eq!(list[3].url, "https://github.com/o/r");
        assert!(!list[3].url.contains("api."));
    }

    #[test]
    fn f_13_1_el_parser_de_notificaciones_tolera_campos_ausentes() {
        let list = parse_notifications(
            r#"[{"id":"1","reason":"assign","subject":{"title":"Sin repo"},"unread":true}]"#,
        )
        .unwrap();
        assert_eq!(list[0].id, "1");
        assert_eq!(list[0].title, "Sin repo");
        assert_eq!(list[0].repository, "");
        assert_eq!(list[0].url, "");
        assert_eq!(list[0].item_type, "");
        assert!(list[0].updated_at.is_empty());
        assert!(parse_notifications("null").unwrap().is_empty());
        assert_eq!(
            parse_notifications("{}").unwrap_err().code,
            "gh.invalid-output"
        );
    }

    #[test]
    fn f_13_1_parsea_estado_json_y_texto_de_auth() {
        let json = r#"{"hosts":{"github.com":[{"state":"success","active":true,"login":"monalisa","host":"github.com"}]}}"#;
        assert_eq!(
            parse_auth_json(json),
            Some(("github.com".to_string(), "monalisa".to_string()))
        );
        assert_eq!(parse_auth_json("nada"), None);

        let text = "github.com\n  ✓ Logged in to github.com account monalisa (keyring)\n  - Active account: true\n";
        assert_eq!(
            parse_auth_text(text),
            Some(("github.com".to_string(), "monalisa".to_string()))
        );
        let old = "  ✓ Logged in to github.com as hubot (oauth_token)\n";
        assert_eq!(
            parse_auth_text(old),
            Some(("github.com".to_string(), "hubot".to_string()))
        );
        assert!(parse_auth_text("You are not logged in to any GitHub hosts.").is_none());
        assert!(says_not_logged_in(
            "You are not logged in to any GitHub hosts. To log in, run: gh auth login"
        ));
    }

    #[test]
    fn los_estados_de_checks_se_normalizan() {
        assert_eq!(check_state("SUCCESS"), "success");
        assert_eq!(check_state("FAILURE"), "failure");
        assert_eq!(check_state("TIMED_OUT"), "failure");
        assert_eq!(check_state("IN_PROGRESS"), "pending");
        assert_eq!(check_state("SKIPPED"), "skipped");
        assert_eq!(check_state("raro"), "neutral");
    }
}

#[cfg(test)]
mod profile_tests {
    #[test]
    fn keeps_optional_avatar_and_email_without_inventing_an_address() {
        let prs = super::parse_pull_requests(r#"[{"author":{"login":"ana","avatarUrl":"https://avatars.githubusercontent.com/u/123","email":"ana@example.org"}}]"#).unwrap();
        assert_eq!(prs[0].author_email.as_deref(), Some("ana@example.org"));
        assert_eq!(
            prs[0].author_avatar.as_deref(),
            Some("https://avatars.githubusercontent.com/u/123")
        );
        let issues = super::parse_issues(r#"[{"author":{"login":"ana"}}]"#).unwrap();
        assert_eq!(issues[0].author_email, None);
    }
}
