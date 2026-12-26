//! F-26: submódulos y LFS sobre git real en carpetas temporales.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    AddSubmodule, ConfigureLfs, LfsPull, RemoveSubmodule, SubmoduleStateDto, UpdateSubmoduleRemote,
    UpdateSubmodules, VcLargeFiles, VcLfsStatus, VcLfsTrackPreview, VcSubmoduleRemotePreview,
    VcSubmodules,
};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::ports::{LfsGateway, WorkingTreeGateway};
use arka_core::version_control::application::{
    AddSubmoduleHandler, ConfigureLfsHandler, LargeFilesQueryHandler, LfsPullHandler,
    LfsStatusQueryHandler, LfsTrackPreviewHandler, RemoveSubmoduleHandler,
    SubmoduleRemotePreviewHandler, SubmodulesQueryHandler, UpdateSubmoduleRemoteHandler,
    UpdateSubmodulesHandler,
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
    // F-26.8: cambios locales dentro del submódulo.
    assert!(list(&sb, &app).await[0].dirty);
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

/// F-26.3–F-26.6: añadir, ahead/behind, actualizar al remoto y quitar contra submódulos locales.
#[tokio::test]
async fn f_26_anade_actualiza_al_remoto_y_quita_submodulos_reales() {
    let sb = Sandbox::new();
    let lib = sb.repo("lib").await;
    let app = sb.repo("app").await;
    let gw = Arc::new(GitSubmodules::new(sb.git.clone()));
    let ctx = Ctx::default();

    // Añadir: destino ocupado → error; libre → .gitmodules preparado y sin commit.
    let taken = AddSubmoduleHandler::new(gw.clone())
        .handle(
            AddSubmodule {
                repo: app.clone(),
                url: lib.clone(),
                path: "README.md".into(),
                branch: None,
            },
            &ctx,
        )
        .await
        .unwrap_err();
    assert_eq!(taken.code, "submodule.path-exists");
    let head_before = sb.sh(&app, &["rev-parse", "HEAD"]).await;
    AddSubmoduleHandler::new(gw.clone())
        .handle(
            AddSubmodule {
                repo: app.clone(),
                url: lib.clone(),
                path: "vendor/lib".into(),
                branch: Some("main".into()),
            },
            &ctx,
        )
        .await
        .expect("add");
    assert_eq!(sb.sh(&app, &["rev-parse", "HEAD"]).await, head_before);
    let staged = sb.sh(&app, &["diff", "--cached", "--name-only"]).await;
    assert!(
        staged.contains(".gitmodules") && staged.contains("vendor/lib"),
        "{staged}"
    );
    sb.sh(&app, &["commit", "-q", "-m", "submódulo"]).await;
    let subs = list(&sb, &app).await;
    assert_eq!(subs[0].branch.as_deref(), Some("main"));
    assert_eq!((subs[0].ahead, subs[0].behind), (Some(0), Some(0)));

    // Nuevo commit en lib + fetch dentro del submódulo → behind 1 y rango con ese commit.
    std::fs::write(Path::new(&lib).join("nuevo.txt"), "x").unwrap();
    sb.sh(&lib, &["add", "."]).await;
    sb.sh(&lib, &["commit", "-q", "-m", "feat: nuevo"]).await;
    let sub_dir = format!("{app}/vendor/lib");
    sb.sh(&sub_dir, &["fetch", "-q", "origin"]).await;
    assert_eq!(list(&sb, &app).await[0].behind, Some(1));
    let preview = SubmoduleRemotePreviewHandler::new(gw.clone())
        .handle(
            VcSubmoduleRemotePreview {
                repo: app.clone(),
                path: "vendor/lib".into(),
            },
            &ctx,
        )
        .await
        .expect("preview");
    assert_eq!(preview.upstream, "origin/main");
    assert_eq!(preview.commits.len(), 1);
    assert_eq!(preview.commits[0].summary, "feat: nuevo");
    UpdateSubmoduleRemoteHandler::new(gw.clone())
        .handle(
            UpdateSubmoduleRemote {
                repo: app.clone(),
                path: "vendor/lib".into(),
            },
            &ctx,
        )
        .await
        .expect("update --remote");
    assert_eq!(
        sb.sh(&sub_dir, &["rev-parse", "HEAD"]).await.trim(),
        preview.to.clone().unwrap()
    );
    // El nuevo puntero queda sin commit en el superproyecto.
    let pinned = sb.sh(&app, &["ls-tree", "HEAD", "vendor/lib"]).await;
    assert!(!pinned.contains(preview.to.as_deref().unwrap()), "{pinned}");
    assert!(
        sb.sh(&app, &["status", "--porcelain"])
            .await
            .contains("vendor/lib")
    );
    sb.sh(&app, &["commit", "-q", "-am", "puntero"]).await;

    // Quitar conservando archivos: deja de registrarse, .gitmodules sin la entrada, disco intacto.
    let remove = RemoveSubmoduleHandler::new(gw.clone());
    let e = remove
        .handle(
            RemoveSubmodule {
                repo: app.clone(),
                path: "vendor/lib".into(),
                keep_files: false,
                keep_gitmodules: false,
                confirm: "lib".into(),
            },
            &ctx,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "submodule.confirm-mismatch");
    assert!(Path::new(&sub_dir).join("README.md").exists());
    remove
        .handle(
            RemoveSubmodule {
                repo: app.clone(),
                path: "vendor/lib".into(),
                keep_files: true,
                keep_gitmodules: false,
                confirm: "vendor/lib".into(),
            },
            &ctx,
        )
        .await
        .expect("remove keep files");
    assert!(Path::new(&sub_dir).join("README.md").exists());
    let gitmodules = std::fs::read_to_string(Path::new(&app).join(".gitmodules")).unwrap();
    assert!(!gitmodules.contains("vendor/lib"), "{gitmodules}");
    assert!(
        sb.sh(&app, &["ls-files", "--", "vendor/lib"])
            .await
            .is_empty()
    );
    sb.sh(&app, &["reset", "-q", "--hard"]).await;

    // Quitar del todo: deinit + git rm borra el directorio y la entrada de .gitmodules.
    let app2 = sb.repo("app2").await;
    sb.sh(&app2, &["submodule", "add", "-q", &lib, "vendor/lib"])
        .await;
    sb.sh(&app2, &["commit", "-q", "-m", "sub"]).await;
    remove
        .handle(
            RemoveSubmodule {
                repo: app2.clone(),
                path: "vendor/lib".into(),
                keep_files: false,
                keep_gitmodules: false,
                confirm: "vendor/lib".into(),
            },
            &ctx,
        )
        .await
        .expect("remove");
    assert!(!Path::new(&app2).join("vendor/lib").exists());
    let gitmodules =
        std::fs::read_to_string(Path::new(&app2).join(".gitmodules")).unwrap_or_default();
    assert!(!gitmodules.contains("vendor/lib"));
    assert!(list(&sb, &app2).await.is_empty());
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
            .handle(
                LfsPull {
                    repo: app,
                    include: None,
                },
                &Ctx::default(),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, "lfs.not-installed");
    }
}

