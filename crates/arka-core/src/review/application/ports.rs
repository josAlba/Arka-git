//! Puertos del contexto `review` (F-33).

use arka_contract::ReviewSideDto;
use async_trait::async_trait;

use crate::review::domain::ReviewBook;
use crate::shared::{AppResult, DocumentStore};

/// F-33.2/F-33.3: estado local de las revisiones (`review-state.json`).
pub type ReviewStateStore = dyn DocumentStore<ReviewBook>;

/// Lecturas de git propias de la revisión (lo común de F-30 va por `RefCompareGateway`).
#[async_trait]
pub trait ReviewGitReader: Send + Sync {
    /// Salida de `git diff --raw -z --no-abbrev -M <from> <to>` (blobs de cada archivo).
    async fn raw_diff(&self, repo: &str, from: &str, to: &str) -> AppResult<String>;
    /// Diff unificado de todo el cambio (`git diff -M <from> <to>`), para la IA.
    async fn full_diff(&self, repo: &str, from: &str, to: &str) -> AppResult<String>;
    /// F-41.1: diff de un commit (`git show --format= -M <hash>`; vale también para el commit raíz).
    async fn commit_diff(&self, repo: &str, hash: &str) -> AppResult<String>;
    /// F-41.5: mensajes completos de los commits: solo `to` sin `from`, o el rango `from..to`.
    async fn commit_messages(
        &self,
        repo: &str,
        from: Option<&str>,
        to: &str,
    ) -> AppResult<Vec<String>>;
}

/// F-41.4: aplicar un diff sugerido al working tree (`git apply` con el diff por stdin).
#[async_trait]
pub trait SuggestedPatchGateway: Send + Sync {
    /// `git apply --check`: `None` si se puede aplicar; si no, el motivo que da git.
    async fn check(&self, repo: &str, patch: &str) -> AppResult<Option<String>>;
    /// `git apply` sobre el working tree (nunca hace commit ni toca el índice).
    async fn apply(&self, repo: &str, patch: &str) -> AppResult<()>;
}

/// F-33.5: comentario de revisión publicado en una PR (`GET pulls/<n>/comments`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishedComment {
    pub id: String,
    pub path: String,
    /// Línea en el commit actual de la PR (`None` si quedó obsoleto).
    pub line: Option<u32>,
    /// Línea en el commit sobre el que se escribió.
    pub original_line: Option<u32>,
    pub side: ReviewSideDto,
    pub body: String,
    pub author: String,
    pub url: String,
    pub created_at: String,
    /// Commit sobre el que se escribió (`original_commit_id`).
    pub original_commit: String,
}

/// F-33.4: comentario de una revisión que se va a publicar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmissionComment {
    pub path: String,
    pub line: u32,
    pub side: ReviewSideDto,
    pub body: String,
}

/// F-33.4: revisión completa (`event: COMMENT`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewSubmission {
    pub commit_id: String,
    pub body: String,
    pub comments: Vec<SubmissionComment>,
}

/// F-33.4/F-33.5: revisiones de PR en la forja (GitHub mediante `gh api`).
#[async_trait]
pub trait PullRequestReviewGateway: Send + Sync {
    async fn review_comments(&self, repo: &str, number: u32) -> AppResult<Vec<PublishedComment>>;
    async fn publish_review(
        &self,
        repo: &str,
        number: u32,
        review: &ReviewSubmission,
    ) -> AppResult<()>;
}

/// Ids de los borradores (inyectado para tests deterministas).
pub trait DraftIdGenerator: Send + Sync {
    fn next_id(&self) -> String;
}
