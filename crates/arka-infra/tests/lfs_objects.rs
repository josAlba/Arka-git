//! F-26.12–F-26.15: objetos de Git LFS, `pull`/`fetch` por ruta, `fsck`, hooks y clon sin LFS,
//! sobre git y git-lfs reales con un remoto local. Si `git lfs` no está instalado, los tests de
//! la herramienta se omiten (como los de firmas con gpg).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use arka_contract::{ConfigureLfs, LfsFetch, LfsPull, VcLfsFsck, VcLfsStatus};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::{
    ConfigureLfsHandler, LfsFetchHandler, LfsFsckQueryHandler, LfsPullHandler,
    LfsStatusQueryHandler,
};
use arka_core::workspace::application::ports::{CloneRequest, RepositoryFactory};
use arka_infra::{GitLfs, GitRepositoryFactory, GitRunner};
use tempfile::TempDir;

/// `git lfs version` termina bien (no basta con que exista `git`).
fn lfs_installed() -> bool {
    Command::new("git")
        .args(["lfs", "version"])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn skip(tool: &str) {
    eprintln!("F-26.12: «{tool}» no está instalado; se omite el test de LFS que lo necesita.");
}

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
            .prefix("arka-lfs-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let global = base.join(".gitconfig-global");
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

    /// Repositorio con `*.bin` en LFS, dos archivos y un remoto desnudo local con los objetos.
    async fn lfs_remote(&self) -> String {
        // El filtro `lfs` va a la configuración global temporal (la del sistema se ignora).
        self.sh(
            &self.base.to_string_lossy(),
            &["lfs", "install", "--skip-repo"],
        )
        .await;
        let remote = self.dir("remote.git");
        std::fs::create_dir_all(&remote).unwrap();
        self.sh(&remote, &["init", "-q", "--bare", "-b", "main"])
            .await;
        let src = self.dir("src");
        std::fs::create_dir_all(&src).unwrap();
        self.sh(&src, &["init", "-q", "-b", "main"]).await;
        self.sh(&src, &["lfs", "install", "--local"]).await;
        self.sh(&src, &["lfs", "track", "*.bin"]).await;
        std::fs::write(Path::new(&src).join("a.bin"), "contenido real de a\n").unwrap();
        std::fs::write(
            Path::new(&src).join("b con espacio.bin"),
            "contenido de b\n",
        )
        .unwrap();
        self.sh(&src, &["add", "."]).await;
        self.sh(&src, &["commit", "-q", "-m", "assets"]).await;
        // En Windows la ruta empieza por la unidad: `file:///C:/…`.
        let path = remote.replace('\\', "/");
        let url = if path.starts_with('/') {
            format!("file://{path}")
        } else {
            format!("file:///{path}")
        };
        self.sh(&src, &["remote", "add", "origin", &url]).await;
        self.sh(&src, &["push", "-q", "origin", "main"]).await;
        url
    }
}

fn read(repo: &str, file: &str) -> String {
    std::fs::read_to_string(Path::new(repo).join(file)).unwrap()
}

#[tokio::test]
async fn f_26_12_a_f_26_15_clon_sin_lfs_lista_punteros_y_pull_por_ruta_los_descarga() {
    if !lfs_installed() {
        return skip("git lfs");
    }
    let sb = Sandbox::new();
    let url = sb.lfs_remote().await;
    let clone = sb.dir("clon");
    GitRepositoryFactory::new(sb.git.clone())
        .clone_repo(
            CloneRequest {
                url,
                path: clone.clone(),
                branch: None,
                depth: None,
                skip_lfs: true,
                ..Default::default()
            },
            &Ctx::default(),
        )
        .await
        .expect("clone");
    // F-26.15: con «Descargar objetos LFS» desactivado solo quedan los punteros.
    assert!(read(&clone, "a.bin").starts_with("version https://git-lfs"));

    let gw = Arc::new(GitLfs::new(sb.git.clone()));
    let status = || async {
        LfsStatusQueryHandler::new(gw.clone())
            .handle(
                VcLfsStatus {
                    repo: clone.clone(),
                },
                &Ctx::default(),
            )
            .await
            .expect("status")
    };
    let s = status().await;
    assert!(s.uses_lfs && s.installed);
    assert_eq!(s.files.len(), 2);
    let a = s.files.iter().find(|f| f.path == "a.bin").expect("a.bin");
    assert!(!a.downloaded);
    assert_eq!(a.oid.len(), 64, "OID completo: {}", a.oid);
    assert_eq!(a.size, Some("contenido real de a\n".len() as u64));

    // F-26.13: `fetch` de una ruta la deja en caché sin tocar el árbol.
    LfsFetchHandler::new(gw.clone())
        .handle(
            LfsFetch {
                repo: clone.clone(),
                include: Some("b con espacio.bin".into()),
            },
            &Ctx::default(),
        )
        .await
        .expect("fetch");
    let s = status().await;
    let b = s
        .files
        .iter()
        .find(|f| f.path == "b con espacio.bin")
        .unwrap();
    assert!(!b.downloaded);
    if let Some(cached) = b.cached {
        assert!(cached, "b debería estar en .git/lfs tras el fetch");
    }

    // `pull` de una sola ruta: a.bin pasa a tener el contenido real; b sigue como puntero.
    LfsPullHandler::new(gw.clone())
        .handle(
            LfsPull {
                repo: clone.clone(),
                include: Some("a.bin".into()),
            },
            &Ctx::default(),
        )
        .await
        .expect("pull");
    assert_eq!(read(&clone, "a.bin"), "contenido real de a\n");
    assert!(read(&clone, "b con espacio.bin").starts_with("version https://git-lfs"));
    let s = status().await;
    assert!(
        s.files
            .iter()
            .find(|f| f.path == "a.bin")
            .unwrap()
            .downloaded
    );

    // F-26.14: integridad correcta y hooks activables con `git lfs install --local`.
    let fsck = LfsFsckQueryHandler::new(gw.clone())
        .handle(
            VcLfsFsck {
                repo: clone.clone(),
            },
            &Ctx::default(),
        )
        .await
        .expect("fsck");
    assert!(fsck.ok, "{fsck:?}");
    ConfigureLfsHandler::new(gw.clone())
        .handle(
            ConfigureLfs {
                repo: clone.clone(),
                install: true,
                track: Vec::new(),
                untrack: Vec::new(),
            },
            &Ctx::default(),
        )
        .await
        .expect("install");
    assert!(status().await.hooks_installed);
}

#[tokio::test]
async fn f_26_15_clon_con_lfs_descarga_el_contenido() {
    if !lfs_installed() {
        return skip("git lfs");
    }
    let sb = Sandbox::new();
    let url = sb.lfs_remote().await;
    let clone = sb.dir("completo");
    GitRepositoryFactory::new(sb.git.clone())
        .clone_repo(
            CloneRequest {
                url,
                path: clone.clone(),
                branch: None,
                depth: None,
                skip_lfs: false,
                ..Default::default()
            },
            &Ctx::default(),
        )
        .await
        .expect("clone");
    assert_eq!(read(&clone, "a.bin"), "contenido real de a\n");
}

#[tokio::test]
async fn f_26_12_sin_git_lfs_fetch_y_fsck_fallan_con_codigo_estable() {
    if lfs_installed() {
        return;
    }
    let sb = Sandbox::new();
    let repo = sb.dir("app");
    std::fs::create_dir_all(&repo).unwrap();
    sb.sh(&repo, &["init", "-q", "-b", "main"]).await;
    let gw = Arc::new(GitLfs::new(sb.git.clone()));
    let e = LfsFetchHandler::new(gw.clone())
        .handle(
            LfsFetch {
                repo: repo.clone(),
                include: None,
            },
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "lfs.not-installed");
    let e = LfsFsckQueryHandler::new(gw)
        .handle(VcLfsFsck { repo }, &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "lfs.not-installed");
}
