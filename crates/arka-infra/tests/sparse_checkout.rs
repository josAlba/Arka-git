//! F-40: sparse checkout en cono y clonado parcial contra un remoto local (`file://`) con
//! `uploadpack.allowFilter`, como un monorepo con varias carpetas.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    AddSparsePaths, CheckoutModeDto, PartialCloneFilterDto, SetSparseEnabled, SetSparsePaths,
    VcSparseCheckout, VcSparsePreview,
};
use arka_core::memory::application::ports::RepoSource;
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::{
    AddSparsePathsHandler, SetSparseEnabledHandler, SetSparsePathsHandler,
    SparseCheckoutQueryHandler, SparsePreviewQueryHandler,
};
use arka_core::workspace::application::ports::{CloneRequest, RepositoryFactory};
use arka_infra::git_args;
use arka_infra::memory::MemoryRepoSource;
use arka_infra::{GitRepositoryFactory, GitRunner, GitSparseCheckout};
use tempfile::TempDir;

struct Monorepo {
    _tmp: TempDir,
    base: PathBuf,
    git: GitRunner,
    /// URL `file://` del remoto desnudo.
    url: String,
}

/// Sin el prefijo `\\?\` de Windows, que git no entiende.
fn canonical(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).expect("canonicalize");
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => c,
    }
}

/// `file://` de una ruta local; en Windows empieza por la unidad: `file:///C:/…`.
fn file_url(path: &str) -> String {
    let path = path.replace('\\', "/");
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

impl Monorepo {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-sparse-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let git = GitRunner::new()
            .with_env(
                "GIT_CONFIG_GLOBAL",
                base.join(".gitconfig").to_string_lossy(),
            )
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        let src = base.join("src");
        std::fs::create_dir_all(&src).unwrap();
        for (rel, content) in [
            ("README.md", "# Mono\n"),
            ("apps/top.md", "# Apps\n"),
            ("apps/web/lib.rs", "pub fn web() {}\n"),
            ("apps/api/lib.rs", "pub fn api() {}\n"),
            ("libs/core/lib.rs", "pub fn core() {}\n"),
            ("docs/guia.md", "# Guía\n"),
        ] {
            let p = src.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, content).unwrap();
        }
        let s = src.to_string_lossy().into_owned();
        git.exec(&s, &git_args!["init", "-q", "-b", "main"])
            .await
            .unwrap();
        git.exec(&s, &git_args!["add", "."]).await.unwrap();
        git.exec(&s, &git_args!["commit", "-q", "-m", "chore: monorepo"])
            .await
            .unwrap();
        let bare = base.join("remote.git").to_string_lossy().into_owned();
        git.exec(&s, &git_args!["clone", "-q", "--bare", &s, &bare])
            .await
            .unwrap();
        git.exec(
            &bare,
            &git_args!["config", "uploadpack.allowFilter", "true"],
        )
        .await
        .unwrap();
        let url = file_url(&bare);
        Self {
            _tmp: tmp,
            base,
            git,
            url,
        }
    }

    async fn clone(
        &self,
        name: &str,
        filter: Option<PartialCloneFilterDto>,
        sparse: Option<&[&str]>,
    ) -> String {
        let path = self.base.join(name).to_string_lossy().into_owned();
        GitRepositoryFactory::new(self.git.clone())
            .clone_repo(
                CloneRequest {
                    url: self.url.clone(),
                    path: path.clone(),
                    filter,
                    sparse: sparse.map(|s| s.iter().map(|x| x.to_string()).collect()),
                    ..Default::default()
                },
                &Ctx::default(),
            )
            .await
            .expect("clone");
        path
    }

    fn gateway(&self) -> Arc<GitSparseCheckout> {
        Arc::new(GitSparseCheckout::new(self.git.clone()))
    }
}

fn exists(repo: &str, rel: &str) -> bool {
    Path::new(repo).join(rel).exists()
}

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
async fn f_40_1_clonado_parcial_y_sparse_deja_solo_las_carpetas_elegidas() {
    let m = Monorepo::new().await;
    let repo = m
        .clone(
            "mono",
            Some(PartialCloneFilterDto::BlobNone),
            Some(&["apps/web", "libs"]),
        )
        .await;
    assert!(exists(&repo, "README.md"));
    assert!(exists(&repo, "apps/top.md"), "archivos sueltos del padre");
    assert!(exists(&repo, "apps/web/lib.rs"));
    assert!(exists(&repo, "libs/core/lib.rs"));
    assert!(!exists(&repo, "apps/api/lib.rs"));
    assert!(!exists(&repo, "docs/guia.md"));

    let dto = SparseCheckoutQueryHandler::new(m.gateway())
        .handle(VcSparseCheckout { repo: repo.clone() }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(dto.mode, CheckoutModeDto::PartialSparse);
    assert!(dto.sparse && dto.cone);
    assert_eq!(dto.partial_filter.as_deref(), Some("blob:none"));
    assert_eq!(dto.partial_remote.as_deref(), Some("origin"));
    assert_eq!(dto.paths, v(&["apps/web", "libs"]));
    assert_eq!(dto.top_level, v(&["apps", "docs", "libs"]));

    // F-21: el indexador de Memoria recorre el working tree, así que no ve las rutas excluidas.
    let files = MemoryRepoSource::new(m.git.clone(), "/home/nadie")
        .list_files(&repo)
        .await
        .unwrap();
    let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"apps/web/lib.rs"), "{paths:?}");
    assert!(
        !paths
            .iter()
            .any(|p| p.starts_with("docs/") || p.starts_with("apps/api/"))
    );
}

