//! F-30: comparar ramas, tags y commits sobre git real en carpetas temporales.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{CompareStateDto, VcCompareFileDiff, VcCompareRefs};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::{
    CompareFileDiffQueryHandler, CompareRefsQueryHandler,
};
use arka_infra::{GitRefCompare, GitRunner};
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
            .prefix("arka-compare-")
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
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.commit_as("Ana", "a.txt", "uno\n", "inicial").await;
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

    async fn commit_as(&self, author: &str, file: &str, content: &str, message: &str) {
        let path = self.dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(path, content).expect("write");
        self.sh(&["add", "--", file]).await;
        let who = format!("{author} <{}@x.com>", author.to_lowercase());
        self.sh(&["commit", "-q", "--author", &who, "-m", message])
            .await;
    }

    fn handler(&self) -> CompareRefsQueryHandler {
        CompareRefsQueryHandler::new(Arc::new(GitRefCompare::new(self.git.clone())))
    }

    async fn compare(&self, base: &str, compared: &str) -> arka_contract::RefsComparisonDto {
        self.handler()
            .handle(
                VcCompareRefs {
                    repo: self.root(),
                    base: base.into(),
                    compared: compared.into(),
                },
                &Ctx::default(),
            )
            .await
            .expect("compare")
    }
}

#[tokio::test]
async fn f_30_rama_divergida_muestra_merge_base_y_solo_lo_de_cada_lado() {
    let sb = Sandbox::new().await;
    let fork = sb.sh(&["rev-parse", "HEAD"]).await;
    sb.sh(&["checkout", "-q", "-b", "feature/x"]).await;
    sb.commit_as("Ana", "src/nuevo.rs", "fn x() {}\n", "feat: nuevo")
        .await;
    sb.commit_as("Luis", "a.txt", "uno\ndos\n", "feat: a en feature")
        .await;
    sb.sh(&["checkout", "-q", "main"]).await;
    sb.commit_as("Eva", "a.txt", "cero\nuno\n", "fix: a en main")
        .await;

    let dto = sb.compare("main", "feature/x").await;
    assert_eq!(dto.state, CompareStateDto::Diverged);
    assert_eq!((dto.ahead, dto.behind), (2, 1));
    assert_eq!(dto.merge_base.as_deref(), Some(fork.as_str()));
    let ahead: Vec<&str> = dto
        .ahead_commits
        .iter()
        .map(|c| c.summary.as_str())
        .collect();
    assert_eq!(ahead, vec!["feat: a en feature", "feat: nuevo"]);
    assert_eq!(dto.ahead_commits[0].author_name, "Luis");
    assert_eq!(dto.ahead_commits[1].files, vec!["src/nuevo.rs"]);
    assert_eq!(dto.behind_commits[0].summary, "fix: a en main");
    assert_eq!(dto.behind_commits[0].author_email, "eva@x.com");

    // Solo los archivos que cambió la comparada desde el merge base.
    let mut files: Vec<(String, String, u32)> = dto
        .files
        .iter()
        .map(|f| (f.path.clone(), f.status.clone(), f.additions))
        .collect();
    files.sort();
    assert_eq!(
        files,
        vec![
            ("a.txt".into(), "M".into(), 1),
            ("src/nuevo.rs".into(), "A".into(), 1),
        ]
    );
    assert_eq!(dto.base_paths, vec!["a.txt"]);

    let diff = CompareFileDiffQueryHandler::new(Arc::new(GitRefCompare::new(sb.git.clone())))
        .handle(
            VcCompareFileDiff {
                repo: sb.root(),
                base: "main".into(),
                compared: "feature/x".into(),
                path: "a.txt".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(diff.contains("+dos"), "{diff}");
    assert!(
        !diff.contains("cero"),
        "el diff no incluye lo de la base: {diff}"
    );
}

#[tokio::test]
async fn f_30_fast_forward_tags_y_hashes() {
    let sb = Sandbox::new().await;
    sb.sh(&["tag", "v1.0"]).await;
    sb.commit_as("Ana", "b.txt", "b\n", "feat: b").await;
    sb.sh(&["mv", "b.txt", "c.txt"]).await;
    sb.sh(&["commit", "-q", "-m", "refactor: renombra"]).await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await;

    let dto = sb.compare("v1.0", &head[..10]).await;
    assert_eq!(dto.state, CompareStateDto::FastForward);
    assert_eq!((dto.ahead, dto.behind), (2, 0));
    assert_eq!(dto.files.len(), 1);
    assert_eq!(dto.files[0].path, "c.txt");
    assert_eq!(dto.files[0].status, "A");

    let back = sb.compare("main", "v1.0").await;
    assert_eq!(back.state, CompareStateDto::Behind);
    assert_eq!(back.behind_commits.len(), 2);
    assert!(back.files.is_empty());

    let same = sb.compare("main", "HEAD").await;
    assert_eq!(same.state, CompareStateDto::Identical);
}

#[tokio::test]
async fn f_30_renombrados_y_refs_desconocidas() {
    let sb = Sandbox::new().await;
    sb.sh(&["checkout", "-q", "-b", "mover"]).await;
    sb.sh(&["mv", "a.txt", "b.txt"]).await;
    sb.sh(&["commit", "-q", "-m", "mueve"]).await;
    let dto = sb.compare("main", "mover").await;
    assert_eq!(dto.files[0].status, "R");
    assert_eq!(dto.files[0].path, "b.txt");
    assert_eq!(dto.files[0].original_path.as_deref(), Some("a.txt"));

    let err = sb
        .handler()
        .handle(
            VcCompareRefs {
                repo: sb.root(),
                base: "main".into(),
                compared: "no-existe".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "compare.unknown-ref");
}

#[tokio::test]
async fn f_30_historias_sin_ancestro_comun() {
    let sb = Sandbox::new().await;
    sb.sh(&["checkout", "-q", "--orphan", "huerfana"]).await;
    sb.sh(&["rm", "-q", "-rf", "--cached", "."]).await;
    sb.commit_as("Ana", "z.txt", "z\n", "otra historia").await;
    let dto = sb.compare("main", "huerfana").await;
    assert_eq!(dto.merge_base, None);
    assert_eq!(dto.state, CompareStateDto::Diverged);
    assert_eq!((dto.ahead, dto.behind), (1, 1));
    assert!(dto.files.iter().any(|f| f.path == "z.txt"));
}
