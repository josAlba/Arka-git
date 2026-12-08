//! F-26: submódulos y LFS sobre git real en carpetas temporales.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{LfsPull, SubmoduleStateDto, UpdateSubmodules, VcLfsStatus, VcSubmodules};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::ports::WorkingTreeGateway;
use arka_core::version_control::application::{
    LfsPullHandler, LfsStatusQueryHandler, SubmodulesQueryHandler, UpdateSubmodulesHandler,
};
use arka_infra::{GitLfs, GitRunner, GitSubmodules, GitWorkingTree};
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
    base: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-submodules-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let global = base.join(".gitconfig-global");
        // Los submódulos locales (`file://`) necesitan permiso explícito desde git 2.38.
        std::fs::write(&global, "[protocol \"file\"]\n\tallow = always\n").expect("config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        Self {
            _tmp: tmp,
            base,
            git,
        }
    }

    fn dir(&self, name: &str) -> String {
        self.base.join(name).to_string_lossy().into_owned()
    }

    async fn sh(&self, cwd: &str, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(cwd, &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn repo(&self, name: &str) -> String {
        let dir = self.dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        self.sh(&dir, &["init", "-q", "-b", "main"]).await;
        std::fs::write(Path::new(&dir).join("README.md"), name).unwrap();
        self.sh(&dir, &["add", "."]).await;
        self.sh(&dir, &["commit", "-q", "-m", "inicial"]).await;
        dir
    }
}

async fn list(sb: &Sandbox, repo: &str) -> Vec<arka_contract::SubmoduleDto> {
    SubmodulesQueryHandler::new(Arc::new(GitSubmodules::new(sb.git.clone())))
        .handle(
            VcSubmodules {
                repo: repo.to_string(),
            },
            &Ctx::default(),
        )
        .await
        .expect("submodules")
}

#[tokio::test]
async fn f_26_lista_inicializa_y_detecta_cambios_en_submodulos() {
    let sb = Sandbox::new();
    let lib = sb.repo("lib").await;
    let app = sb.repo("app").await;
    sb.sh(&app, &["submodule", "add", "-q", &lib, "vendor/lib"])
        .await;
    sb.sh(&app, &["commit", "-q", "-m", "submódulo"]).await;

    let subs = list(&sb, &app).await;
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0].path, "vendor/lib");
    assert_eq!(subs[0].url.as_deref(), Some(lib.as_str()));
    assert_eq!(subs[0].state, SubmoduleStateDto::UpToDate);
    assert_eq!(subs[0].expected_commit, subs[0].current_commit);

    // Un cambio dentro del submódulo: «modificado», y Cambios lo marca como submódulo.
    std::fs::write(Path::new(&app).join("vendor/lib/README.md"), "otro").unwrap();
    assert_eq!(list(&sb, &app).await[0].state, SubmoduleStateDto::Modified);
    let status = GitWorkingTree::new(sb.git.clone())
        .status(&app)
        .await
        .expect("status");
    assert_eq!(status.submodules.len(), 1);
    assert!(status.submodules[0].modified);
    sb.sh(&format!("{app}/vendor/lib"), &["checkout", "--", "."])
        .await;

    // Desinicializado → «sin inicializar»; `update --init` lo recupera.
    sb.sh(&app, &["submodule", "deinit", "-q", "-f", "vendor/lib"])
        .await;
    assert_eq!(
        list(&sb, &app).await[0].state,
        SubmoduleStateDto::Uninitialized
    );
    UpdateSubmodulesHandler::new(Arc::new(GitSubmodules::new(sb.git.clone())))
        .handle(
            UpdateSubmodules {
                repo: app.clone(),
                path: Some("vendor/lib".into()),
            },
            &Ctx::default(),
        )
        .await
        .expect("update");
    assert_eq!(list(&sb, &app).await[0].state, SubmoduleStateDto::UpToDate);
}

#[tokio::test]
async fn f_26_un_repo_sin_submodulos_ni_lfs_no_falla() {
    let sb = Sandbox::new();
    let app = sb.repo("app").await;
    assert!(list(&sb, &app).await.is_empty());
    let lfs = LfsStatusQueryHandler::new(Arc::new(GitLfs::new(sb.git.clone())))
        .handle(VcLfsStatus { repo: app.clone() }, &Ctx::default())
        .await
        .expect("lfs");
    assert!(!lfs.uses_lfs);
}

#[tokio::test]
async fn f_26_detecta_lfs_por_gitattributes_y_si_falta_la_herramienta_lo_dice() {
    let sb = Sandbox::new();
    let app = sb.repo("app").await;
    std::fs::write(
        Path::new(&app).join(".gitattributes"),
        "*.psd filter=lfs diff=lfs merge=lfs -text\n",
    )
    .unwrap();
    let gw = Arc::new(GitLfs::new(sb.git.clone()));
    let lfs = LfsStatusQueryHandler::new(gw.clone())
        .handle(VcLfsStatus { repo: app.clone() }, &Ctx::default())
        .await
        .expect("lfs");
    assert!(lfs.uses_lfs);
    assert_eq!(lfs.patterns, vec!["*.psd"]);
    // Según la máquina, git-lfs puede estar instalado o no: ambos caminos son válidos.
    if !lfs.installed {
        let e = LfsPullHandler::new(gw)
            .handle(LfsPull { repo: app }, &Ctx::default())
            .await
            .unwrap_err();
        assert_eq!(e.code, "lfs.not-installed");
    }
}
