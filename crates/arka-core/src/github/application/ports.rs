//! Puertos de GitHub: toda la integración queda detrás de `gh` (ADR-0005).
//!
//! Separados en lectura ([`GitHubReader`]) y escritura ([`GitHubWriter`]) por ISP (auditoría
//! #417): las queries solo reciben el lector.

use async_trait::async_trait;

use crate::github::domain::{
    CreateRepositoryOptions, CreatedItem, CreatedRepository, ForgeStatus, Issue, IssueDetail,
    IssueDraft, Notification, PullRequest, PullRequestDetail, PullRequestDraft, RemoteRepository,
};
use crate::shared::AppResult;

/// Lecturas de GitHub: sesión, PRs, issues, repositorios y notificaciones.
#[async_trait]
pub trait GitHubReader: Send + Sync {
    /// F-13.1: instalación, versión y sesión activa.
    async fn status(&self) -> AppResult<ForgeStatus>;
    /// F-13.2: PRs abiertas del repositorio.
    async fn list_pull_requests(&self, repo: &str) -> AppResult<Vec<PullRequest>>;
    /// F-12.7: PR abierta de la rama actual, si la hay.
    async fn current_pull_request(&self, repo: &str) -> AppResult<Option<u32>>;
    /// F-13.2: detalle con cuerpo, checks y commits.
    async fn pull_request(&self, repo: &str, number: u32) -> AppResult<PullRequestDetail>;
    /// F-13.5: issues abiertas.
    async fn list_issues(&self, repo: &str) -> AppResult<Vec<Issue>>;
    /// F-13.5: detalle con cuerpo Markdown.
    async fn issue(&self, repo: &str, number: u32) -> AppResult<IssueDetail>;
    /// F-13.6/F-01.4: repositorios del usuario u organización, para «Mis repos».
    async fn list_own_repositories(
        &self,
        owner: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<RemoteRepository>>;
    /// F-13.6: usuario autenticado y organizaciones donde puede crear repositorios.
    async fn list_owners(&self) -> AppResult<Vec<String>>;
    /// F-13.1: hilos de notificación. `all = false` devuelve solo los no leídos.
    async fn list_notifications(&self, all: bool) -> AppResult<Vec<Notification>>;
}

/// Escrituras en GitHub o en el repositorio local a través de `gh`.
#[async_trait]
pub trait GitHubWriter: Send + Sync {
    /// F-13.3: `gh pr create`.
    async fn create_pull_request(
        &self,
        repo: &str,
        draft: &PullRequestDraft,
    ) -> AppResult<CreatedItem>;
    /// F-13.4: `gh pr checkout <n>`.
    async fn checkout_pull_request(&self, repo: &str, number: u32) -> AppResult<()>;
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
    /// F-13.6/F-01.3: `gh repo create` (vacío o publicando una carpeta local con push).
    async fn create_repository(
        &self,
        options: &CreateRepositoryOptions,
    ) -> AppResult<CreatedRepository>;
    /// F-13.1: marca un hilo como leído (`PATCH notifications/threads/<id>`).
    async fn mark_notification_read(&self, id: &str) -> AppResult<()>;
    /// F-13.1: marca todas las notificaciones como leídas (`PUT notifications`).
    async fn mark_all_notifications_read(&self) -> AppResult<()>;
    /// F-32.3: `gh ssh-key add <pub> --title <título>` (clave de autenticación).
    async fn add_ssh_key(&self, public_key_path: &str, title: &str) -> AppResult<()>;
}

/// Lector y escritor a la vez, para los casos de uso que necesitan ambos (p. ej. subir una
/// clave SSH comprueba antes la sesión). Se implementa solo para todo `GitHubReader + GitHubWriter`.
pub trait GitHubGateway: GitHubReader + GitHubWriter {}

impl<T: GitHubReader + GitHubWriter + ?Sized> GitHubGateway for T {}
