//! F-27: ignorar desde Cambios sobre git real en carpetas temporales.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    IgnoreKindDto, IgnorePath, IgnoreTargetDto, SaveRulesFile, UntrackPaths, VcIgnorePreview,
    VcRulesFile, VcRulesPreview, VcTrackedIgnored,
};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::ports::IgnoreGateway;
use arka_core::version_control::application::ports::WorkingTreeGateway;
use arka_core::version_control::application::{
    IgnorePathHandler, IgnorePreviewQueryHandler, RulesFileQueryHandler, RulesPreviewQueryHandler,
    SaveRulesFileHandler, TrackedIgnoredQueryHandler, UntrackPathsHandler,
};
use arka_infra::{GitIgnoreFiles, GitRunner, GitWorkingTree};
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
    repo: String,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-ignore-")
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
        let repo = base.join("app").to_string_lossy().into_owned();
        std::fs::create_dir_all(&repo).unwrap();
        let sb = Self {
            _tmp: tmp,
            repo,
            git,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.write("README.md", "hola");
        sb.write("config/local.toml", "secreto = 1");
        sb.sh(&["add", "."]).await;
        sb.sh(&["commit", "-q", "-m", "inicial"]).await;
        sb
    }

    fn write(&self, rel: &str, content: &str) {
        let p = Path::new(&self.repo).join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(&self.repo, &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn untracked(&self) -> Vec<String> {
        GitWorkingTree::new(self.git.clone())
            .status(&self.repo)
            .await
            .expect("status")
            .files
            .into_iter()
            .filter(|f| f.worktree == arka_contract::FileState::Untracked)
            .map(|f| f.path)
            .collect()
    }

    fn gw(&self) -> Arc<GitIgnoreFiles> {
        Arc::new(GitIgnoreFiles::new(self.git.clone()))
    }
}

fn add(repo: &str, path: &str, kind: IgnoreKindDto, target: IgnoreTargetDto) -> IgnorePath {
    IgnorePath {
        repo: repo.into(),
        path: path.into(),
        kind,
        target,
        untrack: false,
    }
}

#[tokio::test]
async fn f_27_ignora_por_extension_en_gitignore_sin_duplicar() {
    let sb = Sandbox::new().await;
    sb.write("logs/app.log", "x");
    sb.write("otra/b.log", "y");
    assert_eq!(sb.untracked().await.len(), 2);

    let h = IgnorePathHandler::new(sb.gw());
    for _ in 0..2 {
        h.handle(
            add(
                &sb.repo,
                "logs/app.log",
                IgnoreKindDto::Extension,
                IgnoreTargetDto::Gitignore,
            ),
            &Ctx::default(),
        )
        .await
        .expect("ignore");
    }
    let gitignore = std::fs::read_to_string(Path::new(&sb.repo).join(".gitignore")).unwrap();
    assert_eq!(gitignore, "*.log\n");
    assert_eq!(sb.untracked().await, vec![".gitignore"]);
}

#[tokio::test]
async fn f_27_excluir_solo_en_local_usa_info_exclude() {
    let sb = Sandbox::new().await;
    sb.write("tmp/cache.bin", "x");
    let preview = IgnorePreviewQueryHandler::new(sb.gw())
        .handle(
            VcIgnorePreview {
                repo: sb.repo.clone(),
                path: "tmp/cache.bin".into(),
                kind: IgnoreKindDto::Folder,
                target: IgnoreTargetDto::Exclude,
            },
            &Ctx::default(),
        )
        .await
        .expect("preview");
    assert_eq!(preview.pattern, "/tmp/");
    assert_eq!(preview.file, ".git/info/exclude");
    assert!(!preview.tracked);

    IgnorePathHandler::new(sb.gw())
        .handle(
            add(
                &sb.repo,
                "tmp/cache.bin",
                IgnoreKindDto::Folder,
                IgnoreTargetDto::Exclude,
            ),
            &Ctx::default(),
        )
        .await
        .expect("exclude");
    // No aparece en Cambios y no se crea `.gitignore`.
    assert!(sb.untracked().await.is_empty());
    assert!(!Path::new(&sb.repo).join(".gitignore").exists());
}

#[tokio::test]
async fn f_27_un_archivo_con_seguimiento_se_deja_de_seguir_con_confirmacion() {
    let sb = Sandbox::new().await;
    let preview = IgnorePreviewQueryHandler::new(sb.gw())
        .handle(
            VcIgnorePreview {
                repo: sb.repo.clone(),
                path: "config/local.toml".into(),
                kind: IgnoreKindDto::File,
                target: IgnoreTargetDto::Gitignore,
            },
            &Ctx::default(),
        )
        .await
        .expect("preview");
    assert!(preview.tracked);
    assert_eq!(preview.pattern, "/config/local.toml");

    IgnorePathHandler::new(sb.gw())
        .handle(
            IgnorePath {
                untrack: true,
                ..add(
                    &sb.repo,
                    "config/local.toml",
                    IgnoreKindDto::File,
                    IgnoreTargetDto::Gitignore,
                )
            },
            &Ctx::default(),
        )
        .await
        .expect("untrack");
    // Sigue en disco, pero ya no está en el índice.
    assert!(Path::new(&sb.repo).join("config/local.toml").exists());
    let tracked = sb.sh(&["ls-files", "--", "config/local.toml"]).await;
    assert!(tracked.trim().is_empty());
}

#[tokio::test]
async fn f_27_2_gitignore_de_carpeta_y_aviso_de_regla_existente() {
    let sb = Sandbox::new().await;
    sb.write("web/debug.log", "x");
    sb.write("web/keep.log", "y");
    IgnorePathHandler::new(sb.gw())
        .handle(
            add(
                &sb.repo,
                "web/debug.log",
                IgnoreKindDto::Extension,
                IgnoreTargetDto::FolderGitignore,
            ),
            &Ctx::default(),
        )
        .await
        .expect("ignore en carpeta");
    let folder = std::fs::read_to_string(Path::new(&sb.repo).join("web/.gitignore")).unwrap();
    assert_eq!(folder, "*.log\n");
    assert!(!Path::new(&sb.repo).join(".gitignore").exists());

    let preview = IgnorePreviewQueryHandler::new(sb.gw())
        .handle(
            VcIgnorePreview {
                repo: sb.repo.clone(),
                path: "web/keep.log".into(),
                kind: IgnoreKindDto::File,
                target: IgnoreTargetDto::Gitignore,
            },
            &Ctx::default(),
        )
        .await
        .expect("preview");
    let rule = preview.ignored_by.expect("ya ignorado");
    assert_eq!(rule.file, "web/.gitignore");
    assert_eq!(rule.line, 1);
    assert_eq!(rule.pattern, "*.log");

    let none = IgnorePreviewQueryHandler::new(sb.gw())
        .handle(
            VcIgnorePreview {
                repo: sb.repo.clone(),
                path: "README.md".into(),
                kind: IgnoreKindDto::File,
                target: IgnoreTargetDto::Gitignore,
            },
            &Ctx::default(),
        )
        .await
        .expect("preview");
    assert_eq!(none.ignored_by, None);
}

#[tokio::test]
async fn f_27_3_editor_guarda_el_texto_exacto_y_previsualiza_patrones() {
    let sb = Sandbox::new().await;
    sb.write("web/dist/app.js", "x");
    sb.write("web/a.log", "y");
    sb.write("raiz.log", "z");
    let missing = RulesFileQueryHandler::new(sb.gw())
        .handle(
            VcRulesFile {
                repo: sb.repo.clone(),
                file: "web/.gitignore".into(),
            },
            &Ctx::default(),
        )
        .await
        .expect("leer");
    assert!(!missing.exists);

    let text = "# web\n\n/dist/\n*.log   \n";
    SaveRulesFileHandler::new(sb.gw())
        .handle(
            SaveRulesFile {
                repo: sb.repo.clone(),
                file: "web/.gitignore".into(),
                content: text.into(),
            },
            &Ctx::default(),
        )
        .await
        .expect("guardar");
    let saved = std::fs::read_to_string(Path::new(&sb.repo).join("web/.gitignore")).unwrap();
    assert_eq!(saved, text);

    let preview = RulesPreviewQueryHandler::new(sb.gw())
        .handle(
            VcRulesPreview {
                repo: sb.repo.clone(),
                file: "web/.gitignore".into(),
                content: text.into(),
            },
            &Ctx::default(),
        )
        .await
        .expect("vista previa");
    assert_eq!(preview.len(), 2);
    assert_eq!(preview[0].line, 3);
    assert_eq!(preview[0].matches, vec!["web/dist/app.js".to_string()]);
    // `*.log` del .gitignore de web/ no alcanza a la raíz.
    assert_eq!(preview[1].matches, vec!["web/a.log".to_string()]);
}

#[tokio::test]
async fn f_27_4_detecta_y_deja_de_seguir_archivos_ignorados_con_seguimiento() {
    let sb = Sandbox::new().await;
    sb.write(".gitignore", "/config/\n");
    let list = || TrackedIgnoredQueryHandler::new(sb.gw());
    let found = list()
        .handle(
            VcTrackedIgnored {
                repo: sb.repo.clone(),
            },
            &Ctx::default(),
        )
        .await
        .expect("listar");
    assert_eq!(found.paths, vec!["config/local.toml".to_string()]);

    UntrackPathsHandler::new(sb.gw())
        .handle(
            UntrackPaths {
                repo: sb.repo.clone(),
                paths: found.paths,
            },
            &Ctx::default(),
        )
        .await
        .expect("untrack");
    assert!(Path::new(&sb.repo).join("config/local.toml").exists());
    let left = list()
        .handle(
            VcTrackedIgnored {
                repo: sb.repo.clone(),
            },
            &Ctx::default(),
        )
        .await
        .expect("listar");
    assert!(left.paths.is_empty());
}

/// `a[1].txt` es una ruta, no un patrón: `a1.txt` no se toca.
#[tokio::test]
async fn f_27_dejar_de_seguir_trata_la_ruta_como_literal() {
    let sb = Sandbox::new().await;
    for file in ["a[1].txt", "a1.txt", "b[1].txt", "b1.txt"] {
        sb.write(file, "x\n");
    }
    sb.sh(&["add", "."]).await;
    let gw = sb.gw();
    gw.untrack(&sb.repo, "a[1].txt").await.expect("untrack");
    gw.untrack_paths(&sb.repo, &["b[1].txt".into()])
        .await
        .expect("untrack_paths");
    assert!(gw.is_tracked(&sb.repo, "a1.txt").await.unwrap());
    assert!(gw.is_tracked(&sb.repo, "b1.txt").await.unwrap());
    assert!(!gw.is_tracked(&sb.repo, "a[1].txt").await.unwrap());
    assert!(!gw.is_tracked(&sb.repo, "b[1].txt").await.unwrap());
}