#[tokio::test]
async fn f_26_10_detecta_archivos_grandes_del_commit_y_nuevos_fuera_de_lfs() {
    let sb = Sandbox::new();
    let app = sb.repo("app").await;
    let mb = 1024 * 1024;
    let root = Path::new(&app);
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/grande.bin"), vec![1u8; 2 * mb]).unwrap();
    std::fs::write(root.join("pequeno.txt"), "hola").unwrap();
    sb.sh(&app, &["add", "."]).await;
    sb.sh(&app, &["commit", "-q", "-m", "binario"]).await;
    // Nuevos sin seguimiento: uno grande, uno ignorado y uno que ya cubre LFS.
    std::fs::write(root.join("video.mov"), vec![2u8; 3 * mb]).unwrap();
    std::fs::write(root.join("build.log"), vec![3u8; 3 * mb]).unwrap();
    std::fs::write(root.join("logo.psd"), vec![4u8; 3 * mb]).unwrap();
    std::fs::write(root.join(".gitignore"), "*.log\n").unwrap();
    std::fs::write(
        root.join(".gitattributes"),
        "*.psd filter=lfs diff=lfs merge=lfs -text\n",
    )
    .unwrap();

    let gw = Arc::new(GitLfs::new(sb.git.clone()));
    let sizes = gw.file_sizes(&app).await.expect("sizes");
    assert!(
        sizes
            .iter()
            .any(|f| f.path == "assets/grande.bin" && f.tracked && f.size == (2 * mb) as u64)
    );
    assert!(sizes.iter().all(|f| f.path != "build.log"));

    let report = LargeFilesQueryHandler::new(gw)
        .handle(
            VcLargeFiles {
                repo: app.clone(),
                threshold_mb: Some(1),
            },
            &Ctx::default(),
        )
        .await
        .expect("large files");
    assert_eq!(
        report
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.tracked))
            .collect::<Vec<_>>(),
        vec![("video.mov", false), ("assets/grande.bin", true)]
    );
    assert_eq!(report.suggestions[0].pattern, "*.mov");
}

