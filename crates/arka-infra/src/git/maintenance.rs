//! Adaptador de `RepositoryMaintenanceReader` y `RepositoryMaintenanceWriter` (F-17.1–F-17.4) sobre `git count-objects`, `gc`,
//! `remote prune`, `fsck` y `maintenance`.

use arka_core::shared::{AppResult, DomainError, GitRevision, Progress};
use arka_core::version_control::application::ports::{
    CancelToken, RepositoryMaintenanceReader, RepositoryMaintenanceWriter,
};
use arka_core::version_control::domain::{
    FsckReport, MaintenanceStatus, RepositorySize, StaleRemoteBranch, parse_maintenance_tasks,
    parse_remote_prune, repo_is_registered, supports_maintenance,
};
use async_trait::async_trait;
use std::path::{Path, PathBuf};

use super::runner::{GitOptions, GitRunner, check};
use crate::git_args;

/// Argumentos de `git gc` (siempre en array, nunca a través de un shell).
pub(crate) fn gc_args(aggressive: bool) -> Vec<String> {
    let mut args = git_args!["gc", "--prune=now"];
    if aggressive {
        args.push("--aggressive".into());
    }
    args
}

/// Argumentos de `git fsck`; `--progress` hace que el progreso llegue por stderr en streaming.
pub(crate) fn fsck_args() -> Vec<String> {
    git_args!["fsck", "--progress"]
}

/// Argumentos de `git maintenance <acción>`; la acción se valida con una lista cerrada.
pub(crate) fn maintenance_args(action: &str) -> Vec<String> {
    debug_assert!(matches!(action, "run" | "start" | "stop"));
    git_args!["maintenance", action]
}

fn output_text(out: &crate::process::ProcessOutput) -> String {
    format!("{}\n{}", out.stdout, out.stderr)
}

/// Traduce el fallo de `git maintenance` a un mensaje que explique si el sistema no lo soporta.
fn maintenance_error(action: &str, e: DomainError) -> DomainError {
    let lower = e.message.to_lowercase();
    if lower.contains("not a git command")
        || lower.contains("unknown subcommand")
        || (lower.contains("maintenance") && lower.contains("unknown"))
    {
        return DomainError::new(
            "maintenance.unsupported",
            "Tu versión de git no incluye `git maintenance` (necesitas git 2.30 o superior). Actualiza git para programar el mantenimiento automático.",
        );
    }
    DomainError::new(
        format!("maintenance.{action}-failed"),
        format!(
            "No se pudo {} el mantenimiento automático en este sistema: {}",
            if action == "start" {
                "programar"
            } else {
                "detener"
            },
            e.message
        ),
    )
}

#[derive(Clone)]
pub struct GitRepositoryMaintenance {
    git: GitRunner,
}

impl GitRepositoryMaintenance {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    /// Ejecuta git conservando stdout y stderr (fsck y `remote prune` reparten su salida entre ambos).
    async fn capture(
        &self,
        repo: &str,
        args: &[String],
        opts: &GitOptions,
        ok_codes: &[i32],
    ) -> AppResult<String> {
        let out = self.git.run_raw(Some(repo), args, opts).await;
        let text = output_text(&out);
        check(out, ok_codes)?;
        Ok(text)
    }
}

#[async_trait]
impl RepositoryMaintenanceReader for GitRepositoryMaintenance {
    async fn size(&self, repo: &str) -> AppResult<RepositorySize> {
        let out = self
            .git
            .exec(repo, &git_args!["count-objects", "-v"])
            .await?;
        RepositorySize::parse(&out)
    }

