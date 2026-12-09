//! F-35: bisect guiado sobre git real con una regresión conocida en un repo temporal.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    BisectStateDto, BisectVerdictDto, MarkBisect, ResetBisect, StartBisect, VcBisectCheck,
    VcBisectState,
};
use arka_core::shared::{AppResult, Ctx, Handler};
use arka_core::version_control::application::{
    BisectCheckQueryHandler, BisectStateQueryHandler, MarkBisectHandler, ResetBisectHandler,
    StartBisectHandler,
};
use arka_infra::{GitBisect, GitRunner, GitWorkingTree};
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
    /// Ocho commits `c1`…`c8`; la regresión («bug» en `app.txt`) entra en `c5`.
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-bisect-")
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
        for i in 1..=8 {
            let mut content = format!("versión {i}\n");
            if i >= 5 {
                content.push_str("bug\n");
            }
            std::fs::write(sb.dir.join("app.txt"), content).expect("write");
            sb.sh(&["add", "app.txt"]).await;
            sb.sh(&["commit", "-q", "-m", &format!("c{i}")]).await;
        }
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

    /// Adaptador nuevo en cada llamada: el estado vive solo en `.git` (sobrevive a reinicios).
    fn gateway(&self) -> Arc<GitBisect> {
        Arc::new(GitBisect::new(self.git.clone()))
    }

    fn is_broken(&self) -> bool {
        std::fs::read_to_string(self.dir.join("app.txt"))
            .expect("read")
            .contains("bug")
    }

    async fn start(&self, good: &str, bad: &str) -> AppResult<()> {
        StartBisectHandler::new(
            self.gateway(),
            Arc::new(GitWorkingTree::new(self.git.clone())),
        )
        .handle(
            StartBisect {
                repo: self.root(),
                good: good.into(),
                bad: bad.into(),
            },
            &Ctx::default(),
        )
        .await
    }

    async fn state(&self) -> BisectStateDto {
        BisectStateQueryHandler::new(self.gateway())
            .handle(VcBisectState { repo: self.root() }, &Ctx::default())
            .await
            .expect("state")
    }

    async fn mark(&self, verdict: BisectVerdictDto) {
        MarkBisectHandler::new(self.gateway())
            .handle(
                MarkBisect {
                    repo: self.root(),
                    verdict,
                },
                &Ctx::default(),
            )
            .await
            .expect("mark");
    }

    async fn reset(&self) {
        ResetBisectHandler::new(self.gateway())
            .handle(ResetBisect { repo: self.root() }, &Ctx::default())
            .await
            .expect("reset");
    }
}

#[tokio::test]
async fn f_35_encuentra_el_commit_culpable_de_una_regresion() {
    let sb = Sandbox::new().await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await;
    let culprit = sb.sh(&["rev-parse", "HEAD~3"]).await;
    assert!(!sb.state().await.active);

    sb.start("HEAD~7", "HEAD").await.expect("start");
    let state = sb.state().await;
    assert!(state.active);
    assert_eq!(state.original_head.as_deref(), Some("main"));
    assert_eq!(state.bad.as_deref(), Some(head.as_str()));
    assert_eq!(state.remaining, 6);
    assert_eq!(state.pending.len(), 6);
    assert!(state.steps >= 3);
    assert!(state.current.is_some());

    let mut guard = 0;
    loop {
        let state = sb.state().await;
        if state.first_bad.is_some() {
            break;
        }
        guard += 1;
        assert!(guard < 10, "el bisect no converge");
        let verdict = if sb.is_broken() {
            BisectVerdictDto::Bad
        } else {
            BisectVerdictDto::Good
        };
        sb.mark(verdict).await;
    }
    let done = sb.state().await;
    let first = done.first_bad.expect("culpable");
    assert_eq!(first.hash, culprit);
    assert_eq!(first.summary, "c5");
    assert!(done.current.is_none());
    assert!(done.log.len() >= 4);

    sb.reset().await;
    assert!(!sb.state().await.active);
    assert_eq!(sb.sh(&["rev-parse", "HEAD"]).await, head);
    assert_eq!(sb.sh(&["branch", "--show-current"]).await, "main");
}

#[tokio::test]
async fn f_35_saltar_no_decide_y_actualiza_el_rango() {
    let sb = Sandbox::new().await;
    sb.start("HEAD~7", "HEAD").await.expect("start");
    let before = sb.state().await;
    let skipped = before.current.clone().expect("candidato").hash;
    sb.mark(BisectVerdictDto::Skip).await;
    let after = sb.state().await;
    assert_eq!(after.remaining, before.remaining - 1);
    assert!(after.pending.iter().all(|c| c.hash != skipped));
    assert_ne!(after.current.expect("otro candidato").hash, skipped);
    assert_eq!(after.good.len(), before.good.len());
    assert_eq!(after.bad, before.bad);
    assert_eq!(
        after.log.last().map(|e| e.verdict),
        Some(BisectVerdictDto::Skip)
    );
}

#[tokio::test]
async fn f_35_solo_saltados_lista_los_posibles_culpables() {
    let sb = Sandbox::new().await;
    // Rango de un único candidato (c7): al saltarlo, git no puede decidir.
    sb.start("HEAD~2", "HEAD").await.expect("start");
    assert_eq!(sb.state().await.remaining, 1);
    sb.mark(BisectVerdictDto::Skip).await;
    let state = sb.state().await;
    assert!(state.first_bad.is_none());
    assert!(!state.possible_first_bad.is_empty());
    assert!(state.current.is_none());
    sb.reset().await;
}

#[tokio::test]
async fn f_35_abortar_a_mitad_deja_el_repo_como_estaba() {
    let sb = Sandbox::new().await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await;
    sb.start("HEAD~7", "HEAD").await.expect("start");
    sb.mark(BisectVerdictDto::Good).await;
    assert_ne!(sb.sh(&["rev-parse", "HEAD"]).await, head);
    // «Reinicio»: otro adaptador lee el mismo estado de `.git`.
    assert!(sb.state().await.active);
    sb.reset().await;
    assert_eq!(sb.sh(&["rev-parse", "HEAD"]).await, head);
    assert_eq!(sb.sh(&["branch", "--show-current"]).await, "main");
    assert!(sb.sh(&["status", "--porcelain"]).await.is_empty());
}

#[tokio::test]
async fn f_35_valida_el_par_antes_de_empezar() {
    let sb = Sandbox::new().await;
    let check = |good: &'static str, bad: &'static str| {
        let gw = sb.gateway();
        let repo = sb.root();
        async move {
            BisectCheckQueryHandler::new(gw)
                .handle(
                    VcBisectCheck {
                        repo,
                        good: good.into(),
                        bad: bad.into(),
                    },
                    &Ctx::default(),
                )
                .await
        }
    };
    let ok = check("HEAD~7", "HEAD").await.expect("check");
    assert!(ok.good_is_ancestor);
    assert_eq!(ok.candidates, 6);
    let reversed = check("HEAD", "HEAD~7").await.expect("check");
    assert!(!reversed.good_is_ancestor);
    let err = check("no-existe", "HEAD").await.unwrap_err();
    assert_eq!(err.code, "bisect.unknown-ref");

    let err = sb.start("HEAD", "HEAD~7").await.unwrap_err();
    assert_eq!(err.code, "bisect.not-ancestor");
    std::fs::write(sb.dir.join("app.txt"), "sucio\n").expect("write");
    let err = sb.start("HEAD~7", "HEAD").await.unwrap_err();
    assert_eq!(err.code, "integration.dirty");
    assert!(!sb.state().await.active);
}
