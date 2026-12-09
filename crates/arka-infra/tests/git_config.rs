//! F-39: configuración de git y herramientas externas contra git real.
//!
//! Cada test usa un `HOME` y un `GIT_CONFIG_GLOBAL` temporales y `GIT_CONFIG_NOSYSTEM`: nunca se
//! toca la configuración real del usuario.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use arka_contract::{
    ExternalTools, GitConfig, GitConfigScope, OpenDiffTool, OpenMergeTool, SetGitConfig,
    UnsetGitConfig,
};
use arka_core::settings::application::{
    ExternalToolsHandler, GitConfigGateway, GitConfigHandler, OpenDiffToolHandler,
    OpenMergeToolHandler, SetGitConfigHandler, UnsetGitConfigHandler,
};
use arka_core::settings::domain::git_config::REDACTED;
use arka_core::shared::{Ctx, Handler};
use arka_infra::{GitConfigCli, GitRunner};
use tempfile::TempDir;

struct Sandbox {
    _tmp: TempDir,
    base: PathBuf,
    repo: String,
    git: GitRunner,
    gateway: Arc<dyn GitConfigGateway>,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-gitconfig-")
            .tempdir()
            .expect("tempdir");
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let git = GitRunner::new()
            .with_env("HOME", home.to_string_lossy())
            .with_env("XDG_CONFIG_HOME", home.join(".config").to_string_lossy())
            .with_env(
                "GIT_CONFIG_GLOBAL",
                home.join(".gitconfig").to_string_lossy(),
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
            gateway: Arc::new(GitConfigCli::new(git.clone())),
            base,
            repo,
            git,
        };
        sb.run(&["init", "-q", "-b", "main"]).await;
        sb
    }

    async fn run(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
        self.git.exec(&self.repo, &args).await.expect("git")
    }

    fn write(&self, name: &str, content: &str) {
        std::fs::write(Path::new(&self.repo).join(name), content).unwrap();
    }

    async fn set(&self, scope: GitConfigScope, key: &str, value: &str) {
        SetGitConfigHandler::new(self.gateway.clone())
            .handle(
                SetGitConfig {
                    repo: Some(self.repo.clone()),
                    scope,
                    key: key.into(),
                    value: value.into(),
                },
                &Ctx::default(),
            )
            .await
            .expect("set");
    }

    async fn config(&self) -> arka_contract::GitConfigDto {
        GitConfigHandler::new(self.gateway.clone())
            .handle(
                GitConfig {
                    repo: Some(self.repo.clone()),
                },
                &Ctx::default(),
            )
            .await
            .expect("config")
    }
}