    async fn remotes(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self.git.exec(repo, &git_args!["remote"]).await?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect())
    }

    async fn stale_remote_branches(&self, repo: &str) -> AppResult<Vec<StaleRemoteBranch>> {
        let mut stale = Vec::new();
        for remote in self.remotes(repo).await? {
            let args = git_args!["remote", "prune", "--dry-run", &remote];
            let text = self
                .capture(repo, &args, &GitOptions::default(), &[0])
                .await?;
            for item in parse_remote_prune(&text, &remote) {
                if !stale.contains(&item) {
                    stale.push(item);
                }
            }
        }
        Ok(stale)
    }

    async fn fsck(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<FsckReport> {
        let opts = GitOptions {
            progress,
            cancel,
            ..Default::default()
        };
        // fsck devuelve 1 cuando encuentra problemas: son parte del informe, no un fallo del puerto.
        let text = self.capture(repo, &fsck_args(), &opts, &[0, 1]).await?;
        Ok(FsckReport::parse(&text))
    }

    async fn maintenance_status(&self, repo: &str) -> AppResult<MaintenanceStatus> {
        let version = self.git.exec(repo, &git_args!["version"]).await?;
        if !supports_maintenance(&version) {
            return Ok(MaintenanceStatus::default());
        }
        let root = self
            .git
            .try_exec(repo, &git_args!["rev-parse", "--show-toplevel"])
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| repo.to_string());
        // `--get-regexp` sale con 1 si no hay ninguna clave `maintenance.*` y con 0 si las hay.
        let opts = GitOptions {
            ok_codes: Some(vec![0, 1]),
            ..Default::default()
        };
        let config = self
            .git
            .exec_with(
                Some(repo),
                &git_args!["config", "--get-regexp", "^maintenance\\."],
                &opts,
            )
            .await?;
        Ok(MaintenanceStatus {
            supported: true,
            enabled: repo_is_registered(&config, &root),
            tasks: parse_maintenance_tasks(&config),
        })
    }
}

#[async_trait]
impl RepositoryMaintenanceWriter for GitRepositoryMaintenance {
    async fn optimize(
        &self,
        repo: &str,
        aggressive: bool,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        if let Some(p) = &progress {
            p("Analizando objetos sueltos…".into());
        }
        let opts = GitOptions {
            progress: progress.clone(),
            cancel,
            ..Default::default()
        };
        let result = self
            .git
            .exec_with(Some(repo), &gc_args(aggressive), &opts)
            .await;
        if result.is_ok()
            && let Some(p) = &progress
        {
            p("Objetos empaquetados".into());
        }
        result.map(drop)
    }

    async fn prune_remote(
        &self,
        repo: &str,
        remote: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        let remote = GitRevision::parse(
            remote,
            "vc.invalid-ref",
            format!("Referencia no válida: {remote}"),
        )?;
        let opts = GitOptions {
            progress,
            cancel,
            ..Default::default()
        };
        self.git
            .exec_with(
                Some(repo),
                &git_args!["remote", "prune", remote.value()],
                &opts,
            )
            .await
            .map(drop)
    }

    async fn maintenance_run(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        let opts = GitOptions {
            progress,
            cancel,
            ..Default::default()
        };
        self.git
            .exec_with(Some(repo), &maintenance_args("run"), &opts)
            .await
            .map(drop)
    }

    async fn maintenance_start(
        &self,
        repo: &str,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        let opts = GitOptions {
            progress,
            cancel,
            ..Default::default()
        };
        self.git
            .exec_with(Some(repo), &maintenance_args("start"), &opts)
            .await
            .map(drop)
            .map_err(|e| maintenance_error("start", e))
    }

    async fn maintenance_stop(&self, repo: &str) -> AppResult<()> {
        self.git
            .exec(repo, &maintenance_args("stop"))
            .await
            .map(drop)
            .map_err(|e| maintenance_error("stop", e))
    }

