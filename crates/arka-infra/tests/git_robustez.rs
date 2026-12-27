//! #329: timeouts por defecto, cancelación del grupo de procesos y bloqueos `index.lock`.
//!
//! Usa repositorios temporales con configuración global vacía e identidad local, y un `git`
//! falso (script ejecutable, solo Unix) para simular procesos lentos.

use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::time::{Duration, Instant};

use arka_core::version_control::application::ports::RepositoryMaintenanceWriter;
#[cfg(unix)]
use arka_infra::GitTimeouts;
use arka_infra::{GitRepositoryMaintenance, GitRunner};
use tempfile::TempDir;
use tokio::sync::{Mutex, MutexGuard};

/// Los tests de este archivo se ejecutan de uno en uno: `clear_stale_lock` mira los procesos
/// de git de todo el sistema y en Windows el cwd de otro proceso a menudo no es legible, así
/// que el git de un test paralelo haría creer a otro que su repositorio está en uso.
static SERIAL: Mutex<()> = Mutex::const_new(());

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
    _serial: MutexGuard<'static, ()>,
}

impl Sandbox {
    async fn new() -> Self {
        let serial = SERIAL.lock().await;
        let tmp = tempfile::Builder::new()
            .prefix("arka-329-")
            .tempdir()
            .expect("tempdir");
        let dir = canonical(tmp.path());
        let global = dir.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        let work = dir.join("repo con espacios ñ");
        std::fs::create_dir(&work).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            dir: work,
            git,
            _serial: serial,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.sh(&["config", "user.name", "Test"]).await;
        sb.sh(&["config", "user.email", "t@x.com"]).await;
        sb
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
        match self.git.exec(self.root(), &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn try_sh(&self, args: &[&str]) -> Result<String, arka_core::shared::DomainError> {
        let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
        self.git.exec(self.root(), &args).await
    }
}

#[tokio::test]
async fn un_index_lock_huerfano_se_traduce_a_stale_lock_y_se_puede_limpiar() {
    let sb = Sandbox::new().await;
    std::fs::write(sb.dir.join("a.txt"), "uno\n").unwrap();
    // Simula una operación cancelada a medias: el lock se queda en el repo.
    let lock = sb.dir.join(".git").join("index.lock");
    std::fs::write(&lock, "").unwrap();

    let e = sb.try_sh(&["add", "--", "a.txt"]).await.unwrap_err();
    assert_eq!(e.code, "git.stale-lock", "{e:?}");

    let maintenance = GitRepositoryMaintenance::new(sb.git.clone());
    assert!(
        maintenance
            .clear_stale_lock(sb.root())
            .await
            .expect("limpia")
    );
    assert!(!lock.exists());
    sb.sh(&["add", "--", "a.txt"]).await;
    // Sin lock no hay nada que limpiar.
    assert!(!maintenance.clear_stale_lock(sb.root()).await.unwrap());
}

#[tokio::test]
async fn no_limpia_el_lock_si_hay_un_git_vivo_en_el_repo() {
    let sb = Sandbox::new().await;
    let lock = sb.dir.join(".git").join("index.lock");
    std::fs::write(&lock, "").unwrap();
    // `git cat-file --batch` espera en stdin: un git vivo dentro del repositorio.
    let mut alive = tokio::process::Command::new("git")
        .args(["cat-file", "--batch"])
        .current_dir(&sb.dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("git vivo");
    let maintenance = GitRepositoryMaintenance::new(sb.git.clone());
    let e = maintenance.clear_stale_lock(sb.root()).await.unwrap_err();
    assert_eq!(e.code, "git.lock-in-use", "{e:?}");
    assert!(lock.exists());
    alive.kill().await.unwrap();
}

/// `git` falso que no termina por sí solo (simula un remoto o un hook colgados).
#[cfg(unix)]
fn slow_git(dir: &Path) -> String {
    // Lo crea `install` en otro proceso: ningún `fork` paralelo hereda un descriptor de
    // escritura sobre el ejecutable (`ETXTBSY`, ver #257).
    let path = dir.join("git-lento");
    let source = dir.join(".git-lento.src");
    std::fs::write(&source, "#!/bin/sh\nexec sleep 30\n").unwrap();
    let status = std::process::Command::new("install")
        .args(["-m", "755"])
        .arg(&source)
        .arg(&path)
        .status()
        .expect("install");
    assert!(status.success());
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
#[tokio::test]
async fn un_git_colgado_se_corta_con_el_timeout_por_defecto() {
    let tmp = tempfile::tempdir().unwrap();
    let git = GitRunner::new().with_timeouts(GitTimeouts {
        network: Duration::from_millis(300),
        local: Duration::from_millis(300),
        long: Duration::from_millis(300),
    });
    git.set_git_path(slow_git(tmp.path()));
    let cwd = tmp.path().to_str().unwrap();
    for args in [
        arka_infra::git_args!["fetch", "--all"],
        arka_infra::git_args!["log", "--oneline"],
        arka_infra::git_args!["gc"],
    ] {
        let started = Instant::now();
        let e = git.exec(cwd, &args).await.unwrap_err();
        assert_eq!(e.code, "git.timeout", "{args:?}: {e:?}");
        assert!(started.elapsed() < Duration::from_secs(5), "{args:?}");
    }
}

/// Un `git add` real cortado a medias (con `index.lock` tomado) no deja el bloqueo atrás.
#[cfg(unix)]
#[tokio::test]
async fn f_329_cortar_un_git_add_no_deja_index_lock() {
    let sb = Sandbox::new().await;
    std::fs::write(sb.dir.join(".gitattributes"), "*.txt filter=lento\n").unwrap();
    std::fs::write(sb.dir.join("a.txt"), "uno\n").unwrap();
    sb.sh(&["config", "filter.lento.clean", "sleep 30; cat"])
        .await;
    let short = Duration::from_millis(500);
    let git = sb.git.clone().with_timeouts(GitTimeouts {
        network: short,
        local: short,
        long: short,
    });
    let started = Instant::now();
    let e = git
        .exec(sb.root(), &arka_infra::git_args!["add", "--", "a.txt"])
        .await
        .unwrap_err();
    assert_eq!(e.code, "git.timeout", "{e:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!sb.dir.join(".git/index.lock").exists());
}

/// Si el proceso ignora SIGTERM se acaba matando igualmente.
#[cfg(unix)]
#[tokio::test]
async fn f_329_un_proceso_que_ignora_sigterm_se_mata_tras_el_margen() {
    let started = Instant::now();
    let out = arka_infra::process::run(
        "sh",
        &arka_infra::git_args!["-c", "trap '' TERM; while :; do sleep 0.1; done"],
        arka_infra::process::RunOptions {
            timeout: Some(Duration::from_millis(200)),
            ..Default::default()
        },
    )
    .await;
    assert!(out.interrupted.is_some());
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[tokio::test]
async fn un_estado_de_rebase_corrupto_no_bloquea_abortar() {
    use arka_core::version_control::application::ports::IntegrationGateway;
    use arka_core::version_control::domain::{RebaseAction, RebasePlan, RebaseStep};

    let sb = Sandbox::new().await;
    let commit = |file: &'static str, content: &'static str, msg: &'static str| {
        let sb = &sb;
        async move {
            std::fs::write(sb.dir.join(file), content).unwrap();
            sb.sh(&["add", "--", file]).await;
            sb.sh(&["commit", "-q", "-m", msg]).await;
        }
    };
    commit("a.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    commit("a.txt", "feature", "feature").await;
    let hash = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.sh(&["switch", "-q", "main"]).await;
    commit("a.txt", "main", "main").await;
    sb.sh(&["switch", "-q", "feature"]).await;

    let integration = arka_infra::GitIntegration::new(sb.git.clone());
    let plan = RebasePlan::new(vec![RebaseStep::new(&hash, RebaseAction::Pick)]).unwrap();
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(out.in_progress);

    let state = sb.dir.join(".git").join("arka-rebase.json");
    assert!(state.exists());
    // Sin temporales a medio escribir junto al estado.
    let leftovers: Vec<_> = std::fs::read_dir(sb.dir.join(".git"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("arka-rebase.json.")
        })
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // Un JSON truncado (p. ej. un cierre a mitad de escritura) degrada a «sin estado».
    std::fs::write(&state, "{\"branch\":\"feat").unwrap();
    let aborted = integration
        .abort_operation(sb.root())
        .await
        .expect("abortar con estado corrupto");
    assert!(!aborted.in_progress, "{}", aborted.message);
    assert!(!state.exists());
}
