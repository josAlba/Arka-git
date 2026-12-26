//! F-33: casos de uso de la revisión de código (un handler por mensaje).

use std::sync::Arc;

use arka_contract::{
    AiReviewReportDto, ChatRole, DeleteReviewDraft, FixStatusDto, MarkReviewFile, PublishReview,
    ReviewCommentDto, ReviewDto, ReviewFileDto, ReviewFileStateDto, ReviewOpen, ReviewPrComments,
    ReviewSideDto, ReviewWithAi, SaveReviewDraft,
};
use async_trait::async_trait;
use chrono::SecondsFormat;
use futures::StreamExt;

use super::ports::{
    DraftIdGenerator, PublishedComment, PullRequestReviewGateway, ReviewGitReader,
    ReviewStateStore, ReviewSubmission, SubmissionComment,
};
use crate::assistant::application::Completion;
use crate::review::domain::{
    DraftComment, DraftInput, MAX_AI_DIFF_CHARS, ReviewTarget, budget_diff, fix_status,
    improvements_user_prompt, is_broken_json, parse_findings, parse_raw_blobs,
    review_system_prompt, same_commit,
};
use crate::shared::ai::{Prompt, PromptMessage, ReasoningEffort, SecretsPolicy};
use crate::shared::{
    AppResult, Clock, Ctx, DocumentStoreExt, DomainError, Handler, RepoRelativePath, fail,
};
use crate::version_control::application::ports::RefCompareGateway;

/// Tokens de respuesta para los hallazgos de la IA.
const AI_MAX_TOKENS: u32 = 4096;

/// Hashes de la revisión: base, head y merge base (desde donde se calcula el diff agregado, F-30).
pub(super) struct ResolvedRange {
    pub(super) base_hash: String,
    pub(super) head_hash: String,
    pub(super) merge_base: Option<String>,
}

impl ResolvedRange {
    pub(super) fn from(&self) -> &str {
        self.merge_base.as_deref().unwrap_or(&self.base_hash)
    }

    pub(super) fn identical(&self) -> bool {
        self.base_hash == self.head_hash
    }
}

/// Una ref de la revisión que no existe en local suele ser la rama de una PR sin fetch.
pub(super) fn explain_unknown(e: DomainError, reference: &str) -> DomainError {
    if e.code == "compare.unknown-ref" {
        DomainError::new(
            "review.unknown-ref",
            format!(
                "«{reference}» no existe en este repositorio. Haz fetch para traer la rama y vuelve a intentarlo."
            ),
        )
    } else {
        e
    }
}

async fn resolve_head(
    compare: &dyn RefCompareGateway,
    repo: &str,
    target: &ReviewTarget,
) -> AppResult<String> {
    compare
        .resolve(repo, &target.head)
        .await
        .map_err(|e| explain_unknown(e, &target.head))
}

