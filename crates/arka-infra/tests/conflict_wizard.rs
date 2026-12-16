//! F-07.6: el Conflict Wizard lee de git real qué operación está detenida, entre qué lados,
//! en qué commit va («commit 2/3») y el diff final de cada archivo antes de marcarlo.

use std::path::{Path, PathBuf};

use arka_contract::RepoOperation;
use arka_core::version_control::application::ports::{ConflictGateway, IntegrationGateway};
use arka_core::version_control::domain::{
    MergeStrategy, OperationStep, RebaseAction, RebasePlan, RebaseStep,
};
use arka_infra::{GitConflict, GitIntegration, GitRunner};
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
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-f076-")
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
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com")
            .with_env("GIT_EDITOR", "true");
        let work = dir.join("w");
        std::fs::create_dir(&work).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            dir: work,
            git,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.sh(&["config", "user.name", "Test"]).await;
        sb.sh(&["config", "user.email", "t@x.com"]).await;
        sb
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(self.root(), &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    /// Comando que se espera que falle por conflicto.
    async fn sh_conflict(&self, args: &[&str]) {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let _ = self.git.exec(self.root(), &args).await;
    }

    async fn commit_file(&self, file: &str, content: &str, message: &str) {
        std::fs::write(self.dir.join(file), content).expect("write");
        self.sh(&["add", "--", file]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    async fn short(&self, rev: &str) -> String {
        self.sh(&["rev-parse", "--short", rev])
            .await
            .trim()
            .to_string()
    }

    /// `feature` con A (sin conflicto), B (choca con main) y C (sin conflicto).
    async fn three_commits_with_conflict_in_second(&self) -> Vec<String> {
        self.commit_file("a.txt", "base\n", "base").await;
        self.sh(&["switch", "-q", "-c", "feature"]).await;
        self.commit_file("x.txt", "x\n", "A").await;
        self.commit_file("a.txt", "feature\n", "B").await;
        self.commit_file("y.txt", "y\n", "C").await;
        self.sh(&["switch", "-q", "main"]).await;
        self.commit_file("a.txt", "main\n", "main").await;
        self.sh(&["switch", "-q", "feature"]).await;
        self.sh(&["rev-list", "--reverse", "main..feature"])
            .await
            .lines()
            .map(str::to_string)
            .collect()
    }
}

#[tokio::test]
async fn f_07_6_merge_con_dos_archivos_resumen_revision_y_commit_de_merge() {
    let sb = Sandbox::new().await;
    sb.commit_file("a.txt", "base\n", "base").await;
    sb.commit_file("b.txt", "base\n", "base b").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "feature\n", "fa").await;
    sb.commit_file("b.txt", "feature\n", "fb").await;
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file("a.txt", "main\n", "ma").await;
    sb.commit_file("b.txt", "main\n", "mb").await;

    let integration = GitIntegration::new(sb.git.clone());
    let out = integration
        .merge(
            sb.root(),
            "feature",
            "main",
            MergeStrategy::NoFf,
            None,
            None,
        )
        .await
        .expect("merge");
    assert!(out.in_progress);

    let ctx = integration
        .operation_context(sb.root())
        .await
        .expect("context");
    assert_eq!(ctx.operation, Some(RepoOperation::Merge));
    assert_eq!(ctx.branch.as_deref(), Some("main"));
    assert_eq!(ctx.ours.as_deref(), Some("main"));
    assert_eq!(ctx.theirs.as_deref(), Some("feature"));
    assert_eq!(ctx.step, None);
    assert_eq!(ctx.conflicted_files, ["a.txt", "b.txt"]);

    // Revisión: el diff final va de HEAD (lado «nuestro») al resultado guardado.
    let conflict = GitConflict::new(sb.git.clone());
    for file in ["a.txt", "b.txt"] {
        conflict
            .write(sb.root(), file, "resuelto\n")
            .await
            .expect("write");
        let diff = conflict.result_diff(sb.root(), file).await.expect("diff");
        assert!(diff.contains("-main"), "{diff}");
        assert!(diff.contains("+resuelto"), "{diff}");
        assert!(!diff.contains("diff --cc"), "{diff}");
        conflict.stage(sb.root(), file).await.expect("stage");
    }
    let ctx = integration
        .operation_context(sb.root())
        .await
        .expect("context");
    assert!(ctx.conflicted_files.is_empty());

    let done = integration
        .continue_operation(sb.root())
        .await
        .expect("continue");
    assert!(!done.in_progress, "{}", done.message);
    let parents = sb.sh(&["rev-list", "--parents", "-n", "1", "HEAD"]).await;
    assert_eq!(parents.split_whitespace().count(), 3, "commit de merge");
}

#[tokio::test]
async fn f_07_6_el_rebase_de_arka_indica_el_commit_en_curso() {
    let sb = Sandbox::new().await;
    let hashes = sb.three_commits_with_conflict_in_second().await;
    let integration = GitIntegration::new(sb.git.clone());
    let plan = RebasePlan::new(
        hashes
            .iter()
            .map(|h| RebaseStep::new(h.clone(), RebaseAction::Pick))
            .collect(),
    )
    .expect("plan");
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(out.in_progress, "{}", out.message);

    let ctx = integration
        .operation_context(sb.root())
        .await
        .expect("context");
    assert_eq!(ctx.operation, Some(RepoOperation::Rebase));
    assert_eq!(ctx.step, OperationStep::new(2, 3));
    assert_eq!(ctx.branch.as_deref(), Some("feature"));
    assert_eq!(ctx.commit_summary.as_deref(), Some("B"));
    assert_eq!(ctx.theirs, Some(sb.short(&hashes[1]).await));
    assert_eq!(ctx.ours, Some(sb.short("HEAD").await));
    assert_eq!(ctx.conflicted_files, ["a.txt"]);
}

#[tokio::test]
async fn f_07_6_el_rebase_nativo_lee_msgnum_y_end() {
    let sb = Sandbox::new().await;
    let hashes = sb.three_commits_with_conflict_in_second().await;
    let onto = sb.short("main").await;
    sb.sh_conflict(&["rebase", "main"]).await;

    let integration = GitIntegration::new(sb.git.clone());
    let ctx = integration
        .operation_context(sb.root())
        .await
        .expect("context");
    assert_eq!(ctx.operation, Some(RepoOperation::Rebase));
    assert_eq!(ctx.step, OperationStep::new(2, 3));
    assert_eq!(ctx.branch.as_deref(), Some("feature"));
    assert_eq!(ctx.ours, Some(onto));
    assert_eq!(ctx.theirs, Some(sb.short(&hashes[1]).await));
    assert_eq!(ctx.commit_summary.as_deref(), Some("B"));
}

#[tokio::test]
async fn f_07_6_cherry_pick_y_stash_pop_tambien_se_describen() {
    let sb = Sandbox::new().await;
    sb.commit_file("a.txt", "base\n", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "feature\n", "cambio en feature")
        .await;
    let pick = sb.short("HEAD").await;
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file("a.txt", "main\n", "main").await;
    sb.sh_conflict(&["cherry-pick", "feature"]).await;

    let integration = GitIntegration::new(sb.git.clone());
    let ctx = integration
        .operation_context(sb.root())
        .await
        .expect("context");
    assert_eq!(ctx.operation, Some(RepoOperation::CherryPick));
    assert_eq!(ctx.theirs, Some(pick));
    assert_eq!(ctx.commit_summary.as_deref(), Some("cambio en feature"));
    integration.abort_operation(sb.root()).await.expect("abort");

    // stash pop: no hay operación de git, pero sí archivos sin fusionar que guiar.
    std::fs::write(sb.dir.join("a.txt"), "stash\n").expect("write");
    sb.sh(&["stash", "push", "-q"]).await;
    sb.commit_file("a.txt", "otro\n", "otro").await;
    sb.sh_conflict(&["stash", "pop"]).await;
    let ctx = integration
        .operation_context(sb.root())
        .await
        .expect("context");
    assert_eq!(ctx.operation, None);
    assert_eq!(ctx.branch.as_deref(), Some("main"));
    assert_eq!(ctx.conflicted_files, ["a.txt"]);
}