#[tokio::test]
async fn f_40_1_clonado_completo_y_tree_0() {
    let m = Monorepo::new().await;
    let full = m.clone("full", None, None).await;
    let dto = SparseCheckoutQueryHandler::new(m.gateway())
        .handle(VcSparseCheckout { repo: full }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(dto.mode, CheckoutModeDto::Full);
    assert!(dto.paths.is_empty() && dto.partial_filter.is_none());

    let tree = m
        .clone("tree", Some(PartialCloneFilterDto::TreeZero), None)
        .await;
    assert!(exists(&tree, "docs/guia.md"));
    let dto = SparseCheckoutQueryHandler::new(m.gateway())
        .handle(VcSparseCheckout { repo: tree }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(dto.mode, CheckoutModeDto::Partial);
    assert_eq!(dto.partial_filter.as_deref(), Some("tree:0"));
}

#[tokio::test]
async fn f_40_3_anadir_una_ruta_conserva_los_cambios_locales() {
    let m = Monorepo::new().await;
    let repo = m
        .clone(
            "mono",
            Some(PartialCloneFilterDto::BlobNone),
            Some(&["apps/web"]),
        )
        .await;
    std::fs::write(Path::new(&repo).join("apps/web/lib.rs"), "// cambio\n").unwrap();
    AddSparsePathsHandler::new(m.gateway())
        .handle(
            AddSparsePaths {
                repo: repo.clone(),
                paths: v(&["docs/"]),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(exists(&repo, "docs/guia.md"));
    assert_eq!(
        std::fs::read_to_string(Path::new(&repo).join("apps/web/lib.rs")).unwrap(),
        "// cambio\n"
    );
    let dto = SparseCheckoutQueryHandler::new(m.gateway())
        .handle(VcSparseCheckout { repo }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(dto.paths, v(&["apps/web", "docs"]));
}

#[tokio::test]
async fn f_40_3_quitar_una_ruta_con_cambios_se_rechaza_sin_confirmacion() {
    let m = Monorepo::new().await;
    let repo = m
        .clone(
            "mono",
            Some(PartialCloneFilterDto::BlobNone),
            Some(&["apps/web", "libs"]),
        )
        .await;
    std::fs::write(Path::new(&repo).join("libs/core/lib.rs"), "// sucio\n").unwrap();
    std::fs::write(Path::new(&repo).join("libs/core/nuevo.rs"), "// nuevo\n").unwrap();

    let preview = SparsePreviewQueryHandler::new(m.gateway())
        .handle(
            VcSparsePreview {
                repo: repo.clone(),
                paths: Some(v(&["apps/web"])),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert_eq!(preview.disappear, v(&["libs"]));
    assert!(preview.appear.is_empty());
    assert_eq!(
        preview.at_risk,
        v(&["libs/core/lib.rs", "libs/core/nuevo.rs"])
    );

    let set = SetSparsePathsHandler::new(m.gateway());
    let msg = |confirmed| SetSparsePaths {
        repo: repo.clone(),
        paths: v(&["apps/web"]),
        confirmed,
    };
    let e = set.handle(msg(false), &Ctx::default()).await.unwrap_err();
    assert_eq!(e.code, "sparse.dirty-paths");
    assert!(exists(&repo, "libs/core/lib.rs"));
    assert_eq!(
        std::fs::read_to_string(Path::new(&repo).join("libs/core/lib.rs")).unwrap(),
        "// sucio\n"
    );

    set.handle(msg(true), &Ctx::default()).await.unwrap();
    let dto = SparseCheckoutQueryHandler::new(m.gateway())
        .handle(VcSparseCheckout { repo: repo.clone() }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(dto.paths, v(&["apps/web"]));
    // git no borra los cambios sin commit: los deja en disco.
    assert_eq!(
        std::fs::read_to_string(Path::new(&repo).join("libs/core/lib.rs")).unwrap(),
        "// sucio\n"
    );
}

#[tokio::test]
async fn f_40_4_desactivar_y_volver_a_activar() {
    let m = Monorepo::new().await;
    let repo = m
        .clone(
            "mono",
            Some(PartialCloneFilterDto::BlobNone),
            Some(&["libs"]),
        )
        .await;
    let toggle = SetSparseEnabledHandler::new(m.gateway());
    let msg = |enabled| SetSparseEnabled {
        repo: repo.clone(),
        enabled,
        confirmed: false,
    };
    toggle.handle(msg(false), &Ctx::default()).await.unwrap();
    for rel in ["apps/api/lib.rs", "docs/guia.md", "libs/core/lib.rs"] {
        assert!(exists(&repo, rel), "{rel}");
    }
    let query = SparseCheckoutQueryHandler::new(m.gateway());
    let dto = query
        .handle(VcSparseCheckout { repo: repo.clone() }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(dto.mode, CheckoutModeDto::Partial);
    assert!(!dto.sparse && dto.paths.is_empty());

    // Activar deja solo la raíz; con cambios fuera exige confirmación.
    std::fs::write(Path::new(&repo).join("docs/guia.md"), "# Cambio\n").unwrap();
    let e = toggle.handle(msg(true), &Ctx::default()).await.unwrap_err();
    assert_eq!(e.code, "sparse.dirty-paths");
    git_checkout(&m, &repo, "docs/guia.md").await;
    toggle.handle(msg(true), &Ctx::default()).await.unwrap();
    assert!(exists(&repo, "README.md"));
    assert!(!exists(&repo, "docs/guia.md"));
    let dto = query
        .handle(VcSparseCheckout { repo }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(dto.mode, CheckoutModeDto::PartialSparse);
    assert!(dto.paths.is_empty());
}

async fn git_checkout(m: &Monorepo, repo: &str, rel: &str) {
    m.git
        .exec(repo, &git_args!["checkout", "--", rel])
        .await
        .unwrap();
}
