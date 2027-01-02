//! F-29: hooks de git reales en repositorios temporales (pasa, falla y no ejecutable).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    HookManagerDto, InstallSampleHook, RunHook, SetHookEnabled, VcHookContent, VcHooks,
};
use arka_core::shared::{Ctx, DomainError, Handler};
use arka_core::version_control::application::ports::{
    BranchGateway, HookGateway, RemoteGateway, WorkingTreeGateway,
};
use arka_core::version_control::application::{
    HookContentQueryHandler, HooksQueryHandler, InstallSampleHookHandler, RunHookHandler,
    SetHookEnabledHandler,
};
use arka_infra::{GitBranches, GitHooks, GitRemotes, GitRunner, GitWorkingTree, HookRunLog};
use tempfile::TempDir;

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).expect("canonicalize")
}

struct Sandbox {
    _tmp: TempDir,
    base: PathBuf,
    repo: String,
    git: GitRunner,
    log: HookRunLog,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-hooks-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let log = HookRunLog::default();
        let git = GitRunner::new()
            .with_env(
                "GIT_CONFIG_GLOBAL",
                base.join(".gitconfig").to_string_lossy(),
            )
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com")
            .with_hook_log(log.clone());
        let repo = base.join("app").to_string_lossy().into_owned();
        std::fs::create_dir_all(&repo).unwrap();
        let sb = Self {
            _tmp: tmp,
            base,
            repo,
            git,
            log,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.write("README.md", "hola");
        sb.sh(&["add", "."]).await;
        sb.sh(&["commit", "-q", "-m", "chore: inicial"]).await;
        sb
    }

