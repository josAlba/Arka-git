//! Adaptador de worktrees sobre `git worktree` (F-16).

use arka_core::shared::{AppResult, DomainError};
use arka_core::version_control::application::ports::WorktreeGateway;
use arka_core::version_control::domain::{Worktree, WorktreePathState, validate_worktree_path};
use async_trait::async_trait;
use std::path::{Path, PathBuf};

use super::runner::GitRunner;
use super::version_control::safe_ref;
use crate::git_args;

#[derive(Clone)]
pub struct GitWorktrees {
    git: GitRunner,
}

impl GitWorktrees {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    /// #400: `git worktree remove` borra archivo a archivo; con `node_modules/`, `vendor/` o
    /// `target/` (y más en discos externos, exFAT o con antivirus) tarda minutos y parece
    /// colgado. Aquí la carpeta se aparta con un rename (instantáneo en el mismo volumen), git
    /// solo quita sus metadatos y los archivos se borran después, sin bloquear la operación.
    ///
    /// Devuelve `None` (y deja todo como estaba) si no se puede usar el atajo: entonces se
    /// hace el `git worktree remove` normal, con sus reglas y mensajes de siempre.
    async fn remove_fast(&self, repo: &str, path: &str, force: bool) -> Option<AppResult<()>> {
        let dir = Path::new(path);
        // Submódulos: git tiene reglas propias para ellos; se dejan al camino normal.
        if dir.join(".gitmodules").exists() || !dir.join(".git").is_file() {
            return None;
        }
        // Sin force, git rechaza un worktree con cambios o archivos sin seguimiento.
        if !force {
            let status = self
                .git
                .exec(
                    path,
                    &git_args!["status", "--porcelain", "--ignore-submodules=none"],
                )
                .await;
            if !matches!(status, Ok(out) if out.trim().is_empty()) {
                return None;
            }
        }
        let trash = trash_path(dir)?;
        if tokio::fs::rename(dir, &trash).await.is_err() {
            // Windows con archivos abiertos, otro volumen…: camino normal.
            return None;
        }
        // Con la carpeta fuera, git solo borra `.git/worktrees/<id>` (y aplica el bloqueo).
        let removed = self
            .git
            .exec(repo, &git_args!["worktree", "remove", "--", path])
            .await;
        if removed.is_err() {
            if let Err(e) = tokio::fs::rename(&trash, dir).await {
                // No se borra nada: se dice dónde está la carpeta para no perder datos.
                return Some(Err(DomainError::new(
                    "worktree.restore-failed",
                    format!(
                        "git no eliminó el worktree y no se pudo devolver su carpeta a {path}: está en {} ({e}).",
                        trash.display()
                    ),
                )));
            }
            return None;
        }
        spawn_trash_cleanup(trash);
        Some(Ok(()))
    }
}

/// Prefijo de las carpetas apartadas para borrar en segundo plano.
const TRASH_PREFIX: &str = ".arka-trash-";

/// Carpeta hermana (mismo volumen, así el rename es atómico) donde se aparta el worktree.
fn trash_path(dir: &Path) -> Option<PathBuf> {
    let parent = dir.parent()?;
    let name = dir.file_name()?.to_string_lossy();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    Some(parent.join(format!(
        "{TRASH_PREFIX}{name}-{}-{stamp}",
        std::process::id()
    )))
}

/// Borra la carpeta apartada sin bloquear y, de paso, las que quedaron de una sesión anterior
/// (la app se cerró a mitad de borrado).
fn spawn_trash_cleanup(trash: PathBuf) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        let _ = std::fs::remove_dir_all(&trash);
        return;
    };
    runtime.spawn_blocking(move || {
        let _ = std::fs::remove_dir_all(&trash);
        let Some(parent) = trash.parent() else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(parent) else {
            return;
        };
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(TRASH_PREFIX)
                && entry.file_type().is_ok_and(|t| t.is_dir())
            {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    });
}

fn split_reason(line: &str, prefix: &str) -> (bool, Option<String>) {
    if line == prefix {
        return (true, None);
    }
    match line.strip_prefix(&format!("{prefix} ")) {
        Some(reason) if !reason.trim().is_empty() => (true, Some(reason.trim().to_string())),
        Some(_) => (true, None),
        None => (false, None),
    }
}

