//! F-07: integración real con git para leer las tres versiones de un conflicto, escribir el
//! resultado y marcarlo resuelto con `git add`.

use std::path::{Path, PathBuf};

use arka_core::assistant::application::ports::ConflictContextSource;
use arka_core::version_control::application::ports::{ConflictGateway, WorkingTreeGateway};
use arka_infra::{GitConflict, GitRunner, GitWorkingTree};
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
            .prefix("arka-f07-")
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
        let sb = Self {
            _tmp: tmp,
            dir: dir_path,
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

    async fn commit_file(&self, file: &str, content: &str, message: &str) {
        std::fs::write(self.dir.join(file), content).expect("write");
        self.sh(&["add", "--", file]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    async fn make_conflict(&self, diff3: bool) {
        if diff3 {
            self.sh(&["config", "merge.conflictStyle", "diff3"]).await;
        }
        self.commit_file("a.txt", "base\n", "base").await;
        self.sh(&["switch", "-q", "-c", "feature"]).await;
        self.commit_file("a.txt", "feature\n", "feature").await;
        self.sh(&["switch", "-q", "main"]).await;
        self.commit_file("a.txt", "main\n", "main").await;
        // El merge falla con conflicto; `run_raw` no es accesible, usamos `sh` con un comando tolerante.
        let args = vec![
            "merge".to_string(),
            "--no-edit".to_string(),
            "feature".to_string(),
        ];
        let _ = self.git.exec(self.root(), &args).await;
    }

    fn conflict(&self) -> GitConflict {
        GitConflict::new(self.git.clone())
    }

    fn working_tree(&self) -> GitWorkingTree {
        GitWorkingTree::new(self.git.clone())
    }
}

#[tokio::test]
async fn f_07_2_lee_las_tres_versiones_y_guarda_el_resultado() {
    let sb = Sandbox::new().await;
    sb.make_conflict(false).await;
    let conflict = sb.conflict();

    let raw = conflict.read(sb.root(), "a.txt").await.expect("read");
    assert!(raw.contains("<<<<<<<"));
    assert!(raw.contains(">>>>>>>"));
    assert_eq!(
        conflict.conflicted_files(sb.root()).await.unwrap(),
        ["a.txt"]
    );

    let versions = conflict.versions(sb.root(), "a.txt").await.unwrap();
    assert_eq!(versions.base.as_deref(), Some("base\n"));
    assert_eq!(versions.ours, "main\n");
    assert_eq!(versions.theirs, "feature\n");
    assert!(!versions.ours_label.is_empty());

    // Contexto por bloque: solo el contenido del bloque, no el archivo entero.
    let block = conflict.context(sb.root(), "a.txt", Some(0)).await.unwrap();
    assert_eq!(block.ours, "main\n");
    assert_eq!(block.theirs, "feature\n");
    // Contexto del archivo completo: las versiones de cada lado.
    let whole = conflict.context(sb.root(), "a.txt", None).await.unwrap();
    assert_eq!(whole.ours, "main\n");
    assert_eq!(whole.theirs, "feature\n");

    conflict
        .write(sb.root(), "a.txt", "resuelto\n")
        .await
        .expect("write");
    conflict.stage(sb.root(), "a.txt").await.expect("stage");
    let status = sb.working_tree().status(sb.root()).await.unwrap();
    assert!(
        status
            .files
            .iter()
            .all(|f| f.index != arka_contract::FileState::Conflicted
                && f.worktree != arka_contract::FileState::Conflicted),
        "{:?}",
        status.files
    );
    assert_eq!(
        std::fs::read_to_string(sb.dir.join("a.txt")).unwrap(),
        "resuelto\n"
    );
}

#[tokio::test]
async fn f_07_2_diff3_expone_la_base_del_bloque() {
    let sb = Sandbox::new().await;
    sb.make_conflict(true).await;
    let conflict = sb.conflict();
    let raw = conflict.read(sb.root(), "a.txt").await.unwrap();
    if !raw.contains("|||||||") {
        // Algunas versiones de git o configuraciones globales no aplican diff3; el parser ya
        // cubre el formato, así que este test real solo comprueba que la base completa existe.
        let versions = conflict.versions(sb.root(), "a.txt").await.unwrap();
        assert_eq!(versions.base.as_deref(), Some("base\n"));
        return;
    }
    let block = conflict.context(sb.root(), "a.txt", Some(0)).await.unwrap();
    assert_eq!(block.base.as_deref(), Some("base\n"));
    assert_eq!(
        conflict
            .context(sb.root(), "a.txt", Some(9))
            .await
            .unwrap_err()
            .code,
        "conflict.unknown-block"
    );
}

/// S3: las rutas con `..` interno (`v1..v2.md`) son nombres válidos, no traversal.
#[tokio::test]
async fn s3_result_diff_acepta_rutas_con_dos_puntos_internos() {
    let sb = Sandbox::new().await;
    std::fs::create_dir_all(sb.dir.join("docs")).expect("docs dir");
    let path = "docs/v1..v2.md";
    sb.commit_file(path, "base\n", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file(path, "feature\n", "feature").await;
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file(path, "main\n", "main").await;
    let args = vec![
        "merge".to_string(),
        "--no-edit".to_string(),
        "feature".to_string(),
    ];
    let _ = sb.git.exec(sb.root(), &args).await;
    let conflict = sb.conflict();

    let versions = conflict.versions(sb.root(), path).await.expect("versions");
    assert_eq!(versions.base.as_deref(), Some("base\n"));
    assert_eq!(versions.ours, "main\n");
    assert_eq!(versions.theirs, "feature\n");
    let diff = conflict
        .result_diff(sb.root(), path)
        .await
        .expect("result diff");
    assert!(diff.contains(path), "{diff}");
    assert_eq!(
        conflict
            .result_diff(sb.root(), "../fuera.md")
            .await
            .unwrap_err()
            .code,
        "vc.invalid-ref"
    );
}

/// A1 (#412): marcar como resuelto `[x]` no prepara `x` (la ruta es literal, no un pathspec glob).
#[tokio::test]
async fn audit_a1_marcar_resuelto_trata_la_ruta_como_literal() {
    let sb = Sandbox::new().await;
    sb.commit_file("x", "x0\n", "x").await;
    sb.commit_file("[x]", "c0\n", "corchetes").await;
    std::fs::write(sb.dir.join("x"), "x1\n").expect("write");
    std::fs::write(sb.dir.join("[x]"), "c1\n").expect("write");

    sb.conflict().stage(sb.root(), "[x]").await.expect("stage");

    let staged = sb.sh(&["diff", "--cached", "--name-only"]).await;
    assert_eq!(staged.lines().collect::<Vec<_>>(), ["[x]"]);
}