async fn wait_for(path: &Path) -> bool {
    for _ in 0..100 {
        if path.exists() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test]
async fn f_39_lista_escribe_y_detecta_conflictos_global_local() {
    let sb = Sandbox::new().await;
    sb.set(GitConfigScope::Global, "pull.rebase", "false").await;
    sb.set(GitConfigScope::Local, "pull.rebase", "true").await;
    sb.set(GitConfigScope::Global, "fetch.prune", "true").await;

    let dto = sb.config().await;
    assert!(dto.has_local);
    let global = dto
        .global
        .iter()
        .find(|e| e.key == "pull.rebase")
        .expect("global");
    assert!(
        global.origin.ends_with("home/.gitconfig"),
        "{}",
        global.origin
    );
    assert!(!global.effective, "local la anula");
    let local = dto
        .local
        .iter()
        .find(|e| e.key == "pull.rebase")
        .expect("local");
    assert!(local.effective);
    assert!(local.origin.ends_with(".git/config"), "{}", local.origin);
    assert_eq!(dto.conflicts.len(), 1);
    assert_eq!(dto.conflicts[0].local_value, "true");
    let pull = dto
        .effective
        .iter()
        .find(|e| e.key == "pull.rebase")
        .unwrap();
    assert_eq!(
        (pull.value.as_str(), pull.scope.as_str()),
        ("true", "local")
    );

    // Nunca toca la configuración real: el archivo global está en el HOME temporal.
    let file = std::fs::read_to_string(sb.base.join("home/.gitconfig")).unwrap();
    assert!(file.contains("prune = true"), "{file}");
}

#[tokio::test]
async fn f_39_valores_sensibles_redactados_y_credential_helper_solo_lectura() {
    let sb = Sandbox::new().await;
    sb.set(GitConfigScope::Global, "gitlab.token", "glpat-secreto-123")
        .await;
    sb.run(&[
        "remote",
        "add",
        "origin",
        "https://ana:ghp_url_secreto@github.com/a/b.git",
    ])
    .await;
    sb.run(&["config", "--global", "credential.helper", "store"])
        .await;

    let dto = sb.config().await;
    let json = serde_json::to_string(&dto).unwrap();
    assert!(!json.contains("glpat-secreto-123"), "{json}");
    assert!(!json.contains("ghp_url_secreto"), "{json}");
    let token = dto.global.iter().find(|e| e.key == "gitlab.token").unwrap();
    assert!(token.sensitive);
    assert_eq!(token.value, REDACTED);
    let helper = dto
        .global
        .iter()
        .find(|e| e.key == "credential.helper")
        .unwrap();
    assert!(helper.read_only);

    let err = SetGitConfigHandler::new(sb.gateway.clone())
        .handle(
            SetGitConfig {
                repo: None,
                scope: GitConfigScope::Global,
                key: "credential.helper".into(),
                value: "cache".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "git-config.read-only");
}

#[tokio::test]
async fn f_39_borra_una_clave_con_varias_apariciones() {
    let sb = Sandbox::new().await;
    sb.run(&["config", "--local", "--add", "remote.origin.push", "a"])
        .await;
    sb.run(&["config", "--local", "--add", "remote.origin.push", "b"])
        .await;
    let unset = UnsetGitConfigHandler::new(sb.gateway.clone());
    let msg = || UnsetGitConfig {
        repo: Some(sb.repo.clone()),
        scope: GitConfigScope::Local,
        key: "remote.origin.push".into(),
    };
    unset.handle(msg(), &Ctx::default()).await.unwrap();
    assert!(
        !sb.config()
            .await
            .local
            .iter()
            .any(|e| e.key == "remote.origin.push")
    );
    // Borrar una clave que ya no existe no es un error.
    unset.handle(msg(), &Ctx::default()).await.unwrap();
}

#[tokio::test]
async fn f_39_global_sin_archivo_y_sin_repositorio() {
    let sb = Sandbox::new().await;
    let dto = GitConfigHandler::new(sb.gateway.clone())
        .handle(GitConfig { repo: None }, &Ctx::default())
        .await
        .unwrap();
    assert!(dto.global.is_empty());
    assert!(!dto.has_local);
}

#[tokio::test]
async fn f_39_detecta_herramientas_reales_y_propias() {
    let sb = Sandbox::new().await;
    sb.set(GitConfigScope::Global, "difftool.marca.cmd", "true")
        .await;
    sb.set(GitConfigScope::Global, "diff.tool", "marca").await;
    let dto = ExternalToolsHandler::new(sb.gateway.clone())
        .handle(
            ExternalTools {
                repo: Some(sb.repo.clone()),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(
        dto.diff_tools.iter().any(|t| t.name == "meld"),
        "git conoce meld aunque no esté instalada: {:?}",
        dto.diff_tools
    );
    let mine = dto.diff_tools.iter().find(|t| t.name == "marca").unwrap();
    assert!(mine.available && mine.user_defined);
    assert_eq!(dto.diff_tool.as_deref(), Some("marca"));
    assert!(!dto.merge_tools.is_empty());
}

#[tokio::test]
async fn f_39_abre_difftool_como_proceso_aparte() {
    let sb = Sandbox::new().await;
    sb.write("a.txt", "uno\n");
    sb.run(&["add", "a.txt"]).await;
    sb.run(&["commit", "-qm", "inicial"]).await;
    sb.write("a.txt", "dos\n");
    let marker = sb.base.join("difftool-ran");
    sb.set(
        GitConfigScope::Local,
        "difftool.marca.cmd",
        &format!("cat \"$REMOTE\" > '{}'", marker.display()),
    )
    .await;
    sb.set(GitConfigScope::Local, "diff.tool", "marca").await;

    OpenDiffToolHandler::new(sb.gateway.clone())
        .handle(
            OpenDiffTool {
                repo: sb.repo.clone(),
                path: "a.txt".into(),
                ..Default::default()
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(wait_for(&marker).await, "git difftool no se lanzó");
    // El diff es del árbol de trabajo: la herramienta recibe la versión nueva.
    for _ in 0..50 {
        if std::fs::read_to_string(&marker).unwrap_or_default() == "dos\n" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "dos\n");

    // Commit raíz: se compara contra el árbol vacío.
    let root = sb.run(&["rev-parse", "HEAD"]).await.trim().to_string();
    std::fs::remove_file(&marker).unwrap();
    OpenDiffToolHandler::new(sb.gateway.clone())
        .handle(
            OpenDiffTool {
                repo: sb.repo.clone(),
                path: "a.txt".into(),
                commit: Some(root),
                ..Default::default()
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(wait_for(&marker).await, "difftool del commit raíz");
}

#[tokio::test]
async fn f_39_fallback_si_la_herramienta_no_esta() {
    let sb = Sandbox::new().await;
    let open = || OpenMergeTool {
        repo: sb.repo.clone(),
        path: "a.txt".into(),
    };
    let err = OpenMergeToolHandler::new(sb.gateway.clone())
        .handle(open(), &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(err.code, "external-tool.not-configured");
    sb.set(
        GitConfigScope::Global,
        "merge.tool",
        "herramienta-que-no-existe",
    )
    .await;
    let err = OpenMergeToolHandler::new(sb.gateway.clone())
        .handle(open(), &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(err.code, "external-tool.not-found");
}

#[tokio::test]
async fn f_39_abre_mergetool_sobre_un_conflicto() {
    let sb = Sandbox::new().await;
    sb.write("c.txt", "base\n");
    sb.run(&["add", "c.txt"]).await;
    sb.run(&["commit", "-qm", "base"]).await;
    sb.run(&["checkout", "-qb", "otra"]).await;
    sb.write("c.txt", "otra\n");
    sb.run(&["commit", "-qam", "otra"]).await;
    sb.run(&["checkout", "-q", "main"]).await;
    sb.write("c.txt", "main\n");
    sb.run(&["commit", "-qam", "main"]).await;
    let merge = sb
        .git
        .run_raw(
            Some(&sb.repo),
            &["merge".to_string(), "otra".to_string()],
            &Default::default(),
        )
        .await;
    assert_ne!(merge.code, 0, "debe haber conflicto");
    let marker = sb.base.join("mergetool-ran");
    sb.set(
        GitConfigScope::Local,
        "mergetool.marca.cmd",
        &format!("cp \"$REMOTE\" \"$MERGED\" && touch '{}'", marker.display()),
    )
    .await;
    sb.set(
        GitConfigScope::Local,
        "mergetool.marca.trustExitCode",
        "true",
    )
    .await;
    sb.set(GitConfigScope::Local, "merge.tool", "marca").await;

    OpenMergeToolHandler::new(sb.gateway.clone())
        .handle(
            OpenMergeTool {
                repo: sb.repo.clone(),
                path: "c.txt".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(wait_for(&marker).await, "git mergetool no se lanzó");
}