/// Parsea `git worktree list --porcelain`; el primero es el worktree principal.
pub fn parse_worktree_list(out: &str) -> Vec<Worktree> {
    #[derive(Default)]
    struct Entry {
        path: String,
        head: String,
        branch: Option<String>,
        is_locked: bool,
        lock_reason: Option<String>,
        is_prunable: bool,
        prunable_reason: Option<String>,
        is_detached: bool,
    }

    impl Entry {
        fn finish(self, is_main: bool) -> Option<Worktree> {
            if self.path.is_empty() {
                return None;
            }
            Some(Worktree {
                path: self.path,
                head: self.head,
                branch: self.branch,
                is_main,
                is_locked: self.is_locked,
                lock_reason: self.lock_reason,
                is_prunable: self.is_prunable,
                prunable_reason: self.prunable_reason,
                is_detached: self.is_detached,
            })
        }
    }

    let mut list = Vec::new();
    let mut current = Entry::default();
    for line in out.lines() {
        if line.trim().is_empty() {
            if let Some(w) = std::mem::take(&mut current).finish(list.is_empty()) {
                list.push(w);
            }
            continue;
        }
        if let Some(path) = line.strip_prefix("worktree ") {
            current.path = path.to_string();
        } else if let Some(head) = line.strip_prefix("HEAD ") {
            current.head = head.to_string();
        } else if let Some(branch) = line.strip_prefix("branch ") {
            current.branch = Some(
                branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch)
                    .to_string(),
            );
        } else if line == "detached" {
            current.is_detached = true;
        } else if line == "bare" {
            current.is_detached = false;
        } else if let (true, reason) = split_reason(line, "locked") {
            current.is_locked = true;
            current.lock_reason = reason;
        } else if let (true, reason) = split_reason(line, "prunable") {
            current.is_prunable = true;
            current.prunable_reason = reason;
        }
    }
    if let Some(w) = current.finish(list.is_empty()) {
        list.push(w);
    }
    list
}

impl GitWorktrees {
    /// Si la rama local existe (`refs/heads/<branch>`).
    async fn local_branch_exists(&self, repo: &str, branch: &str) -> bool {
        let reference = format!("refs/heads/{branch}");
        self.git
            .exec(
                repo,
                &git_args!["rev-parse", "--verify", "--quiet", reference.as_str()],
            )
            .await
            .is_ok()
    }
}

#[async_trait]
impl WorktreeGateway for GitWorktrees {
    async fn list(&self, repo: &str) -> AppResult<Vec<Worktree>> {
        let out = self
            .git
            .exec(repo, &git_args!["worktree", "list", "--porcelain"])
            .await?;
        Ok(parse_worktree_list(&out))
    }

    async fn add(
        &self,
        repo: &str,
        path: &str,
        reference: &str,
        new_branch: Option<&str>,
    ) -> AppResult<()> {
        let path = validate_worktree_path(path)?;
        let reference = safe_ref(reference)?;
        let mut args = git_args!["worktree", "add"];
        let branch = new_branch.map(safe_ref).transpose()?;
        if let Some(branch) = branch {
            args.extend(git_args!["-b", branch]);
        }
        args.extend(git_args!["--", path, reference]);
        // #370: con `-b`, git crea la rama antes de preparar la carpeta y no la deshace si
        // falla. Solo se borra si no existía antes de esta operación.
        let existed = match branch {
            Some(branch) => self.local_branch_exists(repo, branch).await,
            None => true,
        };
        let result = self.git.exec(repo, &args).await.map(drop);
        if let (Err(_), Some(branch)) = (&result, branch)
            && !existed
            && self.local_branch_exists(repo, branch).await
        {
            let _ = self
                .git
                .exec(repo, &git_args!["branch", "-D", "--", branch])
                .await;
        }
        result
    }

