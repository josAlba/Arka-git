//! GitHub (F-13).

use serde::{Deserialize, Serialize};

/// F-13.1: instalación y sesión de `gh`, más el usuario visible en la interfaz.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhStatusDto {
    pub installed: bool,
    pub authenticated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Guía legible cuando falta la instalación o la sesión.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Resumen de checks de una PR para pintar un único indicador en la lista.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestChecksDto {
    /// `success`, `failure`, `pending`, `neutral` o `none`.
    pub state: String,
    pub total: u32,
    pub passed: u32,
    pub failed: u32,
    pub pending: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestDto {
    pub number: u32,
    pub title: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_email: Option<String>,
    pub head_ref: String,
    pub base_ref: String,
    pub is_draft: bool,
    pub url: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_decision: Option<String>,
    pub updated_at: String,
    pub checks: PullRequestChecksDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestCheckDto {
    pub name: String,
    /// `success`, `failure`, `pending`, `neutral` o `skipped`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestCommitDto {
    pub oid: String,
    pub message: String,
    pub author: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestDetailDto {
    pub pull_request: PullRequestDto,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<PullRequestCheckDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<PullRequestCommitDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mergeable: Option<String>,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    #[serde(default)]
    pub changed_files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDto {
    pub number: u32,
    pub title: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_email: Option<String>,
    pub url: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
}

/// F-13.5: detalle de una issue. `body` es Markdown en crudo y la UI lo pinta como texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetailDto {
    pub issue: IssueDto,
    #[serde(default)]
    pub body: String,
}

/// Resultado de crear una PR o una issue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreatedDto {
    pub number: u32,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhStatus;
message!(GhStatus, "gh.status", Query, GhStatusDto);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPullRequests {
    pub repo: String,
}
message!(
    GhPullRequests,
    "gh.pullRequests",
    Query,
    Vec<PullRequestDto>
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPullRequest {
    pub repo: String,
    pub number: u32,
}
message!(GhPullRequest, "gh.pullRequest", Query, PullRequestDetailDto);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreatePullRequest {
    pub repo: String,
    pub base: String,
    pub head: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
}
message!(
    GhCreatePullRequest,
    "gh.createPullRequest",
    Command,
    GhCreatedDto
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCheckoutPullRequest {
    pub repo: String,
    pub number: u32,
}
message!(GhCheckoutPullRequest, "gh.checkoutPullRequest", Command, ());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhIssues {
    pub repo: String,
}
message!(GhIssues, "gh.issues", Query, Vec<IssueDto>);

/// F-13.5: detalle de una issue con su cuerpo Markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhIssue {
    pub repo: String,
    pub number: u32,
}
message!(GhIssue, "gh.issue", Query, IssueDetailDto);

/// F-13.5: crea una rama local desde una issue y hace checkout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateIssueBranch {
    pub repo: String,
    pub number: u32,
    pub branch: String,
    pub base: String,
}
message!(GhCreateIssueBranch, "gh.createIssueBranch", Command, ());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateIssue {
    pub repo: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
}
message!(GhCreateIssue, "gh.createIssue", Command, GhCreatedDto);

/// F-13.6: repositorio que ya existe en GitHub y se puede clonar (F-01.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepositoryDto {
    pub name: String,
    pub name_with_owner: String,
    pub owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// URL web del repositorio.
    pub url: String,
    /// URL lista para `git clone`.
    pub clone_url: String,
    pub is_private: bool,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhRepositories {
    /// Vacío = repositorios del usuario autenticado; con valor, de esa organización.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}
message!(
    GhRepositories,
    "gh.repositories",
    Query,
    Vec<RemoteRepositoryDto>
);

/// F-13.6: usuario autenticado y organizaciones donde puede crear repositorios.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhOwners;
message!(GhOwners, "gh.owners", Query, Vec<String>);

/// F-13.6: crea un repositorio remoto vacío o publica una carpeta local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateRepository {
    /// Vacío = usuario autenticado; puede ser una organización.
    #[serde(default)]
    pub owner: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub private: bool,
    /// Solo al crear un repositorio vacío (`gh repo create --add-readme`).
    #[serde(default)]
    pub with_readme: bool,
    /// Carpeta local ya inicializada con git que se publica y recibe push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(default)]
    pub push: bool,
}
message!(
    GhCreateRepository,
    "gh.createRepository",
    Command,
    GhRepositoryCreatedDto
);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhRepositoryCreatedDto {
    pub full_name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub pushed: bool,
}

/// F-13.1: hilo del centro de notificaciones de GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhNotificationDto {
    /// Identificador del hilo (`notifications/threads/<id>`).
    pub id: String,
    /// Motivo: `review_requested`, `mention`, `assign`, `ci_activity`…
    pub reason: String,
    pub title: String,
    /// Tipo del sujeto: `PullRequest`, `Issue`, `Release`, `Discussion`…
    pub item_type: String,
    /// URL web `https://github.com/...` para abrir el hilo.
    pub url: String,
    pub repository: String,
    pub unread: bool,
    pub updated_at: String,
}

/// F-13.1: lista de notificaciones. Por defecto solo las no leídas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhNotifications {
    #[serde(default)]
    pub all: bool,
}
message!(
    GhNotifications,
    "gh.notifications",
    Query,
    Vec<GhNotificationDto>
);

/// F-13.1: marca un hilo como leído.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhMarkNotificationRead {
    pub id: String,
}
message!(
    GhMarkNotificationRead,
    "gh.markNotificationRead",
    Command,
    ()
);