fn first_line(out: &str) -> Option<String> {
    out.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

pub(super) async fn resolve_range(
    compare: &dyn RefCompareGateway,
    repo: &str,
    target: &ReviewTarget,
) -> AppResult<ResolvedRange> {
    let base_hash = compare
        .resolve(repo, &target.base)
        .await
        .map_err(|e| explain_unknown(e, &target.base))?;
    let head_hash = resolve_head(compare, repo, target).await?;
    let merge_base = if base_hash == head_hash {
        None
    } else {
        first_line(&compare.merge_base(repo, &base_hash, &head_hash).await?)
    };
    Ok(ResolvedRange {
        base_hash,
        head_hash,
        merge_base,
    })
}

/// `git diff` simultáneos como máximo al seguir borradores y comentarios.
const TRACK_CONCURRENCY: usize = 8;

/// F-33.7: estado de un comentario frente al head (solo lanza git si hay algo que comparar).
async fn track(
    compare: &dyn RefCompareGateway,
    repo: &str,
    head: &str,
    comment: (&str, u32, ReviewSideDto, &str),
) -> FixStatusDto {
    let (path, line, side, commit) = comment;
    let diff = if same_commit(commit, head) || side == ReviewSideDto::Left {
        None
    } else {
        compare.file_diff(repo, commit, head, path).await.ok()
    };
    fix_status(commit, head, side, (line, line), diff.as_deref())
}

// ─────────────── review.open ───────────────

/// F-33.1/F-33.2: archivos del cambio con su estado de revisión y borradores con su seguimiento.
pub struct OpenReviewHandler {
    compare: Arc<dyn RefCompareGateway>,
    git: Arc<dyn ReviewGitReader>,
    store: Arc<ReviewStateStore>,
}

impl OpenReviewHandler {
    pub fn new(
        compare: Arc<dyn RefCompareGateway>,
        git: Arc<dyn ReviewGitReader>,
        store: Arc<ReviewStateStore>,
    ) -> Self {
        Self {
            compare,
            git,
            store,
        }
    }
}

#[async_trait]
impl Handler<ReviewOpen> for OpenReviewHandler {
    async fn handle(&self, p: ReviewOpen, _ctx: &Ctx) -> AppResult<ReviewDto> {
        let target = ReviewTarget::parse(&p.target)?;
        let compare = self.compare.as_ref();
        let range = resolve_range(compare, &p.repo, &target).await?;
        let (changed, blobs) = if range.identical() {
            (Vec::new(), Default::default())
        } else {
            let from = range.from();
            let changed = compare
                .changed_files(&p.repo, from, &range.head_hash)
                .await?;
            let raw = self.git.raw_diff(&p.repo, from, &range.head_hash).await?;
            (changed, parse_raw_blobs(&raw))
        };
        let book = self.store.load().await?;
        let key = target.key();
        let files: Vec<ReviewFileDto> = changed
            .into_iter()
            .map(|f| {
                let blob = blobs.get(&f.path).cloned().unwrap_or_default();
                let state = book.file_state(&p.repo, &key, &f.path, &blob);
                ReviewFileDto {
                    path: f.path,
                    original_path: f.original_path,
                    status: f.status,
                    additions: f.additions,
                    deletions: f.deletions,
                    blob,
                    state,
                }
            })
            .collect();
        // Un `git diff` por borrador: en paralelo (acotado) y en el orden original.
        let (repo, head) = (p.repo.as_str(), range.head_hash.as_str());
        let tracking: Vec<_> = book
            .drafts(repo, &key)
            .iter()
            .map(|d| async move {
                let status = track(compare, repo, head, (&d.path, d.line, d.side, &d.commit)).await;
                d.to_dto(status)
            })
            .collect();
        let drafts: Vec<_> = futures::stream::iter(tracking)
            .buffered(TRACK_CONCURRENCY)
            .collect()
            .await;
        let reviewed = files
            .iter()
            .filter(|f| f.state == ReviewFileStateDto::Reviewed)
            .count() as u32;
        Ok(ReviewDto {
            target: target.to_dto(),
            base_hash: range.base_hash,
            head_hash: range.head_hash,
            merge_base: range.merge_base,
            total: files.len() as u32,
            reviewed,
            files,
            drafts,
        })
    }
}

// ─────────────── review.markFile ───────────────

/// F-33.2: «Revisado» por archivo, ligado al blob actual.
pub struct MarkReviewFileHandler {
    store: Arc<ReviewStateStore>,
}

impl MarkReviewFileHandler {
    pub fn new(store: Arc<ReviewStateStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<MarkReviewFile> for MarkReviewFileHandler {
    async fn handle(&self, p: MarkReviewFile, _ctx: &Ctx) -> AppResult<()> {
        let target = ReviewTarget::parse(&p.target)?;
        let path = RepoRelativePath::parse(
            p.path.trim(),
            "review.invalid-path",
            format!("Ruta no válida: {}", p.path),
        )?
        .into_inner();
        let blob = p.blob.trim();
        if !blob.chars().all(|c| c.is_ascii_hexdigit()) || blob.len() > 64 {
            return fail("review.invalid-blob", "Hash de contenido no válido");
        }
        self.store
            .modify(|book| {
                book.mark(&p.repo, &target.key(), &path, blob, p.reviewed);
                Ok(())
            })
            .await
    }
}

// ─────────────── review.saveDraft / review.deleteDraft ───────────────

/// F-33.3: crea o edita un borrador; devuelve su id.
pub struct SaveReviewDraftHandler {
    store: Arc<ReviewStateStore>,
    ids: Arc<dyn DraftIdGenerator>,
    clock: Arc<dyn Clock>,
}

impl SaveReviewDraftHandler {
    pub fn new(
        store: Arc<ReviewStateStore>,
        ids: Arc<dyn DraftIdGenerator>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { store, ids, clock }
    }
}

#[async_trait]
impl Handler<SaveReviewDraft> for SaveReviewDraftHandler {
    async fn handle(&self, p: SaveReviewDraft, _ctx: &Ctx) -> AppResult<String> {
        let target = ReviewTarget::parse(&p.target)?;
        let existing = p.id.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let id = existing.map_or_else(|| self.ids.next_id(), str::to_string);
        let draft = DraftComment::new(
            id.clone(),
            DraftInput {
                path: &p.path,
                line: p.line,
                side: p.side,
                body: &p.body,
                commit: &p.commit,
            },
            self.clock.now().to_rfc3339_opts(SecondsFormat::Secs, true),
        )?;
        self.store
            .modify(|book| book.save_draft(&p.repo, &target.key(), draft, existing.is_none()))
            .await?;
        Ok(id)
    }
}

/// F-33.3: elimina un borrador.
pub struct DeleteReviewDraftHandler {
    store: Arc<ReviewStateStore>,
}

impl DeleteReviewDraftHandler {
    pub fn new(store: Arc<ReviewStateStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<DeleteReviewDraft> for DeleteReviewDraftHandler {
    async fn handle(&self, p: DeleteReviewDraft, _ctx: &Ctx) -> AppResult<()> {
        let target = ReviewTarget::parse(&p.target)?;
        self.store
            .modify(|book| book.delete_draft(&p.repo, &target.key(), &p.id))
            .await
    }
}

// ─────────────── review.publish ───────────────

/// ¿La línea del borrador ya no es la misma en el rango actual? GitHub la ancla por número, así que
/// ante la duda (el commit no está en local) se considera movida.
async fn draft_moved(
    compare: &dyn RefCompareGateway,
    repo: &str,
    range: &ResolvedRange,
    draft: &DraftComment,
) -> bool {
    if same_commit(&draft.commit, &range.head_hash) {
        return false;
    }
    let (from, to) = match draft.side {
        ReviewSideDto::Right => (draft.commit.clone(), range.head_hash.as_str()),
        // El lado base solo se mueve si cambia el ancestro común (rebase, merge de la base).
        ReviewSideDto::Left => {
            let base = compare
                .merge_base(repo, &range.base_hash, &draft.commit)
                .await;
            let Some(base) = base.ok().and_then(|out| first_line(&out)) else {
                return true;
            };
            (base, range.from())
        }
    };
    if same_commit(&from, to) {
        return false;
    }
    match compare.file_diff(repo, &from, to, &draft.path).await {
        Ok(diff) => crate::review::domain::line_moved(&diff, draft.line),
        Err(_) => true,
    }
}

/// F-33.4: publica los borradores como una única revisión de la PR y los borra al terminar.
pub struct PublishReviewHandler {
    compare: Arc<dyn RefCompareGateway>,
    store: Arc<ReviewStateStore>,
    gateway: Arc<dyn PullRequestReviewGateway>,
}

impl PublishReviewHandler {
    pub fn new(
        compare: Arc<dyn RefCompareGateway>,
        store: Arc<ReviewStateStore>,
        gateway: Arc<dyn PullRequestReviewGateway>,
    ) -> Self {
        Self {
            compare,
            store,
            gateway,
        }
    }
}

#[async_trait]
impl Handler<PublishReview> for PublishReviewHandler {
    async fn handle(&self, p: PublishReview, _ctx: &Ctx) -> AppResult<()> {
        let target = ReviewTarget::parse(&p.target)?;
        let Some(number) = target.pr else {
            return fail(
                "review.not-a-pr",
                "Solo se puede publicar la revisión de una PR",
            );
        };
        let key = target.key();
        let drafts = self.store.load().await?.drafts(&p.repo, &key).to_vec();
        if drafts.is_empty() {
            return fail(
                "review.no-drafts",
                "No hay comentarios en borrador que publicar",
            );
        }
        let compare = self.compare.as_ref();
        let range = resolve_range(compare, &p.repo, &target).await?;
        let checks: Vec<_> = drafts
            .iter()
            .map(|d| draft_moved(compare, &p.repo, &range, d))
            .collect();
        let moved: Vec<bool> = futures::stream::iter(checks)
            .buffered(TRACK_CONCURRENCY)
            .collect()
            .await;
        let stale: Vec<String> = drafts
            .iter()
            .zip(moved)
            .filter(|(_, moved)| *moved)
            .map(|(d, _)| format!("{}:{}", d.path, d.line))
            .collect();
        if !stale.is_empty() {
            return fail(
                "review.stale-drafts",
                format!(
                    "Hay commits nuevos y estas líneas comentadas ya no son las mismas: {}. \
                     Edita y guarda esos borradores sobre la versión actual, o bórralos, y vuelve \
                     a publicar.",
                    stale.join(", ")
                ),
            );
        }
        let submission = ReviewSubmission {
            commit_id: range.head_hash,
            body: p.body.trim().to_string(),
            comments: drafts
                .iter()
                .map(|d| SubmissionComment {
                    path: d.path.clone(),
                    line: d.line,
                    side: d.side,
                    body: d.body.clone(),
                })
                .collect(),
        };
        self.gateway
            .publish_review(&p.repo, number, &submission)
            .await?;
        let ids: Vec<String> = drafts.into_iter().map(|d| d.id).collect();
        self.store
            .modify(|book| {
                book.remove_drafts(&p.repo, &key, &ids);
                Ok(())
            })
            .await
    }
}

// ─────────────── review.prComments ───────────────

/// F-33.5/F-33.7: comentarios publicados en la PR con su seguimiento frente al head local.
pub struct ReviewPrCommentsHandler {
    compare: Arc<dyn RefCompareGateway>,
    gateway: Arc<dyn PullRequestReviewGateway>,
}

impl ReviewPrCommentsHandler {
    pub fn new(
        compare: Arc<dyn RefCompareGateway>,
        gateway: Arc<dyn PullRequestReviewGateway>,
    ) -> Self {
        Self { compare, gateway }
    }
}

fn published_dto(c: PublishedComment, line: u32, fix_status: FixStatusDto) -> ReviewCommentDto {
    ReviewCommentDto {
        id: c.id,
        path: c.path,
        line,
        side: c.side,
        body: c.body,
        commit: c.original_commit,
        draft: false,
        author: Some(c.author).filter(|a| !a.is_empty()),
        url: Some(c.url).filter(|u| !u.is_empty()),
        created_at: c.created_at,
        fix_status,
    }
}

#[async_trait]
impl Handler<ReviewPrComments> for ReviewPrCommentsHandler {
    async fn handle(&self, p: ReviewPrComments, _ctx: &Ctx) -> AppResult<Vec<ReviewCommentDto>> {
        let target = ReviewTarget::parse(&p.target)?;
        let Some(number) = target.pr else {
            return Ok(Vec::new());
        };
        let compare = self.compare.as_ref();
        let head = resolve_head(compare, &p.repo, &target).await?;
        // Comentarios de archivo (sin línea): fuera del MVP.
        let comments = self
            .gateway
            .review_comments(&p.repo, number)
            .await?
            .into_iter()
            .filter_map(|c| c.original_line.or(c.line).map(|original| (c, original)));
        let (repo, head) = (p.repo.as_str(), head.as_str());
        let tracking: Vec<_> = comments
            .map(|(c, original)| async move {
                let status = track(
                    compare,
                    repo,
                    head,
                    (&c.path, original, c.side, &c.original_commit),
                )
                .await;
                let line = if same_commit(&c.original_commit, head) {
                    original
                } else {
                    c.line.unwrap_or(original)
                };
                published_dto(c, line, status)
            })
            .collect();
        let out = futures::stream::iter(tracking)
            .buffered(TRACK_CONCURRENCY)
            .collect()
            .await;
        Ok(out)
    }
}

// ─────────────── review.ai ───────────────

/// F-33.6: hallazgos de la IA como comentarios sugeridos (nunca se publican solos).
pub struct ReviewWithAiHandler {
    completion: Completion,
    compare: Arc<dyn RefCompareGateway>,
    git: Arc<dyn ReviewGitReader>,
    policy: SecretsPolicy,
}

impl ReviewWithAiHandler {
    pub fn new(
        completion: Completion,
        compare: Arc<dyn RefCompareGateway>,
        git: Arc<dyn ReviewGitReader>,
    ) -> Self {
        Self {
            completion,
            compare,
            git,
            policy: SecretsPolicy::default(),
        }
    }

    /// Política de secretos con el home real: redacta `$HOME` y secretos antes de enviar el diff.
    pub fn with_secrets_policy(mut self, policy: SecretsPolicy) -> Self {
        self.policy = policy;
        self
    }
}

#[async_trait]
impl Handler<ReviewWithAi> for ReviewWithAiHandler {
    async fn handle(&self, p: ReviewWithAi, ctx: &Ctx) -> AppResult<AiReviewReportDto> {
        let target = ReviewTarget::parse(&p.target)?;
        let path = p
            .path
            .as_deref()
            .map(|raw| {
                RepoRelativePath::parse(
                    raw.trim(),
                    "review.invalid-path",
                    format!("Ruta no válida: {raw}"),
                )
                .map(RepoRelativePath::into_inner)
            })
            .transpose()?;
        // Sin proveedor no se lee nada del repositorio.
        self.completion.ensure_configured().await?;
        let compare = self.compare.as_ref();
        let range = resolve_range(compare, &p.repo, &target).await?;
        if range.identical() {
            return Ok(AiReviewReportDto::default());
        }
        let from = range.from();
        let raw = match path {
            Some(path) => {
                compare
                    .file_diff(&p.repo, from, &range.head_hash, &path)
                    .await?
            }
            None => self.git.full_diff(&p.repo, from, &range.head_hash).await?,
        };
        let diff = budget_diff(&raw, MAX_AI_DIFF_CHARS, &self.policy);
        let mut report = AiReviewReportDto {
            omitted: diff.omitted.clone(),
            truncated: diff.truncated.clone(),
            ..Default::default()
        };
        if diff.files.is_empty() {
            return Ok(report);
        }
        let prompt = Prompt {
            system: review_system_prompt(self.completion.language().await?),
            messages: vec![PromptMessage {
                role: ChatRole::User,
                content: improvements_user_prompt("", &diff),
            }]
            .into(),
            max_tokens: AI_MAX_TOKENS,
        };
        let done = self
            .completion
            .run_with_effort(prompt, ReasoningEffort::Auto, ctx)
            .await?;
        report.suggestions = parse_findings(&done.text, &diff.files);
        report.incomplete = done.truncated || is_broken_json(&done.text);
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arka_contract::{
        AiProviderKind, CommitFileDto, ReviewSeverityDto, ReviewSuggestionDto, ReviewTargetDto,
    };

    use super::*;
    use crate::assistant::application::AiProviderRegistry;
    use crate::assistant::application::fakes::{FakeAi, MemorySecrets};
    use crate::assistant::application::ports::{SecretStore, secret_key};
    use crate::assistant::domain::AiSettingsState;
    use crate::review::application::fakes::{FakeReviewGateway, FakeReviewGit, SeqDraftIds};
    use crate::review::domain::ReviewBook;
    use crate::shared::testing::run;
    use crate::shared::{DocumentStore, FixedClock, InMemoryDocumentStore};
    use crate::version_control::application::fakes::FakeCompare;

    const MB: &str = "1111111111111111111111111111111111111111";
    const OLD_HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn base() -> String {
        "b".repeat(40)
    }
    fn head() -> String {
        "c".repeat(40)
    }

    fn file(path: &str) -> CommitFileDto {
        CommitFileDto {
            path: path.into(),
            original_path: None,
            status: "M".into(),
            additions: 1,
            deletions: 1,
        }
    }

    fn compare() -> FakeCompare {
        FakeCompare {
            refs: HashMap::from([
                ("origin/main".to_string(), base()),
                ("origin/x".to_string(), head()),
                (OLD_HEAD.to_string(), OLD_HEAD.to_string()),
            ]),
            merge_base: format!("{MB}\n"),
            files: vec![file("src/a.rs"), file("src/b.rs"), file("docs/c.md")],
            diff: "diff --git a/src/a.rs b/src/a.rs\n@@ -1,1 +1,1 @@\n-x\n+y\n".into(),
            ..Default::default()
        }
    }

    fn blob(n: char) -> String {
        n.to_string().repeat(40)
    }

    fn raw() -> String {
        let z = "0".repeat(40);
        format!(
            ":100644 100644 {z} {} M\0src/a.rs\0:100644 100644 {z} {} M\0src/b.rs\0:100644 100644 {z} {} M\0docs/c.md\0",
            blob('1'),
            blob('2'),
            blob('3')
        )
    }

    fn target(pr: Option<u32>) -> ReviewTargetDto {
        ReviewTargetDto {
            base: "origin/main".into(),
            head: "origin/x".into(),
            pr,
        }
    }

    struct Setup {
        compare: Arc<FakeCompare>,
        git: Arc<FakeReviewGit>,
        store: Arc<InMemoryDocumentStore<ReviewBook>>,
        gateway: Arc<FakeReviewGateway>,
    }

    fn setup_with(compare: FakeCompare, gateway: FakeReviewGateway) -> Setup {
        Setup {
            compare: Arc::new(compare),
            git: Arc::new(FakeReviewGit {
                raw: raw(),
                full: "diff --git a/src/a.rs b/src/a.rs\n@@ -1,1 +1,1 @@\n-x\n+y\n".into(),
                ..Default::default()
            }),
            store: Arc::new(InMemoryDocumentStore::new(ReviewBook::default())),
            gateway: Arc::new(gateway),
        }
    }

    fn setup() -> Setup {
        setup_with(compare(), FakeReviewGateway::default())
    }

    impl Setup {
        fn open(&self, pr: Option<u32>) -> AppResult<ReviewDto> {
            run(
                &OpenReviewHandler::new(self.compare.clone(), self.git.clone(), self.store.clone()),
                ReviewOpen {
                    repo: "/r".into(),
                    target: target(pr),
                },
            )
        }

        fn mark(&self, path: &str, blob: &str, reviewed: bool) -> AppResult<()> {
            run(
                &MarkReviewFileHandler::new(self.store.clone()),
                MarkReviewFile {
                    repo: "/r".into(),
                    target: target(Some(7)),
                    path: path.into(),
                    blob: blob.into(),
                    reviewed,
                },
            )
        }

        fn save(&self, id: Option<&str>, line: u32, body: &str, commit: &str) -> AppResult<String> {
            run(
                &SaveReviewDraftHandler::new(
                    self.store.clone(),
                    Arc::new(SeqDraftIds::default()),
                    Arc::new(FixedClock::at("2026-12-09T10:00:00Z")),
                ),
                SaveReviewDraft {
                    repo: "/r".into(),
                    target: target(Some(7)),
                    id: id.map(str::to_string),
                    path: "src/a.rs".into(),
                    line,
                    side: ReviewSideDto::Right,
                    body: body.into(),
                    commit: commit.into(),
                },
            )
        }

        fn publish(&self, pr: Option<u32>) -> AppResult<()> {
            run(
                &PublishReviewHandler::new(
                    self.compare.clone(),
                    self.store.clone(),
                    self.gateway.clone(),
                ),
                PublishReview {
                    repo: "/r".into(),
                    target: target(pr),
                    body: "  Gracias  ".into(),
                },
            )
        }
    }

    #[test]
    fn f_33_1_abre_la_revision_desde_el_merge_base_con_los_blobs_del_head() {
        let s = setup();
        let dto = s.open(Some(7)).unwrap();
        assert_eq!(dto.total, 3);
        assert_eq!(dto.reviewed, 0);
        assert_eq!(dto.head_hash, head());
        assert_eq!(dto.merge_base.as_deref(), Some(MB));
        assert_eq!(dto.files[0].blob, blob('1'));
        assert_eq!(dto.files[0].state, ReviewFileStateDto::Pending);
        assert!(
            s.compare
                .calls()
                .contains(&format!("files:{MB}..{}", head()))
        );
        assert_eq!(s.git.calls(), vec![format!("raw:{MB}..{}", head())]);
    }

    #[test]
    fn f_33_1_una_ref_sin_fetch_explica_que_hay_que_traerla() {
        let s = setup();
        let e = run(
            &OpenReviewHandler::new(s.compare.clone(), s.git.clone(), s.store.clone()),
            ReviewOpen {
                repo: "/r".into(),
                target: ReviewTargetDto {
                    base: "origin/main".into(),
                    head: "origin/sin-fetch".into(),
                    pr: Some(7),
                },
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "review.unknown-ref");
        assert!(e.message.contains("fetch"));
    }

    #[test]
    fn f_33_1_dos_refs_iguales_no_tienen_archivos() {
        let mut c = compare();
        c.refs.insert("origin/x".into(), base());
        let s = setup_with(c, FakeReviewGateway::default());
        let dto = s.open(None).unwrap();
        assert_eq!(dto.total, 0);
        assert!(s.git.calls().is_empty());
    }

    #[test]
    fn f_33_2_marcar_archivos_suma_progreso_y_un_blob_nuevo_lo_devuelve_a_pendiente() {
        let s = setup();
        s.mark("src/a.rs", &blob('1'), true).unwrap();
        s.mark("src/b.rs", &blob('9'), true).unwrap();
        let dto = s.open(Some(7)).unwrap();
        assert_eq!(dto.reviewed, 1);
        assert_eq!(dto.files[0].state, ReviewFileStateDto::Reviewed);
        assert_eq!(dto.files[1].state, ReviewFileStateDto::Changed);
        s.mark("src/a.rs", &blob('1'), false).unwrap();
        assert_eq!(s.open(Some(7)).unwrap().reviewed, 0);
    }

    #[test]
    fn f_33_2_rechaza_rutas_y_blobs_no_validos() {
        let s = setup();
        assert_eq!(
            s.mark("../x", &blob('1'), true).unwrap_err().code,
            "review.invalid-path"
        );
        assert_eq!(
            s.mark("a.rs", "no-hex", true).unwrap_err().code,
            "review.invalid-blob"
        );
        // Un archivo borrado tiene blob vacío y también se puede marcar.
        s.mark("viejo.rs", "", true).unwrap();
    }

    #[test]
    fn f_33_7_estado_de_cada_borrador_frente_al_head() {
        let mut c = compare();
        c.diffs.insert(
            format!("{OLD_HEAD}..{}:src/a.rs", head()),
            "@@ -1,1 +1,1 @@\n-x\n+y\n".into(),
        );
        let s = setup_with(c, FakeReviewGateway::default());
        let ids = Arc::new(SeqDraftIds::default());
        let handler = SaveReviewDraftHandler::new(
            s.store.clone(),
            ids,
            Arc::new(FixedClock::at("2026-12-09T10:00:00Z")),
        );
        let save = |line: u32, body: &str, commit: &str| {
            run(
                &handler,
                SaveReviewDraft {
                    repo: "/r".into(),
                    target: target(Some(7)),
                    id: None,
                    path: "src/a.rs".into(),
                    line,
                    side: ReviewSideDto::Right,
                    body: body.into(),
                    commit: commit.into(),
                },
            )
            .unwrap()
        };
        save(1, "En el head", &head());
        save(1, "Línea cambiada", OLD_HEAD);
        save(30, "Línea intacta", OLD_HEAD);
        let dto = s.open(Some(7)).unwrap();
        let status: Vec<_> = dto
            .drafts
            .iter()
            .map(|d| (d.body.as_str(), d.fix_status))
            .collect();
        assert_eq!(
            status,
            vec![
                ("En el head", FixStatusDto::Current),
                ("Línea cambiada", FixStatusDto::PossiblyFixed),
                ("Línea intacta", FixStatusDto::Pending),
            ]
        );
        assert!(dto.drafts.iter().all(|d| d.draft));
        assert_eq!(dto.drafts[0].created_at, "2026-12-09T10:00:00Z");
    }

    #[test]
    fn audit_p8_el_seguimiento_de_los_borradores_va_en_paralelo() {
        let s = setup();
        let handler = SaveReviewDraftHandler::new(
            s.store.clone(),
            Arc::new(SeqDraftIds::default()),
            Arc::new(FixedClock::at("2026-12-09T10:00:00Z")),
        );
        for line in 1..=4 {
            run(
                &handler,
                SaveReviewDraft {
                    repo: "/r".into(),
                    target: target(Some(7)),
                    id: None,
                    path: "src/a.rs".into(),
                    line,
                    side: ReviewSideDto::Right,
                    body: "Borrador antiguo".into(),
                    commit: OLD_HEAD.into(),
                },
            )
            .unwrap();
        }
        let dto = s.open(Some(7)).unwrap();
        assert_eq!(dto.drafts.len(), 4);
        assert!(
            dto.drafts.iter().map(|d| d.line).eq(1..=4),
            "conserva el orden de los borradores"
        );
        assert!(
            s.compare.max_diffs_in_flight() > 1,
            "los diffs de seguimiento se piden a la vez"
        );
    }

    #[test]
    fn f_33_3_editar_y_borrar_un_borrador() {
        let s = setup();
        let id = s.save(None, 3, "Primero", &head()).unwrap();
        assert_eq!(s.save(Some(&id), 4, "Editado", &head()).unwrap(), id);
        let dto = s.open(Some(7)).unwrap();
        assert_eq!(dto.drafts.len(), 1);
        assert_eq!(
            (dto.drafts[0].line, dto.drafts[0].body.as_str()),
            (4, "Editado")
        );
        assert_eq!(
            s.save(Some("no-existe"), 4, "x", &head()).unwrap_err().code,
            "review.draft-not-found"
        );
        assert_eq!(
            s.save(None, 4, "  ", &head()).unwrap_err().code,
            "review.empty-comment"
        );
        let delete = |id: &str| {
            run(
                &DeleteReviewDraftHandler::new(s.store.clone()),
                DeleteReviewDraft {
                    repo: "/r".into(),
                    target: target(Some(7)),
                    id: id.into(),
                },
            )
        };
        delete(&id).unwrap();
        assert_eq!(delete(&id).unwrap_err().code, "review.draft-not-found");
        assert!(s.open(Some(7)).unwrap().drafts.is_empty());
    }

    #[test]
    fn f_33_4_publica_una_unica_revision_y_borra_los_borradores() {
        let s = setup();
        let ids = Arc::new(SeqDraftIds::default());
        let handler = SaveReviewDraftHandler::new(
            s.store.clone(),
            ids,
            Arc::new(FixedClock::at("2026-12-09T10:00:00Z")),
        );
        for (line, body) in [(3, "Uno"), (8, "Dos")] {
            run(
                &handler,
                SaveReviewDraft {
                    repo: "/r".into(),
                    target: target(Some(7)),
                    id: None,
                    path: "src/a.rs".into(),
                    line,
                    side: ReviewSideDto::Right,
                    body: body.into(),
                    commit: head(),
                },
            )
            .unwrap();
        }
        s.publish(Some(7)).unwrap();
        let published = s.gateway.published();
        assert_eq!(published.len(), 1);
        let (number, review) = &published[0];
        assert_eq!(*number, 7);
        assert_eq!(review.commit_id, head());
        assert_eq!(review.body, "Gracias");
        assert_eq!(
            review.comments,
            vec![
                SubmissionComment {
                    path: "src/a.rs".into(),
                    line: 3,
                    side: ReviewSideDto::Right,
                    body: "Uno".into(),
                },
                SubmissionComment {
                    path: "src/a.rs".into(),
                    line: 8,
                    side: ReviewSideDto::Right,
                    body: "Dos".into(),
                },
            ]
        );
        assert!(s.open(Some(7)).unwrap().drafts.is_empty());
        assert_eq!(s.publish(Some(7)).unwrap_err().code, "review.no-drafts");
    }

    #[test]
    fn f_33_4_no_publica_ramas_y_conserva_los_borradores_si_falla() {
        let s = setup_with(
            compare(),
            FakeReviewGateway {
                publish_error: Some(DomainError::new("gh.not-authenticated", "Sin sesión")),
                ..Default::default()
            },
        );
        assert_eq!(s.publish(None).unwrap_err().code, "review.not-a-pr");
        s.save(None, 3, "Uno", &head()).unwrap();
        assert_eq!(s.publish(Some(7)).unwrap_err().code, "gh.not-authenticated");
        assert_eq!(s.open(Some(7)).unwrap().drafts.len(), 1);
    }

    /// GitHub ancla cada comentario a su número de línea en `commit_id`.
    #[test]
    fn f_33_4_no_publica_borradores_cuya_linea_se_movio_con_el_head() {
        let mut c = compare();
        c.diffs.insert(
            format!("{OLD_HEAD}..{}:src/a.rs", head()),
            "@@ -5,2 +5,3 @@\n 5\n+nueva\n 6\n".into(),
        );
        c.missing = vec!["d".repeat(40)];
        let s = setup_with(c, FakeReviewGateway::default());
        let save = SaveReviewDraftHandler::new(
            s.store.clone(),
            Arc::new(SeqDraftIds::default()),
            Arc::new(FixedClock::at("2026-12-09T10:00:00Z")),
        );
        for (line, commit) in [(3, OLD_HEAD), (8, OLD_HEAD), (9, &"d".repeat(40))] {
            run(
                &save,
                SaveReviewDraft {
                    repo: "/r".into(),
                    target: target(Some(7)),
                    id: None,
                    path: "src/a.rs".into(),
                    line,
                    side: ReviewSideDto::Right,
                    body: format!("L{line}"),
                    commit: commit.into(),
                },
            )
            .unwrap();
        }
        let e = s.publish(Some(7)).unwrap_err();
        assert_eq!(e.code, "review.stale-drafts");
        assert!(
            e.message.contains("src/a.rs:8, src/a.rs:9"),
            "{}",
            e.message
        );
        assert!(!e.message.contains("src/a.rs:3"), "{}", e.message);
        assert!(s.gateway.published().is_empty());
        let drafts = s.open(Some(7)).unwrap().drafts;
        assert_eq!(drafts.len(), 3, "no se pierde ninguno");

        // Al volver a guardarlos sobre el head actual se publican.
        for d in drafts.iter().filter(|d| d.line > 3) {
            s.save(Some(&d.id), d.line, &d.body, &head()).unwrap();
        }
        s.publish(Some(7)).unwrap();
        assert_eq!(s.gateway.published()[0].1.comments.len(), 3);
    }

    fn published(
        id: &str,
        line: Option<u32>,
        original_line: Option<u32>,
        commit: &str,
    ) -> PublishedComment {
        PublishedComment {
            id: id.into(),
            path: "src/a.rs".into(),
            line,
            original_line,
            side: ReviewSideDto::Right,
            body: format!("comentario {id}"),
            author: "luis".into(),
            url: format!("https://github.com/o/r/pull/7#discussion_r{id}"),
            created_at: "2026-12-01T10:00:00Z".into(),
            original_commit: commit.into(),
        }
    }

    #[test]
    fn f_33_5_y_f_33_7_comentarios_publicados_con_seguimiento() {
        let mut c = compare();
        c.diffs.insert(
            format!("{OLD_HEAD}..{}:src/a.rs", head()),
            "@@ -1,1 +1,1 @@\n-x\n+y\n".into(),
        );
        c.missing = vec!["dddddddddddddddddddddddddddddddddddddddd".into()];
        let gateway = FakeReviewGateway {
            comments: vec![
                published("1", Some(1), Some(1), &head()),
                published("2", None, Some(1), OLD_HEAD),
                published("3", Some(12), Some(10), OLD_HEAD),
                published("4", Some(5), Some(5), &"d".repeat(40)),
                published("5", None, None, &head()),
            ],
            ..Default::default()
        };
        let s = setup_with(c, gateway);
        let list = run(
            &ReviewPrCommentsHandler::new(s.compare.clone(), s.gateway.clone()),
            ReviewPrComments {
                repo: "/r".into(),
                target: target(Some(7)),
            },
        )
        .unwrap();
        let got: Vec<_> = list
            .iter()
            .map(|c| (c.id.as_str(), c.line, c.fix_status))
            .collect();
        assert_eq!(
            got,
            vec![
                ("1", 1, FixStatusDto::Current),
                ("2", 1, FixStatusDto::PossiblyFixed),
                ("3", 12, FixStatusDto::Pending),
                ("4", 5, FixStatusDto::Unknown),
            ]
        );
        assert!(list.iter().all(|c| !c.draft));
        assert_eq!(list[0].author.as_deref(), Some("luis"));
        // Una revisión de rama no tiene comentarios publicados.
        let none = run(
            &ReviewPrCommentsHandler::new(s.compare.clone(), s.gateway.clone()),
            ReviewPrComments {
                repo: "/r".into(),
                target: target(None),
            },
        )
        .unwrap();
        assert!(none.is_empty());
    }

    struct AiSetup {
        s: Setup,
        ai: Arc<FakeAi>,
        handler: ReviewWithAiHandler,
    }

    fn ai_setup(reply: AppResult<String>, configured: bool) -> AiSetup {
        ai_setup_with(setup(), FakeAi::new(reply), configured)
    }

    fn ai_setup_with(s: Setup, ai: FakeAi, configured: bool) -> AiSetup {
        let ai = Arc::new(ai);
        let store = Arc::new(InMemoryDocumentStore::new(AiSettingsState {
            active_provider: configured.then_some(AiProviderKind::Openrouter),
            ..Default::default()
        }));
        let secrets = Arc::new(MemorySecrets::default());
        futures::executor::block_on(secrets.set(&secret_key(AiProviderKind::Openrouter), "sk-x"))
            .unwrap();
        let registry = Arc::new(AiProviderRegistry::new(vec![ai.clone()]));
        let handler = ReviewWithAiHandler::new(
            Completion::new(store, secrets, registry),
            s.compare.clone(),
            s.git.clone(),
        );
        AiSetup { s, ai, handler }
    }

    fn ask(a: &AiSetup, path: Option<&str>) -> AppResult<Vec<ReviewSuggestionDto>> {
        report(a, path).map(|r| r.suggestions)
    }

    fn report(a: &AiSetup, path: Option<&str>) -> AppResult<AiReviewReportDto> {
        run(
            &a.handler,
            ReviewWithAi {
                repo: "/r".into(),
                target: target(Some(7)),
                path: path.map(str::to_string),
            },
        )
    }

    #[test]
    fn f_33_6_la_ia_devuelve_sugerencias_solo_de_archivos_del_cambio() {
        let a = ai_setup(
            Ok(r#"```json
{"findings":[{"path":"src/a.rs","line":1,"severity":"error","message":"Falta validar"},{"path":"otro.rs","line":1,"message":"x"}]}
```"#
                .into()),
            true,
        );
        let got = ask(&a, None).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].severity, ReviewSeverityDto::Error);
        let (req, key) = &a.ai.requests()[0];
        assert_eq!(key, "sk-x");
        assert!(req.system.contains("\"findings\""));
        assert!(req.messages[0].content.contains("R1 + y"));
        assert!(a.s.git.calls().contains(&format!("full:{MB}..{}", head())));
    }

    #[test]
    fn f_33_6_por_archivo_usa_solo_su_diff() {
        let a = ai_setup(
            Ok(r#"[{"path":"src/a.rs","line":1,"message":"ok"},{"path":"src/b.rs","line":1,"message":"otro archivo"}]"#.into()),
            true,
        );
        let got = ask(&a, Some("src/a.rs")).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, "src/a.rs");
        assert!(
            a.s.compare
                .calls()
                .contains(&format!("diff:{MB}..{}:src/a.rs", head()))
        );
        assert!(a.s.git.calls().is_empty());
    }

    #[test]
    fn f_33_6_no_envia_archivos_de_secretos_lockfiles_ni_binarios_y_lo_dice() {
        let mut s = setup();
        s.git = Arc::new(FakeReviewGit {
            full: "diff --git a/.env b/.env\n@@ -0,0 +1 @@\n+CLAVE_RARA=zzz\n\
                   diff --git a/Cargo.lock b/Cargo.lock\n@@ -1 +1 @@\n+ruido\n\
                   diff --git a/logo.png b/logo.png\nBinary files a/logo.png and b/logo.png differ\n\
                   diff --git a/src/a.rs b/src/a.rs\n@@ -1 +1 @@\n-x\n+y\n"
                .into(),
            ..Default::default()
        });
        let a = ai_setup_with(s, FakeAi::new(Ok(r#"{"findings":[]}"#.into())), true);
        let r = report(&a, None).unwrap();
        assert_eq!(r.omitted, [".env", "Cargo.lock", "logo.png"]);
        assert!(r.truncated.is_empty() && !r.incomplete);
        let sent = &a.ai.requests()[0].0.messages[0].content;
        assert!(!sent.contains("CLAVE_RARA") && !sent.contains("ruido"));
        assert!(sent.contains("R1 + y"));

        // Pedir la revisión del propio archivo tampoco lo envía (ni llama al modelo).
        let secret = FakeCompare {
            diff: "diff --git a/.env b/.env\n@@ -0,0 +1 @@\n+CLAVE_RARA=zzz\n".into(),
            ..compare()
        };
        let s = setup_with(secret, FakeReviewGateway::default());
        let a = ai_setup_with(s, FakeAi::new(Ok("{}".into())), true);
        assert_eq!(report(&a, Some(".env")).unwrap().omitted, [".env"]);
        assert!(a.ai.requests().is_empty());
    }

    #[test]
    fn f_33_6_avisa_si_el_diff_o_la_respuesta_se_cortan() {
        let mut s = setup();
        let big = "+línea larga de relleno\n".repeat(5_000);
        s.git = Arc::new(FakeReviewGit {
            full: format!("diff --git a/src/a.rs b/src/a.rs\n@@ -0,0 +1,5000 @@\n{big}"),
            ..Default::default()
        });
        let mut ai = FakeAi::new(Ok(
            r#"{"findings":[{"path":"src/a.rs","line":1,"message":"uno"},{"path":"src/a.rs","line":2,"message":"dos"},{"pa"#.into(),
        ));
        ai.truncated = true;
        let r = report(&ai_setup_with(s, ai, true), None).unwrap();
        assert_eq!(r.truncated, ["src/a.rs"]);
        assert_eq!(r.suggestions.len(), 2);
        assert!(r.incomplete);

        // Ilegible no es «sin hallazgos», aunque el proveedor no avise del corte.
        let r = report(&ai_setup(Ok(r#"{"findings":["#.into()), true), None).unwrap();
        assert!(r.suggestions.is_empty() && r.incomplete);
    }

    /// S7 (#414): la revisión con IA redacta el `$HOME` inyectado antes de enviar el diff.
    #[test]
    fn s7_review_ai_redacta_el_home_con_la_politica() {
        use crate::review::application::fakes::FakeReviewGit;
        let s = setup_with(compare(), FakeReviewGateway::default());
        let ai = Arc::new(FakeAi::new(Ok(r#"{"findings":[]}"#.into())));
        let store = Arc::new(InMemoryDocumentStore::new(AiSettingsState {
            active_provider: Some(AiProviderKind::Openrouter),
            ..Default::default()
        }));
        let secrets = Arc::new(MemorySecrets::default());
        futures::executor::block_on(secrets.set(&secret_key(AiProviderKind::Openrouter), "sk-x"))
            .unwrap();
        let registry = Arc::new(AiProviderRegistry::new(vec![ai.clone()]));
        let git = Arc::new(FakeReviewGit {
            full: "diff --git a/src/a.rs b/src/a.rs\n@@ -1,1 +1,1 @@\n-x\n+const p = \"/home/ana/secreto/a.rs\";\n".into(),
            ..Default::default()
        });
        let handler = ReviewWithAiHandler::new(
            Completion::new(store, secrets, registry),
            s.compare.clone(),
            git,
        )
        .with_secrets_policy(crate::shared::ai::SecretsPolicy::new("/home/ana"));
        run(
            &handler,
            ReviewWithAi {
                repo: "/r".into(),
                target: target(Some(7)),
                path: None,
            },
        )
        .unwrap();
        let content = &ai.requests()[0].0.messages[0].content;
        assert!(!content.contains("/home/ana"), "{content}");
        assert!(content.contains("$HOME/secreto/a.rs"), "{content}");
    }

    #[test]
    fn f_33_6_sin_proveedor_no_lee_el_repositorio_y_sin_json_no_hay_sugerencias() {
        let a = ai_setup(Ok("todo bien".into()), false);
        assert_eq!(ask(&a, None).unwrap_err().code, "ai.not-configured");
        assert!(a.s.compare.calls().is_empty());
        let b = ai_setup(Ok("No encuentro problemas.".into()), true);
        assert!(ask(&b, None).unwrap().is_empty());
        assert_eq!(
            ask(&b, Some("../x")).unwrap_err().code,
            "review.invalid-path"
        );
    }

    #[test]
    fn f_33_2_el_estado_se_guarda_por_repositorio_y_revision() {
        let s = setup();
        s.mark("src/a.rs", &blob('1'), true).unwrap();
        let book = futures::executor::block_on(s.store.load()).unwrap();
        assert!(book.record("/r", "pr#7").is_some());
        assert!(book.record("/r", "branch:origin/main...origin/x").is_none());
    }
}