    fn write(&self, rel: &str, content: &str) {
        let p = Path::new(&self.repo).join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    fn hook(&self, name: &str, body: &str, executable: bool) {
        let p = Path::new(&self.repo).join(".git/hooks").join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mode = if executable { 0o755 } else { 0o644 };
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(&self.repo, &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn head(&self) -> String {
        self.sh(&["rev-parse", "HEAD"]).await.trim().to_string()
    }

    async fn stage(&self, file: &str) {
        self.write(file, file);
        self.sh(&["add", file]).await;
    }

    async fn commit(&self, message: &str) -> Result<String, DomainError> {
        self.commit_with(message, false).await
    }

    async fn commit_with(&self, message: &str, no_verify: bool) -> Result<String, DomainError> {
        GitWorkingTree::new(self.git.clone())
            .commit(&self.repo, message, false, no_verify)
            .await
            .map(|h| h.hash)
    }

    fn gw(&self) -> Arc<GitHooks> {
        Arc::new(GitHooks::new(self.git.clone(), self.log.clone()))
    }

    async fn hooks(&self) -> arka_contract::HooksDto {
        HooksQueryHandler::new(self.gw())
            .handle(
                VcHooks {
                    repo: self.repo.clone(),
                },
                &Ctx::default(),
            )
            .await
            .expect("hooks")
    }

    async fn run_hook(
        &self,
        name: &str,
        message: Option<&str>,
    ) -> Result<arka_contract::HookRunDto, DomainError> {
        RunHookHandler::new(self.gw())
            .handle(
                RunHook {
                    repo: self.repo.clone(),
                    name: name.into(),
                    message: message.map(str::to_string),
                },
                &Ctx::default(),
            )
            .await
    }

    async fn set_enabled(&self, name: &str, enabled: bool) -> Result<(), DomainError> {
        SetHookEnabledHandler::new(self.gw())
            .handle(
                SetHookEnabled {
                    repo: self.repo.clone(),
                    name: name.into(),
                    enabled,
                },
                &Ctx::default(),
            )
            .await
    }
}

#[tokio::test]
async fn f_29_un_pre_commit_que_pasa_deja_crear_el_commit() {
    let sb = Sandbox::new().await;
    sb.hook("pre-commit", "echo 'lint ok'\nexit 0", true);
    sb.stage("a.txt").await;
    let before = sb.head().await;
    sb.commit("feat: a").await.expect("commit");
    assert_ne!(sb.head().await, before);

    let hooks = sb.hooks().await;
    let h = hooks.hooks.iter().find(|h| h.name == "pre-commit").unwrap();
    assert!(h.active && h.executable);
    assert!(hooks.dir.ends_with(".git/hooks"));
    // Las operaciones correctas no dejan rastro: solo se guarda la salida de los fallos.
    assert!(h.last_run.is_none());
}

#[tokio::test]
async fn f_29_un_pre_commit_que_falla_muestra_su_salida_y_no_crea_el_commit() {
    let sb = Sandbox::new().await;
    sb.hook(
        "pre-commit",
        "echo 'lint: 2 errores'\necho 'archivo roto' >&2\nexit 1",
        true,
    );
    sb.stage("a.txt").await;
    let before = sb.head().await;
    let e = sb.commit("feat: a").await.unwrap_err();
    assert_eq!(e.code, "git.hook-failed");
    let hook = e.hook.expect("detalle del hook");
    assert_eq!(hook.hook, "pre-commit");
    assert_eq!(hook.exit_code, 1);
    let output = format!("{}{}", hook.stdout, hook.stderr);
    assert!(output.contains("lint: 2 errores"), "{output}");
    assert!(output.contains("archivo roto"), "{output}");
    assert_eq!(sb.head().await, before, "el commit no se crea");

    // La vista «Hooks» conoce la última salida.
    let hooks = sb.hooks().await;
    let last = hooks.hooks[0].last_run.clone().expect("última salida");
    assert_eq!(last.exit_code, 1);
    assert!(last.stderr.contains("archivo roto"));
}

#[tokio::test]
async fn f_29_un_hook_no_ejecutable_se_ve_pero_git_lo_ignora_y_no_se_ejecuta_a_mano() {
    let sb = Sandbox::new().await;
    sb.hook("pre-commit", "exit 1", false);
    let hooks = sb.hooks().await;
    let h = &hooks.hooks[0];
    assert!(h.active && !h.executable);
    sb.stage("a.txt").await;
    sb.commit("feat: a").await.expect("git ignora el hook");
    let e = sb.run_hook("pre-commit", None).await.unwrap_err();
    assert_eq!(e.code, "hook.not-executable");
}

#[tokio::test]
async fn f_29_desactivar_renombra_y_reactivar_lo_restaura() {
    let sb = Sandbox::new().await;
    sb.hook("pre-commit", "exit 1", true);
    sb.set_enabled("pre-commit", false)
        .await
        .expect("desactivar");
    let hooks_dir = Path::new(&sb.repo).join(".git/hooks");
    assert!(hooks_dir.join("pre-commit.disabled").exists());
    assert!(!hooks_dir.join("pre-commit").exists());
    let hooks = sb.hooks().await;
    assert!(!hooks.hooks[0].active);

    sb.stage("a.txt").await;
    sb.commit("feat: a").await.expect("sin hook activo");

    sb.set_enabled("pre-commit", true).await.expect("reactivar");
    assert!(hooks_dir.join("pre-commit").exists());
    sb.stage("b.txt").await;
    assert_eq!(
        sb.commit("feat: b").await.unwrap_err().code,
        "git.hook-failed"
    );
}

#[tokio::test]
async fn f_29_ejecutar_ahora_muestra_salida_codigo_y_duracion_sin_hacer_commit() {
    let sb = Sandbox::new().await;
    sb.hook("pre-commit", "echo 'revisando'\nexit 3", true);
    let before = sb.head().await;
    let run = sb.run_hook("pre-commit", None).await.expect("run");
    assert_eq!(run.exit_code, 3);
    assert!(run.stdout.contains("revisando") || run.stderr.contains("revisando"));
    assert!(run.via_git, "git moderno usa git hook run");
    assert_eq!(sb.head().await, before);
    let hooks = sb.hooks().await;
    assert_eq!(hooks.hooks[0].last_run.as_ref().unwrap().exit_code, 3);

    // Sin `git hook run` (git < 2.36) se ejecuta el script directamente.
    let direct = sb
        .gw()
        .run(&sb.repo, "pre-commit", None, false)
        .await
        .expect("directo");
    assert_eq!(direct.exit_code, 3);
    assert!(!direct.via_git);
}

#[tokio::test]
async fn f_29_el_hook_de_ejemplo_valida_conventional_commits_y_no_se_pisa() {
    let sb = Sandbox::new().await;
    let install = InstallSampleHookHandler::new(sb.gw());
    let msg = || InstallSampleHook {
        repo: sb.repo.clone(),
    };
    install
        .handle(msg(), &Ctx::default())
        .await
        .expect("instalar");
    let hooks = sb.hooks().await;
    let h = &hooks.hooks[0];
    assert_eq!(h.name, "commit-msg");
    assert!(h.executable);
    assert_eq!(h.manager, Some(HookManagerDto::Arka));

    sb.stage("a.txt").await;
    let e = sb.commit("cambios varios").await.unwrap_err();
    assert_eq!(e.hook.unwrap().hook, "commit-msg");
    sb.commit("feat(ui): vista de hooks").await.expect("válido");

    // «Ejecutar ahora» con un mensaje de prueba.
    let bad = sb.run_hook("commit-msg", Some("wip")).await.unwrap();
    assert_eq!(bad.exit_code, 1);
    let good = sb.run_hook("commit-msg", None).await.unwrap();
    assert_eq!(good.exit_code, 0);

    // Nunca sobrescribe, tampoco si está desactivado.
    assert_eq!(
        install
            .handle(msg(), &Ctx::default())
            .await
            .unwrap_err()
            .code,
        "hook.exists"
    );
    sb.set_enabled("commit-msg", false).await.unwrap();
    assert_eq!(
        install
            .handle(msg(), &Ctx::default())
            .await
            .unwrap_err()
            .code,
        "hook.exists"
    );

    let content = HookContentQueryHandler::new(sb.gw())
        .handle(
            VcHookContent {
                repo: sb.repo.clone(),
                name: "commit-msg".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(content.content.contains("Conventional Commits"));
    assert!(content.path.ends_with("commit-msg.disabled"));
}

#[tokio::test]
async fn f_29_respeta_core_hooks_path_y_detecta_gestores() {
    let sb = Sandbox::new().await;
    sb.write(
        ".husky/pre-commit",
        "#!/bin/sh\n. \"$(dirname \"$0\")/_/husky.sh\"\nexit 0\n",
    );
    std::fs::set_permissions(
        Path::new(&sb.repo).join(".husky/pre-commit"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    sb.write(".pre-commit-config.yaml", "repos: []\n");
    sb.sh(&["config", "core.hooksPath", ".husky"]).await;
    let hooks = sb.hooks().await;
    assert_eq!(hooks.hooks_path.as_deref(), Some(".husky"));
    assert!(hooks.dir.ends_with(".husky"), "{}", hooks.dir);
    assert_eq!(hooks.hooks.len(), 1);
    assert_eq!(hooks.hooks[0].manager, Some(HookManagerDto::Husky));
    assert!(hooks.managers.contains(&HookManagerDto::Husky));
    assert!(hooks.managers.contains(&HookManagerDto::PreCommit));
}

#[tokio::test]
async fn f_29_githooks_versionado_lista_sus_hooks() {
    let sb = Sandbox::new().await;
    sb.hook("pre-push", "exit 0", true);
    sb.write(".githooks/pre-commit", "#!/bin/sh\nexit 0\n");
    sb.sh(&["config", "core.hooksPath", ".githooks"]).await;
    let hooks = sb.hooks().await;
    assert_eq!(hooks.hooks.len(), 1);
    assert_eq!(hooks.hooks[0].name, "pre-commit");
    assert!(!hooks.dir_missing);
    assert_eq!(hooks.shadowed, vec!["pre-push"]);
}

#[tokio::test]
async fn f_29_avisa_si_la_carpeta_de_hooks_path_no_existe_y_hay_hooks_en_git_hooks() {
    let sb = Sandbox::new().await;
    sb.hook("pre-commit", "exit 1", true);
    sb.sh(&["config", "core.hooksPath", ".githooks"]).await;
    let hooks = sb.hooks().await;
    assert!(hooks.hooks.is_empty());
    assert!(hooks.dir_missing);
    assert_eq!(hooks.shadowed, vec!["pre-commit"]);
    // Es lo que hace git: el pre-commit de .git/hooks no se ejecuta.
    sb.stage("a.txt").await;
    sb.commit("feat: a").await.expect("git ignora .git/hooks");
}

#[tokio::test]
async fn f_29_hooks_path_que_apunta_a_git_hooks_no_anula_nada() {
    let sb = Sandbox::new().await;
    sb.hook("pre-commit", "exit 0", true);
    sb.sh(&["config", "core.hooksPath", ".git/hooks"]).await;
    let hooks = sb.hooks().await;
    assert_eq!(hooks.hooks.len(), 1);
    assert!(hooks.shadowed.is_empty());
}

#[tokio::test]
async fn f_29_una_carpeta_que_no_se_puede_leer_es_un_error_no_una_lista_vacia() {
    let sb = Sandbox::new().await;
    // Un archivo en lugar de la carpeta falla al listar también como root.
    sb.write(".githooks", "no soy una carpeta");
    sb.sh(&["config", "core.hooksPath", ".githooks"]).await;
    let e = sb.gw().snapshot(&sb.repo).await.unwrap_err();
    assert_eq!(e.code, "hook.io");
    assert!(e.message.contains(".githooks"), "{}", e.message);
}

#[tokio::test]
async fn f_29_push_y_checkout_que_fallan_por_un_hook_lo_identifican() {
    let sb = Sandbox::new().await;
    let remote = sb.base.join("remote.git");
    sb.sh(&["init", "-q", "--bare", remote.to_str().unwrap()])
        .await;
    sb.sh(&["remote", "add", "origin", remote.to_str().unwrap()])
        .await;
    sb.hook("pre-push", "echo 'tests rotos' >&2\nexit 1", true);
    let e = GitRemotes::new(sb.git.clone())
        .push(&sb.repo, true, None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "git.hook-failed");
    let hook = e.hook.unwrap();
    assert_eq!((hook.hook.as_str(), hook.exit_code), ("pre-push", 1));
    assert!(hook.stderr.contains("tests rotos"));

    sb.sh(&["branch", "otra"]).await;
    sb.hook("post-checkout", "echo 'post' >&2\nexit 2", true);
    let e = GitBranches::new(sb.git.clone())
        .checkout(&sb.repo, "otra")
        .await
        .unwrap_err();
    assert_eq!(e.hook.unwrap().exit_code, 2);
}

#[tokio::test]
async fn i362_saltar_hooks_crea_el_commit_aunque_el_pre_commit_falle() {
    let sb = Sandbox::new().await;
    sb.hook("pre-commit", "exit 1", true);
    sb.stage("a.txt").await;
    let before = sb.head().await;
    sb.commit_with("feat: a", true)
        .await
        .expect("--no-verify salta el hook");
    assert_ne!(sb.head().await, before, "el commit se crea");
}