    async fn remove(&self, repo: &str, path: &str, force: bool) -> AppResult<()> {
        let path = validate_worktree_path(path)?;
        if let Some(result) = self.remove_fast(repo, path, force).await {
            return result;
        }
        let mut args = git_args!["worktree", "remove"];
        if force {
            args.push("--force".into());
        }
        args.extend(git_args!["--", path]);
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn lock(&self, repo: &str, path: &str, reason: Option<&str>) -> AppResult<()> {
        let path = validate_worktree_path(path)?;
        let mut args = git_args!["worktree", "lock"];
        if let Some(reason) = reason.filter(|r| !r.trim().is_empty()) {
            args.extend(git_args!["--reason", reason.trim()]);
        }
        args.extend(git_args!["--", path]);
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn unlock(&self, repo: &str, path: &str) -> AppResult<()> {
        let path = validate_worktree_path(path)?;
        self.git
            .exec(repo, &git_args!["worktree", "unlock", "--", path])
            .await
            .map(drop)
    }

    async fn prune(&self, repo: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["worktree", "prune", "-v"])
            .await
            .map(drop)
    }

    async fn path_state(&self, path: &str) -> AppResult<WorktreePathState> {
        let path = validate_worktree_path(path)?;
        match tokio::fs::metadata(path).await {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(WorktreePathState::Missing),
            Err(_) => Ok(WorktreePathState::Occupied),
            Ok(meta) if !meta.is_dir() => Ok(WorktreePathState::Occupied),
            Ok(_) => {
                let mut entries = tokio::fs::read_dir(path).await.map_err(|e| {
                    DomainError::new(
                        "worktree.invalid-path",
                        format!("No se puede leer la carpeta {path}: {e}"),
                    )
                })?;
                match entries.next_entry().await {
                    Ok(Some(_)) => Ok(WorktreePathState::Occupied),
                    Ok(None) => Ok(WorktreePathState::Empty),
                    Err(e) => Err(DomainError::new(
                        "worktree.invalid-path",
                        format!("No se puede leer la carpeta {path}: {e}"),
                    )),
                }
            }
        }
    }

    async fn is_branch_merged(&self, repo: &str, branch: &str) -> AppResult<bool> {
        let branch = safe_ref(branch)?;
        let out = self
            .git
            .exec(repo, &git_args!["branch", "--merged"])
            .await?;
        Ok(out
            .lines()
            .any(|line| line.trim().trim_start_matches(['*', '+']).trim().eq(branch)))
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn i400_la_carpeta_apartada_es_hermana_oculta_y_reconocible() {
        let dir = std::path::Path::new("/repos/app.worktrees/feature-x");
        let trash = super::trash_path(dir).unwrap();
        assert_eq!(
            trash.parent(),
            dir.parent(),
            "mismo volumen: rename atómico"
        );
        let name = trash.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with(".arka-trash-feature-x-"), "{name}");
        assert_ne!(trash_path(dir), Some(dir.to_path_buf()));
        assert_eq!(trash_path(std::path::Path::new("/")), None);
    }

    use super::*;

    #[test]
    fn parsea_worktree_list_con_bloqueos_y_huerfanos() {
        let out = "\
worktree /repos/app
HEAD aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
branch refs/heads/main

worktree /repos/app.worktrees/feature-login
HEAD bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
branch refs/heads/feature/login
locked en pruebas

worktree /repos/app.worktrees/viejo
HEAD cccccccccccccccccccccccccccccccccccccccc
detached
prunable gitdir file points to non-existent location
";
        let list = parse_worktree_list(out);
        assert_eq!(list.len(), 3);
        assert!(list[0].is_main);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[1].branch.as_deref(), Some("feature/login"));
        assert!(list[1].is_locked);
        assert_eq!(list[1].lock_reason.as_deref(), Some("en pruebas"));
        assert!(list[2].is_detached);
        assert!(list[2].is_prunable);
        assert_eq!(
            list[2].prunable_reason.as_deref(),
            Some("gitdir file points to non-existent location")
        );
    }

    #[test]
    fn un_bloqueo_sin_motivo_y_salida_vacia() {
        let list = parse_worktree_list("worktree /r\nHEAD abc\nbranch refs/heads/main\nlocked\n");
        assert!(list[0].is_locked);
        assert_eq!(list[0].lock_reason, None);
        assert!(parse_worktree_list("").is_empty());
    }
}