#[tokio::test]
async fn f_26_11_configurar_lfs_previsualiza_y_solo_ejecuta_con_git_lfs() {
    let sb = Sandbox::new();
    let app = sb.repo("app").await;
    let gw = Arc::new(GitLfs::new(sb.git.clone()));
    let preview = LfsTrackPreviewHandler::new(gw.clone())
        .handle(
            VcLfsTrackPreview {
                repo: app.clone(),
                install: true,
                track: vec!["*.psd".into()],
                untrack: vec![],
            },
            &Ctx::default(),
        )
        .await
        .expect("preview");
    assert_eq!(
        preview.commands,
        vec!["git lfs install --local", "git lfs track \"*.psd\""]
    );
    let result = ConfigureLfsHandler::new(gw.clone())
        .handle(
            ConfigureLfs {
                repo: app.clone(),
                install: true,
                track: vec!["*.psd".into()],
                untrack: vec![],
            },
            &Ctx::default(),
        )
        .await;
    // Según la máquina, git-lfs puede estar instalado o no: ambos caminos son válidos.
    if preview.lfs_installed {
        result.expect("configure");
        let attrs = std::fs::read_to_string(Path::new(&app).join(".gitattributes")).unwrap();
        assert!(attrs.contains("*.psd filter=lfs"));
        ConfigureLfsHandler::new(gw)
            .handle(
                ConfigureLfs {
                    repo: app.clone(),
                    install: false,
                    track: vec![],
                    untrack: vec!["*.psd".into()],
                },
                &Ctx::default(),
            )
            .await
            .expect("untrack");
        let attrs = std::fs::read_to_string(Path::new(&app).join(".gitattributes")).unwrap();
        assert!(!attrs.contains("*.psd filter=lfs"));
    } else {
        assert_eq!(result.unwrap_err().code, "lfs.not-installed");
        assert!(!Path::new(&app).join(".gitattributes").exists());
    }
}

/// Quitar el submódulo `lib[1]` no quita también `lib1`.
#[tokio::test]
async fn f_26_5_quitar_un_submodulo_trata_la_ruta_como_literal() {
    let sb = Sandbox::new();
    let lib = sb.repo("lib").await;
    let app = sb.repo("app").await;
    for path in ["lib[1]", "lib1"] {
        sb.sh(&app, &["submodule", "add", "-q", &lib, path]).await;
    }
    sb.sh(&app, &["commit", "-q", "-m", "subs"]).await;
    RemoveSubmoduleHandler::new(Arc::new(GitSubmodules::new(sb.git.clone())))
        .handle(
            RemoveSubmodule {
                repo: app.clone(),
                path: "lib[1]".into(),
                keep_files: false,
                keep_gitmodules: false,
                confirm: "lib[1]".into(),
            },
            &Ctx::default(),
        )
        .await
        .expect("remove");
    let tracked = sb.sh(&app, &["ls-files", "--", "lib*"]).await;
    assert_eq!(tracked.trim(), "lib1");
    assert!(Path::new(&app).join("lib1/README.md").exists());
}
