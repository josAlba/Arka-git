//! F-33: revisión de código sobre git real en carpetas temporales.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    FixStatusDto, MarkReviewFile, ReviewFileStateDto, ReviewOpen, ReviewSideDto, ReviewTargetDto,
    SaveReviewDraft,
};
use arka_core::review::application::{
    MarkReviewFileHandler, OpenReviewHandler, ReviewGitReader, SaveReviewDraftHandler,
};
use arka_core::review::domain::ReviewBook;
use arka_core::shared::{Ctx, FixedClock, Handler, InMemoryDocumentStore};
use arka_infra::{GitRefCompare, GitReview, GitRunner, UuidIdGenerator};
use tempfile::TempDir;

fn canonical(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).expect("canonicalize");
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => c,
    }
}

struct Sandbox {
    _tmp: TempDir,
    dir: PathBuf,
    git: GitRunner,
    store: Arc<InMemoryDocumentStore<ReviewBook>>,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-review-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let global = base.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        let dir = base.join("w");
        std::fs::create_dir(&dir).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            dir,
            git,
            store: Arc::new(InMemoryDocumentStore::new(ReviewBook::default())),
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.commit("a.txt", &lines(1..=20), "inicial").await;
        sb
    }

    fn root(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(&self.root(), &args).await {
            Ok(out) => out.trim().to_string(),
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn commit(&self, file: &str, content: &str, message: &str) {
        let path = self.dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(path, content).expect("write");
        self.sh(&["add", "--", file]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    fn target() -> ReviewTargetDto {
        ReviewTargetDto {
            base: "main".into(),
            head: "feature/x".into(),
            pr: None,
        }
    }

    async fn open(&self) -> arka_contract::ReviewDto {
        OpenReviewHandler::new(
            Arc::new(GitRefCompare::new(self.git.clone())),
            Arc::new(GitReview::new(self.git.clone())),
            self.store.clone(),
        )
        .handle(
            ReviewOpen {
                repo: self.root(),
                target: Self::target(),
            },
            &Ctx::default(),
        )
        .await
        .expect("open")
    }
}

fn lines(range: std::ops::RangeInclusive<u32>) -> String {
    range.map(|n| format!("línea {n}\n")).collect()
}

#[tokio::test]
async fn f_33_raw_diff_da_el_blob_del_head() {
    let sb = Sandbox::new().await;
    sb.sh(&["checkout", "-q", "-b", "feature/x"]).await;
    sb.commit("src/b.rs", "fn b() {}\n", "feat: b").await;
    let base = sb.sh(&["rev-parse", "main"]).await;
    let raw = GitReview::new(sb.git.clone())
        .raw_diff(&sb.root(), &base, "feature/x")
        .await
        .unwrap();
    let blob = sb.sh(&["rev-parse", "feature/x:src/b.rs"]).await;
    assert!(raw.contains(&blob), "{raw:?}");
    let full = GitReview::new(sb.git.clone())
        .full_diff(&sb.root(), &base, "feature/x")
        .await
        .unwrap();
    assert!(full.contains("+fn b() {}"));
}

#[tokio::test]
async fn f_33_un_archivo_revisado_vuelve_a_pendiente_tras_un_commit_y_los_comentarios_se_siguen() {
    let sb = Sandbox::new().await;
    sb.sh(&["checkout", "-q", "-b", "feature/x"]).await;
    let mut content = lines(1..=20).replace("línea 5\n", "línea cinco\n");
    sb.commit("a.txt", &content, "feat: cinco").await;
    sb.commit("b.txt", "otro\n", "feat: b").await;

    let dto = sb.open().await;
    assert_eq!(dto.total, 2);
    let a = dto
        .files
        .iter()
        .find(|f| f.path == "a.txt")
        .unwrap()
        .clone();
    MarkReviewFileHandler::new(sb.store.clone())
        .handle(
            MarkReviewFile {
                repo: sb.root(),
                target: Sandbox::target(),
                path: a.path.clone(),
                blob: a.blob.clone(),
                reviewed: true,
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    let saver = SaveReviewDraftHandler::new(
        sb.store.clone(),
        Arc::new(UuidIdGenerator),
        Arc::new(FixedClock::at("2026-12-09T10:00:00Z")),
    );
    for (line, body) in [(5, "¿cinco en letra?"), (15, "otra cosa")] {
        saver
            .handle(
                SaveReviewDraft {
                    repo: sb.root(),
                    target: Sandbox::target(),
                    id: None,
                    path: "a.txt".into(),
                    line,
                    side: ReviewSideDto::Right,
                    body: body.into(),
                    commit: dto.head_hash.clone(),
                },
                &Ctx::default(),
            )
            .await
            .unwrap();
    }
    let reviewed = sb.open().await;
    assert_eq!(reviewed.reviewed, 1);
    assert!(
        reviewed
            .drafts
            .iter()
            .all(|d| d.fix_status == FixStatusDto::Current)
    );

    // Un commit nuevo cambia la línea 5 (comentada) y no la 15.
    content = content.replace("línea cinco\n", "línea 5 validada\n");
    sb.commit("a.txt", &content, "fix: cinco").await;
    let after = sb.open().await;
    assert_eq!(after.reviewed, 0);
    let a = after.files.iter().find(|f| f.path == "a.txt").unwrap();
    assert_eq!(a.state, ReviewFileStateDto::Changed);
    let status: Vec<_> = after
        .drafts
        .iter()
        .map(|d| (d.line, d.fix_status))
        .collect();
    assert_eq!(
        status,
        vec![
            (5, FixStatusDto::PossiblyFixed),
            (15, FixStatusDto::Pending)
        ]
    );
}
