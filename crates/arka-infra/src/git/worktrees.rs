//! Adaptador de worktrees sobre `git worktree` (F-16).

use arka_core::shared::{AppResult, DomainError, GitRevision};
use arka_core::version_control::application::ports::{WorktreeReader, WorktreeWriter};
use arka_core::version_control::domain::{Worktree, WorktreePathState, validate_worktree_path};
use async_trait::async_trait;
use std::path::{Path, PathBuf};

use super::runner::GitRunner;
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
        // #415: mientras se puede devolver a su sitio, ningún barrido de restos la toca.
        let claim = TrashClaim::new(trash.clone());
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
                // No se borra nada: se dice dónde está la carpeta para no perder datos, y se
                // marca para que ningún barrido de restos la elimine (#415).
                let _ = tokio::fs::write(trash.join(KEEP_MARKER), b"").await;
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
        spawn_trash_cleanup(claim);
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

/// Carpetas apartadas que este proceso aún está usando (restaurando o borrando).
fn active_trash() -> &'static std::sync::Mutex<std::collections::HashSet<PathBuf>> {
    static ACTIVE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
        std::sync::LazyLock::new(Default::default);
    &ACTIVE
}

/// Reserva de una carpeta apartada: mientras viva, los barridos de restos la respetan.
struct TrashClaim(PathBuf);

impl TrashClaim {
    fn new(path: PathBuf) -> Self {
        active_trash()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(path.clone());
        Self(path)
    }
}

impl Drop for TrashClaim {
    fn drop(&mut self) {
        active_trash()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

/// Marca dentro de una carpeta apartada que no se pudo devolver a su sitio: contiene el
/// trabajo del usuario y no es un resto, así que los barridos no la tocan.
const KEEP_MARKER: &str = ".arka-keep";

/// Antigüedad mínima de una carpeta apartada ajena para considerarla un resto abandonado
/// (otra instancia de Arka puede estar borrándola o devolviéndola a su sitio).
const STALE_TRASH: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Momento (nanosegundos UNIX) en que se apartó, según el sufijo que pone [`trash_path`].
fn trash_stamp(name: &str) -> Option<u128> {
    name.strip_prefix(TRASH_PREFIX)?
        .rsplit_once('-')?
        .1
        .parse()
        .ok()
}

/// Restos de borrados anteriores que se pueden eliminar: carpetas `.arka-trash-*` que nadie de
/// este proceso tiene reservadas y que se apartaron hace más de [`STALE_TRASH`] (#415).
fn stale_trash(parent: &Path, now: std::time::SystemTime) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let now = now
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let active = active_trash().lock().unwrap_or_else(|e| e.into_inner());
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|entry| !active.contains(&entry.path()))
        .filter(|entry| !entry.path().join(KEEP_MARKER).exists())
        .filter(|entry| {
            trash_stamp(&entry.file_name().to_string_lossy())
                .is_some_and(|stamp| now.saturating_sub(stamp) >= STALE_TRASH.as_nanos())
        })
        .map(|entry| entry.path())
        .collect()
}

/// Borra la carpeta apartada sin bloquear y, de paso, las que quedaron de una sesión anterior
/// (la app se cerró a mitad de borrado). Nunca toca las de un borrado concurrente en curso.
fn spawn_trash_cleanup(claim: TrashClaim) {
    let cleanup = move || {
        let _ = std::fs::remove_dir_all(&claim.0);
        if let Some(parent) = claim.0.parent() {
            for leftover in stale_trash(parent, std::time::SystemTime::now()) {
                let _ = std::fs::remove_dir_all(leftover);
            }
        }
        drop(claim);
    };
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn_blocking(cleanup);
        }
        Err(_) => cleanup(),
    }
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
impl WorktreeReader for GitWorktrees {
    async fn list(&self, repo: &str) -> AppResult<Vec<Worktree>> {
        let out = self
            .git
            .exec(repo, &git_args!["worktree", "list", "--porcelain"])
            .await?;
        Ok(parse_worktree_list(&out))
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
        let branch = GitRevision::parse(
            branch,
            "vc.invalid-ref",
            format!("Referencia no válida: {branch}"),
        )?;
        let out = self
            .git
            .exec(repo, &git_args!["branch", "--merged"])
            .await?;
        Ok(out.lines().any(|line| {
            line.trim()
                .trim_start_matches(['*', '+'])
                .trim()
                .eq(branch.value())
        }))
    }
}

#[async_trait]
impl WorktreeWriter for GitWorktrees {
    async fn add(
        &self,
        repo: &str,
        path: &str,
        reference: &str,
        new_branch: Option<&str>,
    ) -> AppResult<()> {
        let path = validate_worktree_path(path)?;
        let reference = GitRevision::parse(
            reference,
            "vc.invalid-ref",
            format!("Referencia no válida: {reference}"),
        )?;
        let mut args = git_args!["worktree", "add"];
        let branch = new_branch
            .map(|b| GitRevision::parse(b, "vc.invalid-ref", format!("Referencia no válida: {b}")))
            .transpose()?;
        if let Some(branch) = &branch {
            args.extend(git_args!["-b", branch.value()]);
        }
        args.extend(git_args!["--", path, reference.value()]);
        // #370: con `-b`, git crea la rama antes de preparar la carpeta y no la deshace si
        // falla. Solo se borra si no existía antes de esta operación.
        let existed = match &branch {
            Some(branch) => self.local_branch_exists(repo, branch.value()).await,
            None => true,
        };
        let result = self.git.exec(repo, &args).await.map(drop);
        if let (Err(_), Some(branch)) = (&result, &branch)
            && !existed
            && self.local_branch_exists(repo, branch.value()).await
        {
            let _ = self
                .git
                .exec(repo, &git_args!["branch", "-D", "--", branch.value()])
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

    /// #415 (auditoría, hallazgo 12): el barrido de restos no toca la carpeta de un borrado
    /// concurrente en curso (reservada o reciente), solo los restos abandonados.
    #[test]
    fn audit_415_el_barrido_respeta_los_borrados_en_curso() {
        let parent = tempfile::tempdir().unwrap();
        let now = std::time::SystemTime::now();
        let nanos = |ago: std::time::Duration| {
            (now - ago)
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        };
        let make = |name: String| {
            let p = parent.path().join(name);
            std::fs::create_dir(&p).unwrap();
            p
        };
        let old = std::time::Duration::from_secs(3600);
        let abandoned = make(format!("{TRASH_PREFIX}a-1-{}", nanos(old)));
        let recent = make(format!("{TRASH_PREFIX}b-1-{}", nanos(Default::default())));
        let claimed = make(format!("{TRASH_PREFIX}c-1-{}", nanos(old)));
        let _other = make("proyecto".into());
        let _unparsable = make(format!("{TRASH_PREFIX}sin-sello"));
        let kept = make(format!("{TRASH_PREFIX}d-1-{}", nanos(old)));
        std::fs::write(kept.join(KEEP_MARKER), "").unwrap();
        let claim = TrashClaim::new(claimed.clone());

        assert_eq!(
            stale_trash(parent.path(), now),
            std::slice::from_ref(&abandoned)
        );
        drop(claim);
        let mut after = stale_trash(parent.path(), now);
        after.sort();
        assert_eq!(after, [abandoned, claimed]);
        assert!(!after.contains(&recent));
    }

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