/// F-13.1: marca todos los hilos como leídos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhMarkAllNotificationsRead;
message!(
    GhMarkAllNotificationsRead,
    "gh.markAllNotificationsRead",
    Command,
    ()
);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_13_los_dtos_de_github_usan_camel_case_y_toleran_campos_ausentes() {
        let status = GhStatusDto {
            installed: true,
            authenticated: true,
            version: Some("2.60.1".into()),
            user: Some("monalisa".into()),
            host: Some("github.com".into()),
            detail: None,
        };
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"installed":true,"authenticated":true,"version":"2.60.1","user":"monalisa","host":"github.com"}"#
        );

        let pr = PullRequestDto {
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
            checks: PullRequestChecksDto {
                state: "success".into(),
                total: 2,
                passed: 2,
                failed: 0,
                pending: 0,
            },
        };
        let json = serde_json::to_string(&pr).unwrap();
        assert!(json.contains(r#""headRef":"feature/login""#), "{json}");
        assert!(json.contains(r#""isDraft":false"#), "{json}");
        assert!(json.contains(r#""state":"success""#), "{json}");

        let created: GhCreatedDto = serde_json::from_str(r#"{"number":7}"#).unwrap();
        assert_eq!(created.number, 7);
        assert_eq!(created.url, "");
        let checkout: GhCheckoutPullRequest =
            serde_json::from_str(r#"{"repo":"/r","number":42}"#).unwrap();
        assert_eq!(checkout.number, 42);
        let create: GhCreatePullRequest =
            serde_json::from_str(r#"{"repo":"/r","base":"main","head":"f","title":"t"}"#).unwrap();
        assert!(!create.draft && create.body.is_empty());
        let detail = IssueDetailDto {
            issue: IssueDto {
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
            body: "Cuerpo".into(),
        };
        let json = serde_json::to_string(&detail).unwrap();
        assert!(json.contains(r#""body":"Cuerpo""#), "{json}");
        assert!(json.contains(r#""updatedAt":"#), "{json}");
        let branch: GhCreateIssueBranch = serde_json::from_str(
            r#"{"repo":"/r","number":7,"branch":"feature/7-x","base":"develop"}"#,
        )
        .unwrap();
        assert_eq!((branch.number, branch.branch.as_str()), (7, "feature/7-x"));

        let repositories: GhRepositories =
            serde_json::from_str(r#"{"owner":"Arka-Labs","limit":50}"#).unwrap();
        assert_eq!(repositories.owner.as_deref(), Some("Arka-Labs"));
        assert_eq!(repositories.limit, Some(50));
        let remote = RemoteRepositoryDto {
            name: "arka-git".into(),
            name_with_owner: "josAlba/arka-git".into(),
            owner: "josAlba".into(),
            description: Some("Cliente git".into()),
            url: "https://github.com/josAlba/arka-git".into(),
            clone_url: "git@github.com:josAlba/arka-git.git".into(),
            is_private: true,
            updated_at: "2026-12-05T10:00:00Z".into(),
            language: Some("Rust".into()),
        };
        let json = serde_json::to_string(&remote).unwrap();
        assert!(
            json.contains(r#""nameWithOwner":"josAlba/arka-git""#),
            "{json}"
        );
        assert!(
            json.contains(r#""cloneUrl":"git@github.com:josAlba/arka-git.git""#),
            "{json}"
        );
        let create: GhCreateRepository = serde_json::from_str(
            r#"{"name":"demo","private":true,"localPath":"/tmp/demo","push":true}"#,
        )
        .unwrap();
        assert!(create.private && create.push);
        assert_eq!(create.local_path.as_deref(), Some("/tmp/demo"));
        assert!(create.owner.is_empty() && !create.with_readme);
        let owners: Vec<String> = serde_json::from_str(r#"["monalisa","Arka-Labs"]"#).unwrap();
        assert_eq!(owners.len(), 2);

        let notification = GhNotificationDto {
            id: "1".into(),
            reason: "review_requested".into(),
            title: "Arregla el login".into(),
            item_type: "PullRequest".into(),
            url: "https://github.com/o/r/pull/42".into(),
            repository: "o/r".into(),
            unread: true,
            updated_at: "2026-12-05T10:00:00Z".into(),
        };
        let json = serde_json::to_string(&notification).unwrap();
        assert!(json.contains(r#""itemType":"PullRequest""#), "{json}");
        assert!(json.contains(r#""updatedAt":"#), "{json}");
        let all: GhNotifications = serde_json::from_str("{}").unwrap();
        assert!(!all.all);
        let read: GhMarkNotificationRead = serde_json::from_str(r#"{"id":"1"}"#).unwrap();
        assert_eq!(read.id, "1");
        assert_eq!(
            serde_json::to_string(&GhMarkAllNotificationsRead).unwrap(),
            "null"
        );

        // Los ajustes antiguos sin `ghPath` siguen cargando con `gh` del PATH.
        let old: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(old.gh_path, DEFAULT_GH_PATH);
        let clear: SettingsPatch = serde_json::from_str(r#"{"ghPath":null}"#).unwrap();
        assert_eq!(clear.gh_path, Some(None));
    }
}
