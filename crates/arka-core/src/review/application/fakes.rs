//! Dobles en memoria de los puertos de `review` (solo tests).

use std::sync::Mutex;

use async_trait::async_trait;

use super::ports::{
    DraftIdGenerator, PublishedComment, PullRequestReviewGateway, ReviewGitReader,
    ReviewSubmission, SuggestedPatchGateway,
};
use crate::shared::{AppResult, DomainError};

/// `git diff --raw` y diff completo fijos.
#[derive(Default)]
pub struct FakeReviewGit {
    pub raw: String,
    pub full: String,
    /// F-41: diff de un commit y mensajes de commit.
    pub commit: String,
    pub messages: Vec<String>,
    pub calls: Mutex<Vec<String>>,
}

impl FakeReviewGit {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl ReviewGitReader for FakeReviewGit {
    async fn raw_diff(&self, _repo: &str, from: &str, to: &str) -> AppResult<String> {
        self.calls.lock().unwrap().push(format!("raw:{from}..{to}"));
        Ok(self.raw.clone())
    }
    async fn full_diff(&self, _repo: &str, from: &str, to: &str) -> AppResult<String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("full:{from}..{to}"));
        Ok(self.full.clone())
    }
    async fn commit_diff(&self, _repo: &str, hash: &str) -> AppResult<String> {
        self.calls.lock().unwrap().push(format!("commit:{hash}"));
        Ok(self.commit.clone())
    }
    async fn commit_messages(
        &self,
        _repo: &str,
        from: Option<&str>,
        to: &str,
    ) -> AppResult<Vec<String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("messages:{}..{to}", from.unwrap_or_default()));
        Ok(self.messages.clone())
    }
}

/// F-41.4: `git apply` simulado: registra las llamadas y falla la comprobación si se indica.
#[derive(Default)]
pub struct FakePatches {
    pub reject: Option<String>,
    pub calls: Mutex<Vec<String>>,
}

impl FakePatches {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl SuggestedPatchGateway for FakePatches {
    async fn check(&self, _repo: &str, _patch: &str) -> AppResult<Option<String>> {
        self.calls.lock().unwrap().push("check".into());
        Ok(self.reject.clone())
    }
    async fn apply(&self, _repo: &str, _patch: &str) -> AppResult<()> {
        self.calls.lock().unwrap().push("apply".into());
        Ok(())
    }
}

/// Comentarios publicados fijos y revisiones enviadas.
#[derive(Default)]
pub struct FakeReviewGateway {
    pub comments: Vec<PublishedComment>,
    pub publish_error: Option<DomainError>,
    pub published: Mutex<Vec<(u32, ReviewSubmission)>>,
}

impl FakeReviewGateway {
    pub fn published(&self) -> Vec<(u32, ReviewSubmission)> {
        self.published.lock().unwrap().clone()
    }
}

#[async_trait]
impl PullRequestReviewGateway for FakeReviewGateway {
    async fn review_comments(&self, _repo: &str, _number: u32) -> AppResult<Vec<PublishedComment>> {
        Ok(self.comments.clone())
    }
    async fn publish_review(
        &self,
        _repo: &str,
        number: u32,
        review: &ReviewSubmission,
    ) -> AppResult<()> {
        if let Some(e) = &self.publish_error {
            return Err(e.clone());
        }
        self.published
            .lock()
            .unwrap()
            .push((number, review.clone()));
        Ok(())
    }
}

/// Ids `d1`, `d2`…
#[derive(Default)]
pub struct SeqDraftIds(Mutex<u32>);

impl DraftIdGenerator for SeqDraftIds {
    fn next_id(&self) -> String {
        let mut n = self.0.lock().unwrap();
        *n += 1;
        format!("d{n}")
    }
}
