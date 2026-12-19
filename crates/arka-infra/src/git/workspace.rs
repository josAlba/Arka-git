//! Adaptadores de `workspace`: inspección de repositorios, init y clone.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{InspectDto, LastCommitDto, ProjectSnapshotDto};
use arka_core::shared::{AppResult, Clock, Ctx, DomainError, GitRevision};
use arka_core::workspace::application::ports::{
    CloneRequest, InitRequest, RepositoryFactory, RepositoryInspector,
};
use async_trait::async_trait;
use chrono::{Datelike, Local, NaiveDate};

use super::parsers::parse_status_v2;
use super::runner::{GitOptions, GitRunner};
use super::templates::{gitignore_template, license_text};
use crate::git_args;
use crate::store::SystemClock;

/// Días de actividad reciente en la tarjeta de proyecto.
const ACTIVITY_DAYS: usize = 84;

/// git devuelve rutas con `/` también en Windows (`C:/Users/…`): se pasan al formato del sistema.
pub fn to_os_path(path: &str, windows: bool) -> String {
    if windows {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

fn exists(path: &str) -> impl Future<Output = bool> + use<> {
    let p = PathBuf::from(path);
    async move { tokio::fs::try_exists(p).await.unwrap_or(false) }
}

fn io_error(e: std::io::Error) -> DomainError {
    DomainError::new(
        "fs.write-failed",
        format!("No se pudo escribir en disco: {e}"),
    )
}

#[derive(Clone)]
pub struct GitRepositoryInspector {
    git: GitRunner,
    clock: Arc<dyn Clock>,
}

impl GitRepositoryInspector {
    pub fn new(git: GitRunner) -> Self {
        Self {
            git,
            clock: Arc::new(SystemClock),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }
}

/// Reparte fechas `AAAA-MM-DD` en `ACTIVITY_DAYS` casillas que terminan en `today`.
pub fn activity(dates: &str, today: NaiveDate) -> Vec<u32> {
    let mut cells = vec![0u32; ACTIVITY_DAYS];
    for d in dates
        .lines()
        .filter_map(|l| NaiveDate::parse_from_str(l.trim(), "%Y-%m-%d").ok())
    {
        let ago = (today - d).num_days();
        if (0..ACTIVITY_DAYS as i64).contains(&ago) {
            cells[ACTIVITY_DAYS - 1 - ago as usize] += 1;
        }
    }
    cells
}

#[async_trait]
impl RepositoryInspector for GitRepositoryInspector {
    async fn inspect(&self, path: &str) -> AppResult<InspectDto> {
        if !exists(path).await {
            return Ok(InspectDto {
                is_repository: false,
                root: None,
            });
        }
        let out = self
            .git
            .try_exec(path, &git_args!["rev-parse", "--show-toplevel"])
            .await;
        Ok(
            match out.map(|o| o.trim().to_string()).filter(|o| !o.is_empty()) {
                Some(root) => InspectDto {
                    is_repository: true,
                    root: Some(to_os_path(&root, cfg!(windows))),
                },
                None => InspectDto {
                    is_repository: false,
                    root: None,
                },
            },
        )
    }

    async fn snapshot(&self, path: &str) -> AppResult<ProjectSnapshotDto> {
        let name = path
            .split(['/', '\\'])
            .rfind(|s| !s.is_empty())
            .unwrap_or(path)
            .to_string();
        let empty = ProjectSnapshotDto {
            path: path.to_string(),
            name,
            exists: false,
            branch: None,
            dirty_count: 0,
            ahead: 0,
            behind: 0,
            upstream: None,
            last_commit: None,
            recent_activity: vec![0; ACTIVITY_DAYS],
        };
        if !exists(path).await {
            return Ok(empty);
        }
        let status_args = git_args![
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=normal"
        ];
        let last_args = git_args!["log", "-1", "--format=%s%x1f%aI%x1f%an"];
        let since = format!("--since={ACTIVITY_DAYS}.days");
        let dates_args = git_args![
            "log",
            "--all",
            since,
            "--format=%ad",
            "--date=format-local:%Y-%m-%d"
        ];
        let (status, last, dates) = tokio::join!(
            self.git.try_exec(path, &status_args),
            self.git.try_exec(path, &last_args),
            self.git.try_exec(path, &dates_args),
        );
        let Some(status) = status else {
            return Ok(empty);
        };
        let s = parse_status_v2(&status);
        let today = self.clock.now().with_timezone(&Local).date_naive();
        let last_commit = last.filter(|l| !l.trim().is_empty()).map(|l| {
            let p: Vec<&str> = l.trim().split('\x1f').collect();
            let f = |i: usize| p.get(i).copied().unwrap_or_default().to_string();
            LastCommitDto {
                summary: f(0),
                date: f(1),
                author: f(2),
            }
        });
        Ok(ProjectSnapshotDto {
            exists: true,
            branch: s.branch,
            dirty_count: u32::try_from(s.files.len()).unwrap_or(u32::MAX),
            ahead: s.ahead,
            behind: s.behind,
            upstream: s.upstream,
            last_commit,
            recent_activity: activity(&dates.unwrap_or_default(), today),
            ..empty
        })
    }
}

#[derive(Clone)]
pub struct GitRepositoryFactory {
    git: GitRunner,
}

impl GitRepositoryFactory {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

async fn write_file(dir: &Path, name: &str, content: &str) -> AppResult<()> {
    tokio::fs::write(dir.join(name), content)
        .await
        .map_err(io_error)
}

#[async_trait]
impl RepositoryFactory for GitRepositoryFactory {
    async fn init(&self, req: InitRequest) -> AppResult<()> {
        let branch = GitRevision::parse(
            &req.initial_branch,
            "vc.invalid-ref",
            format!("Referencia no válida: {}", req.initial_branch),
        )?;
        let dir = PathBuf::from(&req.path);
        tokio::fs::create_dir_all(&dir).await.map_err(io_error)?;
        self.git
            .exec(&req.path, &git_args!["init", "-b", branch.value()])
            .await?;
        let mut files: Vec<String> = Vec::new();
        if req.with_readme {
            write_file(&dir, "README.md", &format!("# {}\n", req.name)).await?;
            files.push("README.md".into());
        }
        if let Some(template) = req
            .gitignore_template
            .as_deref()
            .and_then(gitignore_template)
        {
            write_file(&dir, ".gitignore", template).await?;
            files.push(".gitignore".into());
        }
        if let Some(license) = req.license {
            let text = license_text(
                license,
                req.author_name.as_deref().unwrap_or_default(),
                Local::now().year(),
            );
            write_file(&dir, "LICENSE", &text).await?;
            files.push("LICENSE".into());
        }
        if !files.is_empty() {
            let mut add = git_args!["add", "--"];
            add.extend(files);
            self.git.exec(&req.path, &add).await?;
            self.git
                .exec(
                    &req.path,
                    &git_args!["commit", "-m", "chore: initial commit"],
                )
                .await?;
        }
        Ok(())
    }

    async fn clone_repo(&self, req: CloneRequest, ctx: &Ctx) -> AppResult<()> {
        let mut args = git_args!["clone", "--progress"];
        if let Some(b) = req.branch.as_deref().filter(|b| !b.is_empty()) {
            let b = GitRevision::parse(b, "vc.invalid-ref", format!("Referencia no válida: {b}"))?;
            args.extend(git_args!["--branch", b.value()]);
        }
        if let Some(d) = req.depth.filter(|d| *d > 0) {
            args.extend(git_args!["--depth", d.to_string()]);
        }
        // F-40.1: clonado parcial y sparse checkout en cono.
        if let Some(filter) = req.filter {
            args.push(format!("--filter={}", filter.git_spec()));
        }
        if req.sparse.is_some() {
            args.push("--sparse".into());
        }
        args.extend(git_args!["--", &req.url, &req.path]);
        let mut opts = GitOptions::from_ctx(ctx);
        opts.env.extend(clone_lfs_env(req.skip_lfs));
        self.git.exec_with(None, &args, &opts).await?;
        if let Some(dirs) = req.sparse.as_ref().filter(|d| !d.is_empty()) {
            let mut set = git_args!["sparse-checkout", "set", "--cone", "--"];
            set.extend(dirs.iter().cloned());
            self.git.exec_with(Some(&req.path), &set, &opts).await?;
        }
        Ok(())
    }

    async fn path_exists(&self, path: &str) -> bool {
        exists(path).await
    }

    fn join_path(&self, parent: &str, child: &str) -> String {
        Path::new(parent).join(child).to_string_lossy().into_owned()
    }
}

/// F-26.15: entorno del clon sin objetos LFS (solo punteros; `git lfs pull` los trae después).
pub fn clone_lfs_env(skip_lfs: bool) -> Vec<(String, String)> {
    if skip_lfs {
        vec![("GIT_LFS_SKIP_SMUDGE".into(), "1".into())]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_26_15_clonar_sin_lfs_salta_el_smudge() {
        assert_eq!(
            clone_lfs_env(true),
            vec![("GIT_LFS_SKIP_SMUDGE".to_string(), "1".to_string())]
        );
        assert!(clone_lfs_env(false).is_empty());
    }

    #[test]
    fn normaliza_la_raiz_de_git_al_formato_de_windows() {
        assert_eq!(
            to_os_path("C:/Users/ana/proyectos/app", true),
            r"C:\Users\ana\proyectos\app"
        );
        assert_eq!(to_os_path("/home/ana/app", false), "/home/ana/app");
    }

    #[test]
    fn actividad_de_84_dias_del_mas_antiguo_al_mas_reciente() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let a = activity(
            "2026-11-30\n2026-11-30\n2026-11-29\n2026-09-08\n2026-09-07\n2026-12-01\nbasura\n",
            today,
        );
        assert_eq!(a.len(), 84);
        assert_eq!(a[83], 2);
        assert_eq!(a[82], 1);
        assert_eq!(a[0], 1, "hace 83 días entra");
        assert_eq!(
            a.iter().sum::<u32>(),
            4,
            "fuera de rango y futuras se ignoran"
        );
    }

    #[test]
    fn join_path_usa_el_separador_del_sistema() {
        let f = GitRepositoryFactory::new(GitRunner::new());
        let joined = f.join_path("padre", "hijo");
        assert_eq!(PathBuf::from(&joined), Path::new("padre").join("hijo"));
    }
}
