//! F-05 (#407): resumen y borrado en lote de ramas sobre git real.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    BranchDeleteSkipDto, BranchDeleteStatusDto, DeleteBranches, UndoActionDto, UndoLastOperation,
    VcBranchDeletePreview, VcUndoPreview,
};
use arka_core::shared::{Ctx, FixedClock, Handler, InMemoryDocumentStore};
use arka_core::version_control::application::ports::BranchGateway;
use arka_core::version_control::application::{
    BranchDeletePreviewHandler, DeleteBranchesHandler, JournaledHandler, UndoLastOperationHandler,
    UndoPreviewHandler,
};
use arka_core::version_control::domain::OperationJournal;
use arka_infra::{GitBranches, GitRefs, GitRunner, GitWorkingTree, GitWorktrees};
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
}

impl Sandbox {
    fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-branch-delete-")
            .tempdir()
            .expect("tempdir");
        let dir = canonical(tmp.path());
        let global = dir.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        let dir_path = dir.join("w");
        std::fs::create_dir(&dir_path).expect("workdir");
        Self {
            _tmp: tmp,
            dir: dir_path,
            git,
        }
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    fn path(&self, child: &str) -> String {
        self.dir.join(child).to_string_lossy().into_owned()
    }

    async fn sh(&self, cwd: &str, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(cwd, &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn init(&self, cwd: &str) {
        self.sh(cwd, &["init", "-q", "-b", "main"]).await;
        self.sh(cwd, &["config", "user.name", "Test"]).await;
        self.sh(cwd, &["config", "user.email", "t@x.com"]).await;
    }

    async fn commit_file(&self, file: &str, content: &str, message: &str) {
        std::fs::write(self.dir.join(file), content).expect("write");
        self.sh(self.root(), &["add", "--", file]).await;
        self.sh(self.root(), &["commit", "-q", "-m", message]).await;
    }

    async fn branch_exists(&self, name: &str) -> bool {
        let refname = format!("refs/heads/{name}");
        self.git
            .exec(
                self.root(),
                &[
                    "rev-parse".into(),
                    "--verify".into(),
                    "--quiet".into(),
                    refname,
                ],
            )
            .await
            .is_ok()
    }
}

#[tokio::test]
async fn f_05_preview_y_borrado_en_lote_con_git_real() {
    let sb = Sandbox::new();
    let repo = sb.root();
    sb.init(repo).await;
    sb.commit_file("a.txt", "base\n", "inicial").await;
    sb.sh(repo, &["branch", "feature/merged"]).await;
    sb.sh(repo, &["branch", "feature/wip"]).await;
    sb.sh(repo, &["checkout", "-q", "-b", "feature/unmerged"])
        .await;
    sb.commit_file("b.txt", "avance\n", "avance").await;
    sb.sh(repo, &["checkout", "-q", "main"]).await;
    let wip_path = sb.path("wip");
    sb.sh(repo, &["worktree", "add", "-q", &wip_path, "feature/wip"])
        .await;

    let branches = Arc::new(GitBranches::new(sb.git.clone()));
    let worktrees = Arc::new(GitWorktrees::new(sb.git.clone()));
    let preview = BranchDeletePreviewHandler::new(branches.clone(), worktrees.clone());
    let names = vec![
        "main".to_string(),
        "feature/merged".to_string(),
        "feature/unmerged".to_string(),
        "feature/wip".to_string(),
        "feature/no".to_string(),
    ];
    let p = preview
        .handle(
            VcBranchDeletePreview {
                repo: repo.to_string(),
                names: names.clone(),
            },
            &Ctx::default(),
        )
        .await
        .expect("preview");
    assert_eq!(p.entries.len(), 5);
    assert_eq!(p.entries[0].skip, Some(BranchDeleteSkipDto::Current));
    assert_eq!(p.entries[1].skip, None);
    assert!(p.entries[1].merged);
    assert!(!p.entries[1].needs_force);
    assert_eq!(p.entries[2].skip, None);
    assert!(!p.entries[2].merged);
    assert!(p.entries[2].needs_force);
    assert_eq!(p.entries[3].skip, Some(BranchDeleteSkipDto::Worktree));
    assert_eq!(
        p.entries[3].worktree_paths,
        // git devuelve las rutas de los worktrees con `/` también en Windows.
        vec![
            canonical(Path::new(&wip_path))
                .to_string_lossy()
                .replace('\\', "/")
        ]
    );
    assert_eq!(p.entries[4].skip, Some(BranchDeleteSkipDto::NotFound));

    let delete = DeleteBranchesHandler::new(branches.clone(), worktrees.clone());
    let out = delete
        .handle(
            DeleteBranches {
                repo: repo.to_string(),
                names,
                force: false,
            },
            &Ctx::default(),
        )
        .await
        .expect("delete");
    let out = out.branch_results;
    let statuses: Vec<_> = out.iter().map(|r| (r.name.as_str(), r.status)).collect();
    assert_eq!(
        statuses,
        vec![
            ("main", BranchDeleteStatusDto::Skipped),
            ("feature/merged", BranchDeleteStatusDto::Deleted),
            ("feature/unmerged", BranchDeleteStatusDto::Failed),
            ("feature/wip", BranchDeleteStatusDto::Skipped),
            ("feature/no", BranchDeleteStatusDto::Skipped),
        ]
    );
    assert_eq!(out[2].code.as_deref(), Some("git.branch-not-merged"));
    assert!(!sb.branch_exists("feature/merged").await);
    assert!(sb.branch_exists("feature/unmerged").await);
    assert!(sb.branch_exists("feature/wip").await);
    assert!(sb.branch_exists("main").await);

    let forced = delete
        .handle(
            DeleteBranches {
                repo: repo.to_string(),
                names: vec!["feature/unmerged".into()],
                force: true,
            },
            &Ctx::default(),
        )
        .await
        .expect("forced delete");
    assert_eq!(
        forced.branch_results[0].status,
        BranchDeleteStatusDto::Deleted
    );
    assert!(!sb.branch_exists("feature/unmerged").await);
    assert_eq!(
        branches.list(repo).await.unwrap().local.len(),
        2,
        "quedan main y feature/wip, la rama del worktree"
    );
}

#[tokio::test]
async fn f_05_deshacer_un_borrado_en_lote_restaura_las_ramas_en_su_sha() {
    let sb = Sandbox::new();
    let repo = sb.root().to_string();
    sb.init(&repo).await;
    sb.commit_file("a.txt", "base\n", "inicial").await;
    let base_tip = sb.sh(&repo, &["rev-parse", "main"]).await;
    sb.sh(&repo, &["branch", "feature/a"]).await;
    sb.sh(&repo, &["branch", "feature/wip"]).await;
    sb.sh(&repo, &["checkout", "-q", "-b", "feature/b"]).await;
    sb.commit_file("b.txt", "avance\n", "avance").await;
    let b_tip = sb.sh(&repo, &["rev-parse", "feature/b"]).await;
    sb.sh(&repo, &["checkout", "-q", "main"]).await;
    let wip_path = sb.path("wip");
    sb.sh(&repo, &["worktree", "add", "-q", &wip_path, "feature/wip"])
        .await;

    let refs = Arc::new(GitRefs::new(sb.git.clone()));
    let wt = Arc::new(GitWorkingTree::new(sb.git.clone()));
    let branches = Arc::new(GitBranches::new(sb.git.clone()));
    let worktrees = Arc::new(GitWorktrees::new(sb.git.clone()));
    let store = Arc::new(InMemoryDocumentStore::new(OperationJournal::default()));
    let clock = Arc::new(FixedClock::at("2026-12-08T10:00:00Z"));
    let delete = JournaledHandler::new(
        DeleteBranchesHandler::new(branches.clone(), worktrees.clone()),
        refs.clone(),
        store.clone(),
        clock.clone(),
    );

    // Primer lote: solo feature/a se borra; feature/b falla por no estar fusionada.
    let out = delete
        .handle(
            DeleteBranches {
                repo: repo.clone(),
                names: vec![
                    "main".into(),
                    "feature/a".into(),
                    "feature/b".into(),
                    "feature/wip".into(),
                    "feature/no".into(),
                ],
                force: false,
            },
            &Ctx::default(),
        )
        .await
        .expect("delete batch");
    let statuses: Vec<_> = out
        .branch_results
        .iter()
        .map(|r| (r.name.as_str(), r.status))
        .collect();
    assert_eq!(
        statuses,
        vec![
            ("main", BranchDeleteStatusDto::Skipped),
            ("feature/a", BranchDeleteStatusDto::Deleted),
            ("feature/b", BranchDeleteStatusDto::Failed),
            ("feature/wip", BranchDeleteStatusDto::Skipped),
            ("feature/no", BranchDeleteStatusDto::Skipped),
        ]
    );
    assert!(!sb.branch_exists("feature/a").await);
    assert!(sb.branch_exists("feature/b").await);
    assert!(sb.branch_exists("feature/wip").await);

    let plan = UndoPreviewHandler::new(refs.clone(), wt.clone(), store.clone())
        .handle(VcUndoPreview { repo: repo.clone() }, &Ctx::default())
        .await
        .expect("undo preview");
    assert_eq!(plan.action, Some(UndoActionDto::RecreateBranches));
    let command = plan.command.clone().unwrap_or_default();
    assert!(command.contains("git branch feature/a"), "{command}");
    assert!(!command.contains("feature/b"), "{command}");
    assert!(!command.contains("feature/wip"), "{command}");
    let id = plan.entry.expect("journal entry").id;
    UndoLastOperationHandler::new(refs.clone(), wt.clone(), branches.clone(), store.clone())
        .handle(
            UndoLastOperation {
                repo: repo.clone(),
                entry_id: id,
            },
            &Ctx::default(),
        )
        .await
        .expect("undo batch");
    assert!(sb.branch_exists("feature/a").await);
    assert_eq!(sb.sh(&repo, &["rev-parse", "feature/a"]).await, base_tip);
    assert_eq!(sb.sh(&repo, &["rev-parse", "feature/b"]).await, b_tip);
    assert!(sb.branch_exists("feature/wip").await);

    // Segundo lote con forzado: se borran feature/a y feature/b; deshacer restaura ambas.
    delete
        .handle(
            DeleteBranches {
                repo: repo.clone(),
                names: vec!["feature/a".into(), "feature/b".into()],
                force: true,
            },
            &Ctx::default(),
        )
        .await
        .expect("forced batch");
    assert!(!sb.branch_exists("feature/a").await);
    assert!(!sb.branch_exists("feature/b").await);

    let plan = UndoPreviewHandler::new(refs.clone(), wt.clone(), store.clone())
        .handle(VcUndoPreview { repo: repo.clone() }, &Ctx::default())
        .await
        .expect("undo preview 2");
    assert_eq!(plan.action, Some(UndoActionDto::RecreateBranches));
    let command = plan.command.clone().unwrap_or_default();
    assert!(command.contains("git branch feature/a"), "{command}");
    assert!(command.contains("git branch feature/b"), "{command}");
    let id = plan.entry.expect("journal entry 2").id;
    UndoLastOperationHandler::new(refs.clone(), wt.clone(), branches.clone(), store.clone())
        .handle(
            UndoLastOperation {
                repo: repo.clone(),
                entry_id: id,
            },
            &Ctx::default(),
        )
        .await
        .expect("undo batch 2");
    assert_eq!(sb.sh(&repo, &["rev-parse", "feature/a"]).await, base_tip);
    assert_eq!(sb.sh(&repo, &["rev-parse", "feature/b"]).await, b_tip);
    assert_eq!(sb.sh(&repo, &["rev-parse", "main"]).await, base_tip);
    assert!(sb.branch_exists("feature/wip").await);
}
