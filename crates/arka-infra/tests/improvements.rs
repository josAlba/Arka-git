//! F-41: diff y mensajes de un commit y `git apply` de diffs sugeridos sobre git real.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{ApplySuggestedPatch, CheckSuggestedPatch};
use arka_core::review::application::{
    ApplySuggestedPatchHandler, CheckSuggestedPatchHandler, ReviewGitReader, SuggestedPatchGateway,
};
use arka_core::review::domain::{ai_metadata_signals, budget_diff, normalize_patch};
use arka_core::shared::ai::SecretsPolicy;
use arka_core::shared::{Ctx, Handler};
use arka_infra::{GitReview, GitRunner};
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
            .prefix("arka-improve-")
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
        sb.commit(
            "src/a.rs",
            "fn main() {\n    let x = 1;\n    println!(\"{x}\");\n}\n",
            "inicial",
        )
        .await;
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
        self.sh(&["add", "-A"]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.join(file)).expect("read")
    }

    fn reader(&self) -> GitReview {
        GitReview::new(self.git.clone())
    }
}

const PATCH: &str = "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,4 +1,4 @@\n fn main() {\n-    let x = 1;\n-    println!(\"{x}\");\n+    let total = 1;\n+    println!(\"{total}\");\n }\n";

#[tokio::test]
async fn f_41_1_diff_y_mensajes_de_un_commit_incluido_el_raiz() {
    let sb = Sandbox::new().await;
    let root = sb.sh(&["rev-parse", "HEAD"]).await;
    sb.commit(
        "src/b.rs",
        "pub fn b() {}\n",
        "feat: b\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>",
    )
    .await;
    std::fs::write(sb.dir.join(".env"), "TOKEN=abc\n").unwrap();
    sb.commit("src/c.rs", "pub fn c() {}\n", "feat: c").await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await;
    let git = sb.reader();

    let first = git.commit_diff(&sb.root(), &root).await.unwrap();
    assert!(first.contains("+++ b/src/a.rs"));
    let last = git.commit_diff(&sb.root(), &head).await.unwrap();
    let budget = budget_diff(&last, 10_000, &SecretsPolicy::default());
    assert_eq!(budget.files, vec!["src/c.rs"]);
    assert_eq!(budget.omitted, vec![".env"]);
    assert!(!budget.text.contains("TOKEN=abc"));

    let one = git.commit_messages(&sb.root(), None, &head).await.unwrap();
    assert_eq!(one, vec!["feat: c"]);
    let range = git
        .commit_messages(&sb.root(), Some(&root), &head)
        .await
        .unwrap();
    assert_eq!(range.len(), 2);
    let signals = ai_metadata_signals(&range);
    assert_eq!(
        signals,
        vec!["Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"]
    );
}

#[tokio::test]
async fn f_41_4_comprueba_y_aplica_el_diff_sugerido_sin_commit() {
    let sb = Sandbox::new().await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await;
    let git = Arc::new(sb.reader());
    let ctx = Ctx::default();

    let check = CheckSuggestedPatchHandler::new(git.clone())
        .handle(
            CheckSuggestedPatch {
                repo: sb.root(),
                patch: PATCH.into(),
            },
            &ctx,
        )
        .await
        .unwrap();
    assert!(check.ok, "{:?}", check.message);
    assert_eq!(check.files, vec!["src/a.rs"]);
    // Comprobar no toca nada.
    assert!(sb.read("src/a.rs").contains("let x = 1;"));

    ApplySuggestedPatchHandler::new(git.clone())
        .handle(
            ApplySuggestedPatch {
                repo: sb.root(),
                patch: PATCH.into(),
            },
            &ctx,
        )
        .await
        .unwrap();
    assert!(sb.read("src/a.rs").contains("let total = 1;"));
    // Ni commit ni índice: solo el working tree.
    assert_eq!(sb.sh(&["rev-parse", "HEAD"]).await, head);
    assert_eq!(sb.sh(&["diff", "--cached", "--name-only"]).await, "");
    assert_eq!(sb.sh(&["diff", "--name-only"]).await, "src/a.rs");
}

#[tokio::test]
async fn f_41_4_un_diff_que_no_encaja_se_rechaza_sin_tocar_nada() {
    let sb = Sandbox::new().await;
    std::fs::write(sb.dir.join("src/a.rs"), "fn main() {}\n").unwrap();
    let git = Arc::new(sb.reader());
    let reason = git.check(&sb.root(), PATCH).await.unwrap();
    assert!(reason.is_some());
    let err = ApplySuggestedPatchHandler::new(git)
        .handle(
            ApplySuggestedPatch {
                repo: sb.root(),
                patch: PATCH.into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "review.patch-conflict");
    assert_eq!(sb.read("src/a.rs"), "fn main() {}\n");
}

#[tokio::test]
async fn f_41_4_tolera_recuentos_erroneos_de_un_diff_normalizado() {
    let sb = Sandbox::new().await;
    // Lo que suelen devolver los modelos: sin cabeceras y con recuentos de líneas mal.
    let raw = "```diff\n@@ -1,9 +1,9 @@\n fn main() {\n-    let x = 1;\n+    let x: i64 = 1;\n     println!(\"{x}\");\n```";
    let patch = normalize_patch(raw, "src/a.rs", &["src/a.rs".to_string()]).unwrap();
    let git = sb.reader();
    assert_eq!(git.check(&sb.root(), &patch).await.unwrap(), None);
    git.apply(&sb.root(), &patch).await.unwrap();
    assert!(sb.read("src/a.rs").contains("let x: i64 = 1;"));
}