    /// #329: borra un `index.lock` huérfano solo si no hay ningún git vivo en el repositorio.
    async fn clear_stale_lock(&self, repo: &str) -> AppResult<bool> {
        let out = self
            .git
            .exec(repo, &git_args!["rev-parse", "--git-path", "index.lock"])
            .await?;
        let lock = Path::new(repo).join(out.trim_end_matches(['\r', '\n']));
        if !lock.exists() {
            return Ok(false);
        }
        let mut dirs = vec![PathBuf::from(repo)];
        if let Some(git_dir) = lock.parent() {
            dirs.push(git_dir.to_path_buf());
        }
        let dirs: Vec<PathBuf> = dirs
            .into_iter()
            .map(|d| std::fs::canonicalize(&d).unwrap_or(d))
            .collect();
        if tokio::task::spawn_blocking(move || git_alive_in(&dirs))
            .await
            .unwrap_or(true)
        {
            return Err(DomainError::new(
                "git.lock-in-use",
                "Hay un proceso de git en marcha en este repositorio. Espera a que termine antes de limpiar el bloqueo.",
            ));
        }
        match tokio::fs::remove_file(&lock).await {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(DomainError::new(
                "git.stale-lock",
                format!("No se pudo borrar {}: {e}", lock.display()),
            )),
        }
    }
}

/// ¿Hay algún proceso de git (salvo este) cuyo directorio de trabajo esté dentro de `dirs`?
fn git_alive_in(dirs: &[PathBuf]) -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    // Si no se puede consultar el sistema, se asume lo prudente: puede haber un git vivo.
    let Ok(mut sys) = System::new() else {
        return true;
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cwd(UpdateKind::Always),
    );
    let me = sysinfo::get_current_pid().ok();
    sys.processes().values().any(|p| {
        let name = p.name().to_string_lossy().to_lowercase();
        let is_git = name == "git" || name == "git.exe" || name.starts_with("git-");
        is_git
            && Some(p.pid()) != me
            && match p.cwd() {
                Some(cwd) => {
                    let cwd = comparable_path(cwd);
                    dirs.iter().any(|d| path_within(&cwd, &comparable_path(d)))
                }
                // En Windows el cwd de otro proceso a menudo no es legible: ante la duda, vivo.
                None => cfg!(windows),
            }
    })
}

/// Ruta comparable entre plataformas: sin prefijo verbatim `\\?\`, con `/` y, en Windows,
/// en minúsculas (el sistema de archivos no distingue mayúsculas).
fn comparable_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).replace('\\', "/");
    let s = s.trim_end_matches('/').to_string();
    if cfg!(windows) { s.to_lowercase() } else { s }
}

fn path_within(cwd: &str, dir: &str) -> bool {
    cwd == dir
        || cwd
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_329_compara_rutas_sin_prefijo_verbatim_ni_separadores() {
        let cwd = comparable_path(Path::new(r"\\?\C:\repo\src"));
        assert!(path_within(&cwd, &comparable_path(Path::new(r"C:\repo"))));
        assert!(!path_within(&cwd, &comparable_path(Path::new(r"C:\re"))));
        assert!(path_within("/a/b", "/a/b"));
        assert!(!path_within("/a/bc", "/a/b"));
    }

    #[test]
    fn f_17_1_los_argumentos_de_gc_van_en_array() {
        assert_eq!(gc_args(false), vec!["gc", "--prune=now"]);
        assert_eq!(gc_args(true), vec!["gc", "--prune=now", "--aggressive"]);
    }

    #[test]
    fn f_17_3_fsck_va_sin_shell() {
        assert_eq!(fsck_args(), vec!["fsck", "--progress"]);
    }

    #[test]
    fn f_17_4_las_acciones_de_maintenance_son_una_lista_cerrada() {
        assert_eq!(maintenance_args("run"), vec!["maintenance", "run"]);
        assert_eq!(maintenance_args("start"), vec!["maintenance", "start"]);
        assert_eq!(maintenance_args("stop"), vec!["maintenance", "stop"]);
    }

    #[test]
    fn f_17_4_el_error_explica_cuando_git_no_soporta_maintenance() {
        let e = maintenance_error(
            "start",
            DomainError::new("git.failed", "git: 'maintenance' is not a git command"),
        );
        assert_eq!(e.code, "maintenance.unsupported");
        assert!(e.message.contains("2.30"));

        let e = maintenance_error(
            "start",
            DomainError::new("git.failed", "crontab: no se pudo instalar"),
        );
        assert_eq!(e.code, "maintenance.start-failed");
        assert!(e.message.contains("programar"));
    }
}
