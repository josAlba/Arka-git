//! Adaptadores de `version-control` sobre la CLI de git.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use arka_contract::{
    AuthorDto, BranchesDto, CommitDetailDto, HashDto, HistoryFilterDto, MergesFilter, RemoteDto,
    RepoOperation,
};
use arka_core::assistant::application::ports::{CommitContext, RepoTextSource};
use arka_core::shared::{AppResult, DomainError, GitRevision, Progress};
use arka_core::version_control::application::ports::{
    BranchReader, BranchWriter, CancelToken, CommitDate, CommitHistoryReader, FileHistoryReader,
    ForcePushPreview, LogEntry, LostCommit, OperationOutcome, PatchApplication, PatchGateway,
    RemoteReader, RemoteWriter, RepoStatus, StashReader, StashWriter, TagPushResult, TagReader,
    TagWriter, WorkingTreeReader, WorkingTreeWriter,
};
use arka_core::version_control::domain::{
    BlameReport, FileHistoryEntry, StashEntry, TagEntry, parse_blame_porcelain, parse_file_history,
    parse_remote_verbose, parse_stash_list, parse_tag_list,
};
use async_trait::async_trait;

use super::parsers::{
    BRANCH_FORMAT, DETAIL_FORMAT, LOG_FORMAT, STASH_LIST_FORMAT, TAG_LIST_FORMAT,
    parse_commit_files, parse_log, parse_refs, parse_status_v2,
};
use super::runner::{GitOptions, GitRunner, check};
use crate::git_args;

/// Normalización léxica (sin tocar el disco) de `root/p`: resuelve `.` y `..`.
fn lexical_join(root: &Path, p: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for c in root.join(p).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Ruta absoluta del repo sin `..`; si es relativa, respecto al directorio actual.
fn absolute_root(repo: &str) -> PathBuf {
    let p = Path::new(repo);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    lexical_join(&abs, ".")
}

/// Resuelve `p` dentro de `repo`; `None` si cae fuera (o es la propia raíz).
pub fn resolve_inside(repo: &str, p: &str) -> Option<PathBuf> {
    let root = absolute_root(repo);
    let full = lexical_join(&root, p);
    (full != root && full.starts_with(&root)).then_some(full)
}

fn outside(p: &str) -> DomainError {
    DomainError::new(
        "vc.path-outside-repo",
        format!("Ruta fuera del repositorio: {p}"),
    )
}

/// Lo que `git clean` no ha borrado: repositorios o worktrees anidados.
fn nested_repos_left(paths: &[&str]) -> DomainError {
    DomainError::new(
        "vc.discard-nested-repo",
        format!(
            "Se ha descartado el resto, pero estas carpetas son repositorios o worktrees de git \
             anidados y Arka no las borra: {}. Elimínalas a mano (o con «Eliminar worktree») o \
             añádelas al .gitignore.",
            paths.join(", ")
        ),
    )
}

fn lines(s: &str) -> impl Iterator<Item = &str> {
    s.lines().filter(|l| !l.is_empty())
}

// ───────────────────────────── Historial ─────────────────────────────

#[derive(Clone)]
pub struct GitHistoryReader {
    git: GitRunner,
}

impl GitHistoryReader {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    /// Diff de `path` con `base` (`git diff`/`git show` sin rutas). Limitado a una ruta, git no ve
    /// de dónde viene un renombrado y lo enseña como nuevo: en ese caso se busca el original y se
    /// piden las dos rutas.
    async fn file_diff(&self, repo: &str, base: &[String], path: &str) -> AppResult<String> {
        let with_paths = |paths: &[&str]| {
            let mut args = git_args!["--literal-pathspecs"];
            args.extend(base.iter().cloned());
            args.push("--".into());
            args.extend(paths.iter().map(|p| (*p).to_string()));
            args
        };
        let out = self.git.exec(repo, &with_paths(&[path])).await?;
        let is_new = out
            .lines()
            .take_while(|l| !l.starts_with("@@"))
            .any(|l| l.starts_with("new file mode "));
        if !is_new {
            return Ok(out);
        }
        let mut args = base.to_vec();
        args.extend(git_args!["--name-status", "--diff-filter=R", "-z", "--"]);
        let renames = self.git.try_exec(repo, &args).await.unwrap_or_default();
        match renamed_from(&renames, path) {
            Some(original) => self.git.exec(repo, &with_paths(&[original, path])).await,
            None => Ok(out),
        }
    }
}

/// Ruta original de `path` en la salida de `--name-status --diff-filter=R -z`
/// (`R<similitud>␀<original>␀<nueva>␀`).
fn renamed_from<'a>(out: &'a str, path: &str) -> Option<&'a str> {
    let mut fields = out.split('\0');
    while let (Some(_), Some(original), Some(new)) = (fields.next(), fields.next(), fields.next()) {
        if new == path {
            return Some(original);
        }
    }
    None
}

/// `<n>\t<autor>` de `git shortlog -s`, o una línea de `git log` por commit.
fn parse_author_count(line: &str) -> (u32, &str) {
    line.split_once('\t')
        .and_then(|(n, author)| Some((n.trim().parse().ok()?, author)))
        .unwrap_or((1, line))
}

/// Mensajes de git cuando el repositorio aún no tiene commits.
fn is_empty_repo_error(stderr: &str) -> bool {
    let s = stderr.to_lowercase();
    [
        "does not have any commits",
        "bad default revision",
        "bad revision 'head'",
        "unknown revision",
    ]
    .iter()
    .any(|n| s.contains(n))
}

/// Argumentos de `git log`; `--skip` evita reparsear el prefijo ya cacheado (F-02.1).
fn log_args(f: &HistoryFilterDto, skip: u32, limit: u32) -> AppResult<Vec<String>> {
    let mut args = git_args![
        "log",
        "--topo-order",
        format!("--format={LOG_FORMAT}"),
        format!("--max-count={limit}"),
        "--decorate=short",
        "--decorate-refs-exclude=refs/stash",
    ];
    if skip > 0 {
        args.push(format!("--skip={skip}"));
    }
    if let Some(t) = f.text.as_deref().filter(|t| !t.is_empty()) {
        args.extend(git_args![format!("--grep={t}"), "--regexp-ignore-case"]);
    }
    if let Some(a) = f.author.as_deref().filter(|a| !a.is_empty()) {
        args.extend(git_args![format!("--author={a}"), "--regexp-ignore-case"]);
    }
    if let Some(s) = f.since.as_deref().filter(|s| !s.is_empty()) {
        args.push(format!("--since={s}T00:00:00"));
    }
    if let Some(u) = f.until.as_deref().filter(|u| !u.is_empty()) {
        args.push(format!("--until={u}T23:59:59"));
    }
    match f.merges {
        MergesFilter::Only => args.push("--merges".into()),
        MergesFilter::Exclude => args.push("--no-merges".into()),
        MergesFilter::All => {}
    }
    if let Some(h) = f.hash.as_deref().filter(|h| !h.is_empty()) {
        let h = GitRevision::parse(h, "vc.invalid-ref", format!("Referencia no válida: {h}"))?;
        args.extend(git_args![h.value(), "-n", "1"]);
    } else if !f.branches.is_empty() {
        for b in &f.branches {
            let b = GitRevision::parse(b, "vc.invalid-ref", format!("Referencia no válida: {b}"))?;
            args.push(b.into_inner());
        }
    } else {
        args.extend(git_args!["--branches", "--remotes", "--tags", "HEAD"]);
    }
    args.push("--".into());
    if let Some(p) = f.path.as_deref().filter(|p| !p.is_empty()) {
        args.push(p.to_string());
    }
    Ok(args)
}

#[async_trait]
impl CommitHistoryReader for GitHistoryReader {
    async fn log(&self, repo: &str, f: &HistoryFilterDto, limit: u32) -> AppResult<Vec<LogEntry>> {
        self.log_page(repo, f, 0, limit).await
    }

    async fn log_page(
        &self,
        repo: &str,
        f: &HistoryFilterDto,
        skip: u32,
        limit: u32,
    ) -> AppResult<Vec<LogEntry>> {
        let args = log_args(f, skip, limit)?;
        let out = self
            .git
            .run_raw(Some(repo), &args, &GitOptions::default())
            .await;
        if out.code != 0 && out.interrupted.is_none() && is_empty_repo_error(&out.stderr) {
            // Rama sin commits (huérfana o repositorio nuevo): el resto de ramas, si las hay.
            // Con un hash o unas ramas concretas no hay otra cosa que enseñar.
            let Some(tags) = args.iter().position(|a| a == "--tags") else {
                return Ok(Vec::new());
            };
            let mut args = args;
            args.remove(tags + 1);
            let out = self.git.exec(repo, &args).await?;
            return Ok(parse_log(&out));
        }
        Ok(parse_log(&check(out, &[0])?))
    }

    async fn rev_list(&self, repo: &str, range: &str) -> AppResult<Vec<String>> {
        let valid = range.split("..").all(|r| {
            GitRevision::parse(r, "vc.invalid-ref", format!("Referencia no válida: {r}")).is_ok()
        });
        if !valid {
            return Ok(Vec::new());
        }
        let out = self
            .git
            .try_exec(repo, &git_args!["rev-list", range, "--"])
            .await;
        Ok(out
            .map(|o| lines(&o).map(str::to_string).collect())
            .unwrap_or_default())
    }

    async fn commit_detail(&self, repo: &str, hash: &str) -> AppResult<CommitDetailDto> {
        self.commit_detail_at(repo, hash, None).await
    }

    async fn commit_detail_at(
        &self,
        repo: &str,
        hash: &str,
        parent: Option<&str>,
    ) -> AppResult<CommitDetailDto> {
        let h = GitRevision::parse(
            hash,
            "vc.invalid-ref",
            format!("Referencia no válida: {hash}"),
        )?;
        let meta = self
            .git
            .exec(
                repo,
                &git_args![
                    "show",
                    "-s",
                    format!("--format={DETAIL_FORMAT}"),
                    h.value(),
                    "--"
                ],
            )
            .await?;
        let p: Vec<&str> = meta.split('\x1f').collect();
        let f = |i: usize| p.get(i).copied().unwrap_or_default().to_string();
        let (ns_args, num_args) = if let Some(parent) = parent {
            // #94: merge contra el padre elegido por el usuario.
            let base = GitRevision::parse(
                parent,
                "vc.invalid-ref",
                format!("Referencia no válida: {parent}"),
            )?;
            (
                git_args![
                    "diff",
                    "--name-status",
                    "-z",
                    "-M",
                    base.value(),
                    h.value(),
                    "--"
                ],
                git_args![
                    "diff",
                    "--numstat",
                    "-z",
                    "-M",
                    base.value(),
                    h.value(),
                    "--"
                ],
            )
        } else {
            // en merges, cambios respecto al primer padre (lo que la rama integró)
            let base = git_args![
                "diff-tree",
                "--no-commit-id",
                "-r",
                "-M",
                "--root",
                "-z",
                "--diff-merges=first-parent"
            ];
            let with = |flag: &str| {
                let mut a = base.clone();
                a.extend(git_args![flag, h.value()]);
                a
            };
            (with("--name-status"), with("--numstat"))
        };
        let (ns, num) = tokio::join!(
            self.git.exec(repo, &ns_args),
            self.git.exec(repo, &num_args)
        );
        Ok(CommitDetailDto {
            hash: f(0),
            parents: f(1)
                .split(' ')
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect(),
            author_name: f(2),
            author_email: f(3),
            author_date: f(4),
            committer_name: f(5),
            committer_date: f(6),
            summary: f(7),
            body: f(8).trim().to_string(),
            files: parse_commit_files(&ns?, &num?),
        })
    }

    async fn commit_file_diff(&self, repo: &str, hash: &str, path: &str) -> AppResult<String> {
        self.commit_file_diff_at(repo, hash, path, None).await
    }

    async fn commit_file_diff_at(
        &self,
        repo: &str,
        hash: &str,
        path: &str,
        parent: Option<&str>,
    ) -> AppResult<String> {
        let h = GitRevision::parse(
            hash,
            "vc.invalid-ref",
            format!("Referencia no válida: {hash}"),
        )?;
        if let Some(parent) = parent {
            let base = GitRevision::parse(
                parent,
                "vc.invalid-ref",
                format!("Referencia no válida: {parent}"),
            )?;
            return self
                .file_diff(
                    repo,
                    &git_args!["diff", "-M", base.value(), h.value()],
                    path,
                )
                .await;
        }
        self.file_diff(
            repo,
            &git_args![
                "show",
                "--format=",
                "-M",
                "--root",
                "--diff-merges=first-parent",
                h.value()
            ],
            path,
        )
        .await
    }

    async fn authors(&self, repo: &str) -> AppResult<Vec<AuthorDto>> {
        // `shortlog` agrupa dentro de git: una línea por autor en vez de una por commit.
        let grouped = self
            .git
            .try_exec(
                repo,
                &git_args!["shortlog", "-s", "-n", "--all", "--group=format:%an%x1f%ae"],
            )
            .await;
        let out = match grouped {
            Some(out) => out,
            // git < 2.39 no admite `--group=format`.
            None => self
                .git
                .try_exec(repo, &git_args!["log", "--all", "--format=%an%x1f%ae"])
                .await
                .unwrap_or_default(),
        };
        let mut list: Vec<AuthorDto> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for line in lines(&out) {
            let (commits, author) = parse_author_count(line);
            let (name, email) = author.split_once('\x1f').unwrap_or((author, ""));
            let key = email.to_lowercase();
            let i = *index.entry(key).or_insert_with(|| {
                list.push(AuthorDto {
                    name: name.into(),
                    email: email.into(),
                    commits: 0,
                });
                list.len() - 1
            });
            list[i].commits += commits;
        }
        list.sort_by_key(|a| std::cmp::Reverse(a.commits));
        Ok(list)
    }

    async fn commit_dates(
        &self,
        repo: &str,
        author: Option<&str>,
        since: &str,
    ) -> AppResult<Vec<CommitDate>> {
        let mut args = git_args![
            "log",
            "--all",
            format!("--since={since}T00:00:00"),
            "--format=%ad%x1f%an%x1f%ae",
            "--date=format-local:%Y-%m-%d",
        ];
        if let Some(a) = author.filter(|a| !a.is_empty()) {
            args.extend(git_args![format!("--author={a}"), "--regexp-ignore-case"]);
        }
        let out = self.git.try_exec(repo, &args).await.unwrap_or_default();
        Ok(lines(&out)
            .map(|l| {
                let p: Vec<&str> = l.split('\x1f').collect();
                let f = |i: usize| p.get(i).copied().unwrap_or_default().to_string();
                CommitDate {
                    date: f(0),
                    author_name: f(1),
                    author_email: f(2),
                }
            })
            .collect())
    }

    async fn remote_names(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self
            .git
            .try_exec(repo, &git_args!["remote"])
            .await
            .unwrap_or_default();
        Ok(lines(&out).map(str::to_string).collect())
    }
}

/// F-11: formato de una página de `git log --follow` para [`parse_file_history`].
const FILE_HISTORY_FORMAT: &str = "%x1e%H%x1f%an%x1f%ae%x1f%aI%x1f%s";

#[async_trait]
impl FileHistoryReader for GitHistoryReader {
    async fn file_history(
        &self,
        repo: &str,
        path: &str,
        limit: u32,
    ) -> AppResult<Vec<FileHistoryEntry>> {
        let args = git_args![
            "log",
            "--follow",
            format!("--format={FILE_HISTORY_FORMAT}"),
            format!("--max-count={limit}"),
            "--name-status",
            "--",
            path
        ];
        let out = self
            .git
            .run_raw(Some(repo), &args, &GitOptions::default())
            .await;
        if out.code != 0 && out.interrupted.is_none() && is_empty_repo_error(&out.stderr) {
            return Ok(Vec::new());
        }
        Ok(parse_file_history(&check(out, &[0])?))
    }

    async fn blame(&self, repo: &str, path: &str) -> AppResult<BlameReport> {
        // `--line-porcelain` repite los metadatos en cada línea; el parser los agrupa.
        let out = self
            .git
            .run_raw(
                Some(repo),
                &git_args!["blame", "--line-porcelain", "--", path],
                &GitOptions::default(),
            )
            .await;
        if out.code != 0 && out.interrupted.is_none() {
            let stderr = out.stderr.to_lowercase();
            if stderr.contains("binary") {
                return Ok(BlameReport {
                    binary: true,
                    ..Default::default()
                });
            }
            if stderr.contains("no such path")
                || stderr.contains("no such file")
                || stderr.contains("is untracked")
            {
                return Err(DomainError::new(
                    "blame.untracked",
                    "El archivo no está versionado. Blame solo funciona con archivos que ya tienen commits.",
                ));
            }
        }
        Ok(parse_blame_porcelain(&check(out, &[0])?))
    }
}

// ───────────────────────────── Árbol de trabajo ─────────────────────────────

#[derive(Clone)]
pub struct GitWorkingTree {
    git: GitRunner,
}

impl GitWorkingTree {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    /// Operación en curso según los ficheros de control del directorio `.git`.
    async fn operation(&self, repo: &str) -> Option<RepoOperation> {
        let git_dir = absolute_git_dir(&self.git, repo).await?;
        // Un rebase interactivo de Arka usa una secuencia de cherry-picks; el estado propio
        // manda para que el banner lo muestre como rebase y no como cherry-pick (F-06/F-07.1).
        if tokio::fs::try_exists(git_dir.join(super::integration::REBASE_STATE_FILE))
            .await
            .unwrap_or(false)
        {
            return Some(RepoOperation::Rebase);
        }
        detect_operation_in(&git_dir).await
    }
}

/// Directorio `.git` absoluto del repositorio, si existe.
pub(crate) async fn absolute_git_dir(git: &GitRunner, repo: &str) -> Option<PathBuf> {
    let out = git
        .try_exec(repo, &git_args!["rev-parse", "--absolute-git-dir"])
        .await?;
    let p = PathBuf::from(out.trim());
    (!p.as_os_str().is_empty()).then_some(p)
}

/// Operación en curso a partir de los marcadores de git dentro de `.git`.
pub(crate) async fn detect_operation_in(git_dir: &Path) -> Option<RepoOperation> {
    let exists = |name: &str| {
        let p = git_dir.join(name);
        async move { tokio::fs::try_exists(p).await.unwrap_or(false) }
    };
    if exists("rebase-apply/applying").await {
        // F-36: `git am` usa `rebase-apply` y deja el marcador `applying`.
        Some(RepoOperation::Am)
    } else if exists("rebase-merge").await || exists("rebase-apply").await {
        Some(RepoOperation::Rebase)
    } else if exists("MERGE_HEAD").await {
        Some(RepoOperation::Merge)
    } else if exists("CHERRY_PICK_HEAD").await {
        Some(RepoOperation::CherryPick)
    } else if exists("REVERT_HEAD").await {
        Some(RepoOperation::Revert)
    } else {
        None
    }
}

/// Operación en curso del repositorio (marcadores de git + estado de rebase de Arka).
pub(crate) async fn detect_operation(git: &GitRunner, repo: &str) -> Option<RepoOperation> {
    let git_dir = absolute_git_dir(git, repo).await?;
    if tokio::fs::try_exists(git_dir.join(super::integration::REBASE_STATE_FILE))
        .await
        .unwrap_or(false)
    {
        return Some(RepoOperation::Rebase);
    }
    detect_operation_in(&git_dir).await
}

#[async_trait]
impl WorkingTreeReader for GitWorkingTree {
    async fn status(&self, repo: &str) -> AppResult<RepoStatus> {
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "status",
                    "--porcelain=v2",
                    "-z",
                    "--branch",
                    "--untracked-files=all"
                ],
            )
            .await?;
        let mut status = parse_status_v2(&out);
        status.operation = self.operation(repo).await;
        Ok(status)
    }

    async fn diff(&self, repo: &str, path: &str, staged: bool) -> AppResult<String> {
        let mut args = git_args!["diff", "-M"];
        if staged {
            args.push("--cached".into());
        }
        args.extend(git_args!["--", path]);
        let out = self.git.exec(repo, &args).await?;
        if !out.is_empty() || staged {
            return Ok(out);
        }
        // Un archivo seguido sin cambios no es un archivo nuevo: `git diff` devuelve vacío.
        if self
            .git
            .try_exec(repo, &git_args!["ls-files", "--error-unmatch", "--", path])
            .await
            .is_some()
        {
            return Ok(out);
        }
        // archivo nuevo sin seguimiento: diff contra /dev/null (git sale con 1 cuando hay diferencias)
        let opts = GitOptions {
            ok_codes: Some(vec![0, 1]),
            ..Default::default()
        };
        self.git
            .exec_with(
                Some(repo),
                &git_args!["diff", "--no-index", "--", "/dev/null", path],
                &opts,
            )
            .await
    }

    async fn staged_diff(&self, repo: &str) -> AppResult<String> {
        self.git
            .exec(repo, &git_args!["diff", "--cached", "-M"])
            .await
    }

    async fn unstaged_diff(&self, repo: &str) -> AppResult<String> {
        self.git.exec(repo, &git_args!["diff", "-M"]).await
    }
}

#[async_trait]
impl WorkingTreeWriter for GitWorkingTree {
    // A1 (#412): las rutas del usuario son literales (`--literal-pathspecs`); `--` no desactiva
    // la magia de pathspec y `*.log` o `t*` afectarían a otros archivos.
    async fn stage(&self, repo: &str, paths: &[String]) -> AppResult<()> {
        let mut args = git_args!["--literal-pathspecs", "add", "-A", "--"];
        args.extend(paths.iter().cloned());
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn unstage(&self, repo: &str, paths: &[String]) -> AppResult<()> {
        let has_head = self
            .git
            .try_exec(repo, &git_args!["rev-parse", "--verify", "HEAD"])
            .await
            .is_some();
        let mut args = if has_head {
            git_args!["--literal-pathspecs", "reset", "-q", "HEAD", "--"]
        } else {
            git_args!["--literal-pathspecs", "rm", "--cached", "-r", "-q", "--"]
        };
        args.extend(paths.iter().cloned());
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn discard(&self, repo: &str, paths: &[String]) -> AppResult<()> {
        if let Some(p) = paths.iter().find(|p| resolve_inside(repo, p).is_none()) {
            return Err(outside(p));
        }
        let mut args = git_args!["--literal-pathspecs", "ls-files", "-z", "--"];
        args.extend(paths.iter().cloned());
        let listed = self.git.exec(repo, &args).await?;
        let tracked: Vec<&str> = listed.split('\0').filter(|x| !x.is_empty()).collect();
        let is_tracked = |p: &str| {
            let dir = format!("{}/", p.trim_end_matches('/'));
            tracked.iter().any(|t| *t == p || t.starts_with(&dir))
        };
        let (tracked_paths, untracked_paths): (Vec<String>, Vec<String>) =
            paths.iter().cloned().partition(|p| is_tracked(p));
        if !tracked_paths.is_empty() {
            let mut a = git_args!["--literal-pathspecs", "checkout", "--"];
            a.extend(tracked_paths);
            self.git.exec(repo, &a).await?;
        }
        if !untracked_paths.is_empty() {
            let mut a = git_args!["--literal-pathspecs", "clean", "-f", "-d", "-q", "--"];
            a.extend(untracked_paths.iter().cloned());
            self.git.exec(repo, &a).await?;
            // `git clean -f -d` salta sin avisar los repositorios y worktrees anidados (borrarlos
            // exige `-ff` y es irreversible): se dejan donde están y se avisa en vez de fingir éxito.
            let mut a = git_args![
                "--literal-pathspecs",
                "ls-files",
                "-z",
                "--others",
                "--exclude-standard",
                "--directory",
                "--no-empty-directory",
                "--"
            ];
            a.extend(untracked_paths);
            let left = self.git.exec(repo, &a).await?;
            let left: Vec<&str> = left.split('\0').filter(|x| !x.is_empty()).collect();
            if !left.is_empty() {
                return Err(nested_repos_left(&left));
            }
        }
        Ok(())
    }

    async fn commit(
        &self,
        repo: &str,
        message: &str,
        amend: bool,
        no_verify: bool,
    ) -> AppResult<HashDto> {
        let mut args = git_args!["commit", "-F", "-"];
        if amend {
            args.push("--amend".into());
        }
        if no_verify {
            args.push("--no-verify".into());
        }
        let opts = GitOptions {
            input: Some(message.to_string()),
            ..Default::default()
        };
        self.git.exec_with(Some(repo), &args, &opts).await?;
        let hash = self
            .git
            .try_exec(repo, &git_args!["rev-parse", "HEAD"])
            .await
            .unwrap_or_default()
            .trim()
            .to_string();
        Ok(HashDto { hash })
    }

    async fn stash(
        &self,
        repo: &str,
        message: Option<&str>,
        include_untracked: bool,
    ) -> AppResult<()> {
        let mut args = git_args!["stash", "push"];
        if include_untracked {
            args.push("--include-untracked".into());
        }
        if let Some(m) = message.filter(|m| !m.trim().is_empty()) {
            args.push("-m".into());
            args.push(m.to_string());
        }
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn stash_pop(&self, repo: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["stash", "pop"])
            .await
            .map(drop)
    }
}

/// F-04.2/F-04.3: aplica el patch parcial construido por el dominio.
///
/// - Stage/Unstage usan `--cached` y solo tocan el índice.
/// - Discard aplica sobre el árbol de trabajo y no toca el índice.
#[async_trait]
impl PatchGateway for GitWorkingTree {
    async fn apply(&self, repo: &str, patch: &str, application: PatchApplication) -> AppResult<()> {
        let mut args = git_args!["apply", "--whitespace=nowarn"];
        if matches!(
            application,
            PatchApplication::Stage | PatchApplication::Unstage
        ) {
            args.push("--cached".into());
        }
        let opts = GitOptions {
            input: Some(patch.to_string()),
            ..Default::default()
        };
        self.git.exec_with(Some(repo), &args, &opts).await.map(drop)
    }
}

// ───────────────────────────── Stashes (F-09) ─────────────────────────────

#[derive(Clone)]
pub struct GitStashes {
    git: GitRunner,
}

impl GitStashes {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    fn reference(index: u32) -> String {
        format!("stash@{{{index}}}")
    }

    /// Archivos con conflictos tras aplicar un stash (status porcelain v2).
    async fn conflicts(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args!["status", "--porcelain=v2", "-z", "--untracked-files=no"],
            )
            .await?;
        Ok(parse_status_v2(&out)
            .files
            .into_iter()
            .filter(|f| {
                matches!(
                    (f.index, f.worktree),
                    (
                        arka_contract::FileState::Conflicted,
                        arka_contract::FileState::Conflicted
                    )
                )
            })
            .map(|f| f.path)
            .collect())
    }

    /// Ejecuta `stash apply`/`pop`: código 1 con conflictos no es un fallo fatal.
    async fn apply_or_pop(
        &self,
        repo: &str,
        verb: &str,
        index: u32,
    ) -> AppResult<OperationOutcome> {
        let reference = Self::reference(index);
        let args = git_args!["stash", verb, reference];
        let opts = GitOptions {
            ok_codes: Some(vec![0, 1]),
            ..Default::default()
        };
        let out = self.git.run_raw(Some(repo), &args, &opts).await;
        check(out.clone(), &[0, 1])?;
        let conflicts = self.conflicts(repo).await?;
        if out.code != 0 && conflicts.is_empty() {
            return Err(super::runner::map_git_error(&out.stderr, out.code));
        }
        let message = if conflicts.is_empty() {
            "Cambios aplicados desde el stash".to_string()
        } else {
            format!(
                "Stash aplicado con {} archivo(s) en conflicto: resuélvelos antes de continuar",
                conflicts.len()
            )
        };
        Ok(OperationOutcome {
            operation: None,
            in_progress: !conflicts.is_empty(),
            conflicted_files: conflicts,
            message,
        })
    }
}

#[async_trait]
impl StashReader for GitStashes {
    async fn list(&self, repo: &str) -> AppResult<Vec<StashEntry>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args!["stash", "list", format!("--format={STASH_LIST_FORMAT}")],
            )
            .await?;
        Ok(parse_stash_list(&out))
    }

    async fn diff(&self, repo: &str, index: u32) -> AppResult<String> {
        self.git
            .exec(
                repo,
                &git_args![
                    "stash",
                    "show",
                    "--patch",
                    "--no-color",
                    "--include-untracked",
                    Self::reference(index)
                ],
            )
            .await
    }
}

#[async_trait]
impl StashWriter for GitStashes {
    async fn apply(&self, repo: &str, index: u32) -> AppResult<OperationOutcome> {
        self.apply_or_pop(repo, "apply", index).await
    }

    async fn pop(&self, repo: &str, index: u32) -> AppResult<OperationOutcome> {
        self.apply_or_pop(repo, "pop", index).await
    }

    async fn discard(&self, repo: &str, index: u32) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["stash", "drop", Self::reference(index)])
            .await
            .map(drop)
    }
}

// ───────────────────────────── Tags (F-10) ─────────────────────────────

#[derive(Clone)]
pub struct GitTags {
    git: GitRunner,
}

impl GitTags {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    /// Remoto preferido (`origin`) o el primero configurado.
    async fn remote(&self, repo: &str) -> AppResult<String> {
        let out = self
            .git
            .try_exec(repo, &git_args!["remote"])
            .await
            .unwrap_or_default();
        let remotes: Vec<&str> = lines(&out).collect();
        remotes
            .iter()
            .find(|r| **r == "origin")
            .or_else(|| remotes.first())
            .map(|r| (*r).to_string())
            .ok_or_else(|| {
                DomainError::new(
                    "git.no-remote",
                    "No hay remoto configurado. Añade uno para publicar tags.",
                )
            })
    }
}

#[async_trait]
impl TagReader for GitTags {
    async fn published_names(&self, repo: &str) -> AppResult<Vec<String>> {
        let remote = self.remote(repo).await?;
        let opts = GitOptions {
            timeout: Some(Duration::from_secs(4)),
            ..Default::default()
        };
        let out = self
            .git
            .exec_with(
                Some(repo),
                &git_args!["ls-remote", "--tags", "--refs", "--", remote],
                &opts,
            )
            .await?;
        Ok(out
            .lines()
            .filter_map(|line| {
                line.split_once("\trefs/tags/")
                    .map(|(_, name)| name.to_owned())
            })
            .collect())
    }
    async fn list(&self, repo: &str) -> AppResult<Vec<TagEntry>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "for-each-ref",
                    format!("--format={TAG_LIST_FORMAT}"),
                    "refs/tags"
                ],
            )
            .await?;
        Ok(parse_tag_list(&out))
    }
}

#[async_trait]
impl TagWriter for GitTags {
    async fn create(
        &self,
        repo: &str,
        name: &str,
        target: &str,
        message: Option<&str>,
    ) -> AppResult<()> {
        let name = GitRevision::parse(
            name,
            "vc.invalid-ref",
            format!("Referencia no válida: {name}"),
        )?;
        let target = GitRevision::parse(
            target,
            "vc.invalid-ref",
            format!("Referencia no válida: {target}"),
        )?;
        let mut args = git_args!["tag"];
        if let Some(m) = message.filter(|m| !m.trim().is_empty()) {
            args.extend(git_args!["-a", name.value(), "-m", m, target.value()]);
        } else {
            // Con `tag.gpgSign` git lo convertiría en un tag firmado y abriría un editor.
            args.extend(git_args!["--no-sign", name.value(), target.value()]);
        }
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn delete(&self, repo: &str, name: &str, remote: bool) -> AppResult<()> {
        let name = GitRevision::parse(
            name,
            "vc.invalid-ref",
            format!("Referencia no válida: {name}"),
        )?;
        if remote {
            let remote = self.remote(repo).await?;
            self.git
                .exec(
                    repo,
                    &git_args![
                        "push",
                        "--progress",
                        remote,
                        format!(":refs/tags/{}", name.value())
                    ],
                )
                .await?;
        }
        self.git
            .exec(repo, &git_args!["tag", "-d", name.value()])
            .await
            .map(drop)
    }

    async fn push(
        &self,
        repo: &str,
        names: &[String],
        progress: Option<Progress>,
    ) -> AppResult<Vec<TagPushResult>> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let remote = self.remote(repo).await?;
        let mut args = git_args!["push", "--porcelain", "--progress", "--", remote];
        for name in names {
            let name = GitRevision::parse(
                name,
                "vc.invalid-ref",
                format!("Referencia no válida: {name}"),
            )?;
            args.push(format!("refs/tags/{0}:refs/tags/{0}", name.value()));
        }
        let out = self
            .git
            .run_raw(Some(repo), &args, &GitOptions::with_progress(progress))
            .await;
        if out.interrupted.is_some() {
            return check(out, &[0]).map(|_| Vec::new());
        }
        let mut statuses = HashMap::new();
        for line in out.stdout.lines() {
            let mut fields = line.splitn(3, '\t');
            if let (Some(flag), Some(refspec), Some(summary)) =
                (fields.next(), fields.next(), fields.next())
                && let Some((_, name)) = refspec.split_once(":refs/tags/")
            {
                statuses.insert(name, (flag != "!", summary));
            }
        }
        let fallback = out.stderr.lines().rfind(|l| !l.trim().is_empty());
        Ok(names
            .iter()
            .map(|name| {
                let status = statuses.get(name.as_str());
                TagPushResult {
                    name: name.clone(),
                    ok: status.is_some_and(|(ok, _)| *ok),
                    message: status.map(|(_, msg)| *msg).or(fallback).map(str::to_owned),
                }
            })
            .collect())
    }
}

// ───────────────────────────── Ramas ─────────────────────────────

#[derive(Clone)]
pub struct GitBranches {
    git: GitRunner,
}

impl GitBranches {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

/// `git remote -v` → remotos con URL de fetch y push, sin duplicados y en orden.
pub(crate) fn parse_remotes(out: &str) -> Vec<RemoteDto> {
    parse_remote_verbose(out)
        .into_iter()
        .map(|r| RemoteDto {
            name: r.name,
            fetch_url: r.fetch_url,
            push_url: r.push_url,
        })
        .collect()
}

#[async_trait]
impl BranchReader for GitBranches {
    async fn list(&self, repo: &str) -> AppResult<BranchesDto> {
        let remotes = parse_remotes(
            &self
                .git
                .try_exec(repo, &git_args!["remote", "-v"])
                .await
                .unwrap_or_default(),
        );
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "for-each-ref",
                    format!("--format={BRANCH_FORMAT}"),
                    "refs/heads",
                    "refs/remotes",
                    "refs/tags"
                ],
            )
            .await?;
        let names: Vec<String> = remotes.iter().map(|r| r.name.clone()).collect();
        let (local, remote, tags) = parse_refs(&out, &names);
        Ok(BranchesDto {
            local,
            remote,
            tags,
            remotes,
        })
    }
}

#[async_trait]
impl BranchWriter for GitBranches {
    async fn checkout(&self, repo: &str, reference: &str) -> AppResult<()> {
        let r = GitRevision::parse(
            reference,
            "vc.invalid-ref",
            format!("Referencia no válida: {reference}"),
        )?;
        // si es una rama remota sin local, crea la local que la sigue
        let is_remote = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "show-ref",
                    "--verify",
                    format!("refs/remotes/{}", r.value())
                ],
            )
            .await
            .is_some();
        let is_local = self
            .git
            .try_exec(
                repo,
                &git_args!["show-ref", "--verify", format!("refs/heads/{}", r.value())],
            )
            .await
            .is_some();
        let args = if is_remote && !is_local {
            git_args!["switch", "--track", r.value()]
        } else if is_local {
            git_args!["switch", r.value()]
        } else {
            git_args!["switch", "--detach", r.value()]
        };
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn create(&self, repo: &str, name: &str, from: &str, checkout: bool) -> AppResult<()> {
        let name = GitRevision::parse(
            name,
            "vc.invalid-ref",
            format!("Referencia no válida: {name}"),
        )?;
        let from = GitRevision::parse(
            from,
            "vc.invalid-ref",
            format!("Referencia no válida: {from}"),
        )?;
        let args = if checkout {
            git_args!["switch", "-c", name.value(), from.value()]
        } else {
            git_args!["branch", name.value(), from.value()]
        };
        self.git.exec(repo, &args).await.map(drop)
    }

    async fn delete(&self, repo: &str, name: &str, force: bool) -> AppResult<()> {
        let name = GitRevision::parse(
            name,
            "vc.invalid-ref",
            format!("Referencia no válida: {name}"),
        )?;
        self.git
            .exec(
                repo,
                &git_args!["branch", if force { "-D" } else { "-d" }, name.value()],
            )
            .await
            .map(drop)
    }
}

// ───────────────────────────── Remotos ─────────────────────────────

#[derive(Clone)]
pub struct GitRemotes {
    git: GitRunner,
}

impl GitRemotes {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    async fn current_branch(&self, repo: &str) -> AppResult<String> {
        let branch = self
            .git
            .exec(repo, &git_args!["branch", "--show-current"])
            .await?;
        let branch = branch.trim();
        if branch.is_empty() {
            return Err(DomainError::new(
                "git.detached-head",
                "HEAD está desacoplado; cambia a una rama antes de publicar.",
            ));
        }
        Ok(branch.to_string())
    }

    async fn remote_names(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self.git.exec(repo, &git_args!["remote"]).await?;
        Ok(lines(&out).map(str::to_string).collect())
    }

    /// Remoto explícito, el configurado como upstream o `origin` (o el primero).
    async fn resolve_remote(
        &self,
        repo: &str,
        branch: &str,
        explicit: Option<&str>,
    ) -> AppResult<String> {
        if let Some(r) = explicit {
            let r = GitRevision::parse(r, "vc.invalid-ref", format!("Referencia no válida: {r}"))?;
            return Ok(r.into_inner());
        }
        let upstream = self
            .git
            .try_exec(
                repo,
                &git_args!["config", "--get", format!("branch.{branch}.remote")],
            )
            .await
            .unwrap_or_default();
        let upstream = upstream.trim();
        if !upstream.is_empty() && upstream != "." {
            return Ok(upstream.to_string());
        }
        let names = self.remote_names(repo).await?;
        if names.iter().any(|r| r == "origin") {
            return Ok("origin".to_string());
        }
        names.into_iter().next().ok_or_else(|| {
            DomainError::new(
                "git.no-remote",
                "No hay remoto configurado. Añade uno desde la barra lateral.",
            )
        })
    }

    async fn remote_branch_hash(
        &self,
        repo: &str,
        remote: &str,
        branch: &str,
    ) -> AppResult<Option<String>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "ls-remote",
                    "--heads",
                    remote,
                    format!("refs/heads/{branch}")
                ],
            )
            .await?;
        Ok(out
            .lines()
            .find_map(|l| l.split_whitespace().next().map(str::to_string))
            .filter(|h| !h.is_empty()))
    }

    async fn lost_commits(
        &self,
        repo: &str,
        local_hash: &str,
        remote: &str,
        branch: &str,
        remote_hash: &str,
    ) -> Vec<LostCommit> {
        // `ls-remote` puede devolver un commit que aún no está en el clon; en ese caso
        // usamos la referencia de seguimiento (puede estar algo desactualizada).
        let tracking = format!("refs/remotes/{remote}/{branch}");
        let has_remote_object = self
            .git
            .try_exec(
                repo,
                &git_args!["cat-file", "-e", format!("{remote_hash}^{{commit}}")],
            )
            .await
            .is_some();
        let range_end = if has_remote_object {
            remote_hash
        } else if self
            .git
            .try_exec(repo, &git_args!["show-ref", "--verify", &tracking])
            .await
            .is_some()
        {
            tracking.as_str()
        } else {
            return Vec::new();
        };
        let out = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "log",
                    "--max-count=50",
                    "--format=%H%x1f%h%x1f%s%x1f%an%x1f%aI",
                    format!("{local_hash}..{range_end}")
                ],
            )
            .await
            .unwrap_or_default();
        out.lines()
            .filter_map(|line| {
                let fields: Vec<&str> = line.split('\u{1f}').collect();
                (fields.len() >= 5).then(|| LostCommit {
                    hash: fields[0].to_string(),
                    short_hash: fields[1].to_string(),
                    summary: fields[2].to_string(),
                    author_name: fields[3].to_string(),
                    date: fields[4].to_string(),
                })
            })
            .collect()
    }
}

fn force_push_args(remote: &str, branch: &str, expected: Option<&str>) -> Vec<String> {
    let lease = match expected.filter(|h| !h.is_empty()) {
        Some(hash) => format!("--force-with-lease=refs/heads/{branch}:{hash}"),
        None => format!("--force-with-lease=refs/heads/{branch}"),
    };
    git_args!["push", "--progress", lease, remote, branch]
}

#[async_trait]
impl RemoteReader for GitRemotes {
    async fn list(&self, repo: &str) -> AppResult<Vec<RemoteDto>> {
        let out = self.git.exec(repo, &git_args!["remote", "-v"]).await?;
        Ok(parse_remotes(&out))
    }

    async fn force_push_preview(
        &self,
        repo: &str,
        remote: Option<&str>,
        branch: Option<&str>,
    ) -> AppResult<ForcePushPreview> {
        if let Some(r) = remote {
            GitRevision::parse(r, "vc.invalid-ref", format!("Referencia no válida: {r}"))?;
        }
        if let Some(b) = branch {
            GitRevision::parse(b, "vc.invalid-ref", format!("Referencia no válida: {b}"))?;
        }
        let branch = match branch {
            Some(b) => b.to_string(),
            None => self.current_branch(repo).await?,
        };
        let remote = self.resolve_remote(repo, &branch, remote).await?;
        let local_hash = self
            .git
            .exec(repo, &git_args!["rev-parse", "HEAD"])
            .await?
            .trim()
            .to_string();
        let remote_hash = self.remote_branch_hash(repo, &remote, &branch).await?;
        let fast_forward = match remote_hash.as_deref() {
            None => true,
            Some(hash) => {
                let out = self
                    .git
                    .run_raw(
                        Some(repo),
                        &git_args!["merge-base", "--is-ancestor", hash, &local_hash],
                        &GitOptions::default(),
                    )
                    .await;
                out.code == 0
            }
        };
        let lost_commits = match remote_hash.as_deref() {
            Some(hash) if !fast_forward => {
                self.lost_commits(repo, &local_hash, &remote, &branch, hash)
                    .await
            }
            _ => Vec::new(),
        };
        Ok(ForcePushPreview {
            remote: remote.clone(),
            branch: branch.clone(),
            remote_ref: format!("refs/heads/{branch}"),
            local_hash,
            remote_hash,
            fast_forward,
            lost_commits,
        })
    }
}

#[async_trait]
impl RemoteWriter for GitRemotes {
    async fn add(
        &self,
        repo: &str,
        name: &str,
        url: &str,
        push_url: Option<&str>,
    ) -> AppResult<()> {
        let name = GitRevision::parse(
            name,
            "vc.invalid-ref",
            format!("Referencia no válida: {name}"),
        )?;
        self.git
            .exec(repo, &git_args!["remote", "add", name.value(), url])
            .await?;
        if let Some(push) = push_url.filter(|p| *p != url) {
            self.git
                .exec(
                    repo,
                    &git_args!["remote", "set-url", "--push", name.value(), push],
                )
                .await?;
        }
        Ok(())
    }

    async fn rename(&self, repo: &str, from: &str, to: &str) -> AppResult<()> {
        let from = GitRevision::parse(
            from,
            "vc.invalid-ref",
            format!("Referencia no válida: {from}"),
        )?;
        let to = GitRevision::parse(to, "vc.invalid-ref", format!("Referencia no válida: {to}"))?;
        self.git
            .exec(
                repo,
                &git_args!["remote", "rename", from.value(), to.value()],
            )
            .await
            .map(drop)
    }

    async fn set_url(
        &self,
        repo: &str,
        name: &str,
        fetch_url: &str,
        push_url: Option<&str>,
    ) -> AppResult<()> {
        let name = GitRevision::parse(
            name,
            "vc.invalid-ref",
            format!("Referencia no válida: {name}"),
        )?;
        self.git
            .exec(
                repo,
                &git_args!["remote", "set-url", name.value(), fetch_url],
            )
            .await?;
        self.git
            .exec(
                repo,
                &git_args![
                    "remote",
                    "set-url",
                    "--push",
                    name.value(),
                    push_url.unwrap_or(fetch_url)
                ],
            )
            .await
            .map(drop)
    }

    async fn remove(&self, repo: &str, name: &str) -> AppResult<()> {
        let name = GitRevision::parse(
            name,
            "vc.invalid-ref",
            format!("Referencia no válida: {name}"),
        )?;
        self.git
            .exec(repo, &git_args!["remote", "remove", name.value()])
            .await
            .map(drop)
    }

    async fn force_push(
        &self,
        repo: &str,
        remote: &str,
        branch: &str,
        expected_remote: Option<&str>,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<()> {
        let remote = GitRevision::parse(
            remote,
            "vc.invalid-ref",
            format!("Referencia no válida: {remote}"),
        )?;
        let branch = GitRevision::parse(
            branch,
            "vc.invalid-ref",
            format!("Referencia no válida: {branch}"),
        )?;
        let args = force_push_args(remote.value(), branch.value(), expected_remote);
        self.git
            .exec_with(
                Some(repo),
                &args,
                &GitOptions {
                    progress,
                    cancel,
                    ..Default::default()
                },
            )
            .await
            .map(drop)
    }
    async fn fetch(
        &self,
        repo: &str,
        unattended: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        self.git
            .exec_with(
                Some(repo),
                &fetch_args(),
                &fetch_options(unattended, progress),
            )
            .await
            .map(drop)
    }

    async fn pull(
        &self,
        repo: &str,
        rebase: bool,
        ff_only: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        let mode = if rebase {
            "--rebase"
        } else if ff_only {
            "--ff-only"
        } else {
            "--no-rebase"
        };
        let args = git_args!["pull", mode, "--progress"];
        self.git
            .exec_with(Some(repo), &args, &GitOptions::with_progress(progress))
            .await
            .map(drop)
    }

    async fn push(
        &self,
        repo: &str,
        set_upstream: bool,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        let mut args = git_args!["push", "--progress"];
        if set_upstream {
            let branch = self
                .git
                .try_exec(repo, &git_args!["branch", "--show-current"])
                .await
                .unwrap_or_default();
            let branch = branch.trim();
            let remotes_out = self
                .git
                .try_exec(repo, &git_args!["remote"])
                .await
                .unwrap_or_default();
            let remotes: Vec<&str> = lines(&remotes_out).collect();
            let target = if remotes.contains(&"origin") {
                Some("origin")
            } else {
                remotes.first().copied()
            };
            match target {
                Some(t) if !branch.is_empty() => {
                    args.extend(git_args!["--set-upstream", t, branch])
                }
                _ => {
                    return Err(DomainError::new(
                        "git.no-remote",
                        "No hay remoto configurado para publicar la rama",
                    ));
                }
            }
        }
        self.git
            .exec_with(Some(repo), &args, &GitOptions::with_progress(progress))
            .await
            .map(drop)
    }
}

// ───────────────────────────── Texto para la IA ─────────────────────────────

/// Límite de caracteres al leer un archivo para el contexto de la IA.
/// F-08.1: un fetch automático colgado (red caída, host que no responde) no debe quedarse vivo.
pub const UNATTENDED_FETCH_TIMEOUT: Duration = Duration::from_secs(120);

/// F-08: fetch de todos los remotos, podando las ramas remotas borradas.
pub fn fetch_args() -> Vec<String> {
    git_args!["fetch", "--all", "--prune", "--progress"]
}

/// F-08/F-08.1: el fetch manual puede dejar que el gestor de credenciales abra su ventana; el
/// automático nunca pide nada (ni terminal, ni askpass, ni GCM) y falla en silencio. Las
/// credenciales de las cuentas conectadas (F-23.2) las sigue inyectando `GitRunner`.
pub fn fetch_options(unattended: bool, progress: Option<Progress>) -> GitOptions {
    let mut opts = GitOptions::with_progress(progress);
    if unattended {
        opts.env = [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GCM_INTERACTIVE", "never"),
            ("GIT_ASKPASS", ""),
            ("SSH_ASKPASS_REQUIRE", "never"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        opts.timeout = Some(UNATTENDED_FETCH_TIMEOUT);
    }
    opts
}

const MAX_FILE_CHARS: usize = 100_000;

#[derive(Clone)]
pub struct GitRepoTextSource {
    git: GitRunner,
}

impl GitRepoTextSource {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

#[async_trait]
impl RepoTextSource for GitRepoTextSource {
    async fn staged_diff(&self, repo: &str) -> AppResult<String> {
        self.git
            .exec(repo, &git_args!["diff", "--cached", "-M"])
            .await
    }

    async fn unstaged_diff(&self, repo: &str) -> AppResult<String> {
        self.git.exec(repo, &git_args!["diff", "-M"]).await
    }

    async fn working_tree_status(&self, repo: &str) -> AppResult<String> {
        self.git
            .exec(
                repo,
                &git_args![
                    "status",
                    "--porcelain=v1",
                    "--branch",
                    "--untracked-files=normal"
                ],
            )
            .await
    }

    async fn commit_patch(&self, repo: &str, hash: &str) -> AppResult<String> {
        let h = GitRevision::parse(
            hash,
            "vc.invalid-ref",
            format!("Referencia no válida: {hash}"),
        )?;
        self.git
            .exec(
                repo,
                &git_args!["show", "-M", "--stat", "--patch", h.value(), "--"],
            )
            .await
    }

    async fn commit_context(&self, repo: &str, hash: &str) -> AppResult<CommitContext> {
        let h = GitRevision::parse(
            hash,
            "vc.invalid-ref",
            format!("Referencia no válida: {hash}"),
        )?;
        let meta = self
            .git
            .exec(
                repo,
                &git_args![
                    "show",
                    "-s",
                    "--format=%an%x1f%ad%x1f%s%x1f%b",
                    h.value(),
                    "--"
                ],
            )
            .await?;
        let mut parts = meta.split('\x1f');
        let author = parts.next().unwrap_or_default().trim().to_string();
        let date = parts.next().unwrap_or_default().trim().to_string();
        let summary = parts.next().unwrap_or_default().trim().to_string();
        let body = parts.next().unwrap_or_default().trim().to_string();
        let files = self
            .git
            .exec(
                repo,
                &git_args![
                    "diff-tree",
                    "--no-commit-id",
                    "-r",
                    "-M",
                    "--root",
                    "--diff-merges=first-parent",
                    "--name-status",
                    h.value(),
                    "--"
                ],
            )
            .await?;
        Ok(CommitContext {
            summary,
            body,
            author,
            date,
            files: files
                .lines()
                .map(|l| l.trim().replace('\t', " "))
                .filter(|l| !l.is_empty())
                .collect(),
        })
    }

    async fn commits_between(&self, repo: &str, base: &str, head: &str) -> AppResult<Vec<String>> {
        let base = GitRevision::parse(
            base,
            "vc.invalid-ref",
            format!("Referencia no válida: {base}"),
        )?;
        let head = GitRevision::parse(
            head,
            "vc.invalid-ref",
            format!("Referencia no válida: {head}"),
        )?;
        let range = format!("{}..{}", base.value(), head.value());
        let out = self
            .git
            .exec(
                repo,
                &git_args!["log", "--no-merges", "--format=%h %s", &range, "--"],
            )
            .await?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect())
    }

    async fn file_content(&self, repo: &str, path: &str) -> AppResult<String> {
        let full = resolve_inside(repo, path).ok_or_else(|| outside(path))?;
        let bytes = tokio::fs::read(&full).await.map_err(|_| {
            DomainError::new("vc.file-not-found", format!("No se puede leer {path}"))
        })?;
        Ok(String::from_utf8_lossy(&bytes)
            .chars()
            .take(MAX_FILE_CHARS)
            .collect())
    }

    async fn branch_diff(&self, repo: &str, base: &str, head: &str) -> AppResult<String> {
        let base = GitRevision::parse(
            base,
            "vc.invalid-ref",
            format!("Referencia no válida: {base}"),
        )?;
        let head = GitRevision::parse(
            head,
            "vc.invalid-ref",
            format!("Referencia no válida: {head}"),
        )?;
        let range = format!("{}...{}", base.value(), head.value());
        self.git.exec(repo, &git_args!["diff", "-M", range]).await
    }

    async fn current_branch(&self, repo: &str) -> AppResult<String> {
        Ok(self
            .git
            .exec(repo, &git_args!["rev-parse", "--abbrev-ref", "HEAD"])
            .await?
            .trim()
            .to_string())
    }

    async fn recent_commits(&self, repo: &str) -> AppResult<String> {
        Ok(self
            .git
            .exec(repo, &git_args!["log", "-n", "30", "--pretty=format:%h %s"])
            .await?
            .trim()
            .to_string())
    }

    async fn conflicted_files(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args!["diff", "--name-only", "--diff-filter=U", "-z"],
            )
            .await?;
        // #415: con `-z` las rutas llegan tal cual (sin comillas ni recortes).
        Ok(out
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect())
    }

    async fn pull_request_text(&self, _repo: &str, _number: Option<u32>) -> AppResult<String> {
        Err(DomainError::new(
            "gh.unavailable",
            "GitHub no está conectado en este adaptador",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_08_1_el_fetch_es_de_todos_los_remotos_con_prune() {
        assert_eq!(fetch_args(), ["fetch", "--all", "--prune", "--progress"]);
    }

    #[test]
    fn f_08_1_el_fetch_automatico_nunca_pide_credenciales_y_tiene_limite() {
        let opts = fetch_options(true, None);
        let env: HashMap<_, _> = opts.env.iter().cloned().collect();
        assert_eq!(
            env.get("GIT_TERMINAL_PROMPT").map(String::as_str),
            Some("0")
        );
        assert_eq!(
            env.get("GCM_INTERACTIVE").map(String::as_str),
            Some("never")
        );
        // Un askpass vacío corta la cadena GIT_ASKPASS → core.askPass → SSH_ASKPASS de git.
        assert_eq!(env.get("GIT_ASKPASS").map(String::as_str), Some(""));
        assert_eq!(
            env.get("SSH_ASKPASS_REQUIRE").map(String::as_str),
            Some("never")
        );
        assert_eq!(opts.timeout, Some(UNATTENDED_FETCH_TIMEOUT));
        // Las credenciales de las cuentas conectadas no van aquí: las añade `GitRunner` a todo
        // comando de red, también a este.
        assert!(!env.keys().any(|k| k.starts_with("ARKA_FORGE_")));
    }

    #[test]
    fn f_08_el_fetch_manual_conserva_el_comportamiento_interactivo() {
        let opts = fetch_options(false, None);
        assert!(
            opts.env.is_empty(),
            "el gestor de credenciales puede abrir su ventana"
        );
        assert_eq!(opts.timeout, None);
    }

    #[test]
    fn git_revision_rechaza_opciones_vacios_espacios_y_rangos() {
        let parse =
            |r: &str| GitRevision::parse(r, "vc.invalid-ref", format!("Referencia no válida: {r}"));
        assert_eq!(parse("main").unwrap().value(), "main");
        assert_eq!(
            parse("origin/feature/x").unwrap().value(),
            "origin/feature/x"
        );
        for bad in ["", "-x", "--output=/tmp/x", "a b", "a..b", "a\nb", "a\0b"] {
            assert_eq!(parse(bad).unwrap_err().code, "vc.invalid-ref", "{bad}");
        }
    }

    #[test]
    fn resolve_inside_rechaza_rutas_fuera_del_repo() {
        let root = std::env::temp_dir().join("repo");
        let root = root.to_str().unwrap();
        assert!(resolve_inside(root, "a/b.txt").is_some());
        assert!(resolve_inside(root, "a/../b.txt").is_some());
        assert!(resolve_inside(root, "../fuera").is_none());
        assert!(resolve_inside(root, "a/../../fuera").is_none());
        assert!(resolve_inside(root, ".").is_none());
        let abs = std::env::temp_dir().join("otro");
        assert!(resolve_inside(root, abs.to_str().unwrap()).is_none());
        // `repo-hermano` comparte prefijo de texto pero no de componentes
        assert!(resolve_inside(root, "../repo-hermano/x").is_none());
    }

    #[test]
    fn remotos_sin_duplicados_y_con_urls_de_fetch_y_push() {
        let out = "origin\thttps://x/a.git (fetch)\norigin\tgit@x:a.git (push)\nup\tgit@y:b.git (fetch)\n";
        assert_eq!(
            parse_remotes(out),
            vec![
                RemoteDto {
                    name: "origin".into(),
                    fetch_url: "https://x/a.git".into(),
                    push_url: "git@x:a.git".into(),
                },
                RemoteDto {
                    name: "up".into(),
                    fetch_url: "git@y:b.git".into(),
                    push_url: "git@y:b.git".into(),
                },
            ]
        );
    }

    #[test]
    fn force_push_siempre_usa_lease_y_el_hash_esperado() {
        let args = force_push_args("origin", "main", Some("abc1234"));
        assert!(args.contains(&"--force-with-lease=refs/heads/main:abc1234".to_string()));
        assert!(!args.iter().any(|a| a == "--force" || a == "-f"));
        assert_eq!(
            &args[args.len() - 2..],
            ["origin".to_string(), "main".to_string()]
        );
        let args = force_push_args("origin", "main", None);
        assert!(args.contains(&"--force-with-lease=refs/heads/main".to_string()));
        assert!(!args.iter().any(|a| a == "--force" || a == "-f"));
    }

    #[test]
    fn log_pagina_usa_skip_solo_cuando_hace_falta() {
        let f = HistoryFilterDto::default();
        let first = log_args(&f, 0, 401).unwrap();
        assert!(first.contains(&"--max-count=401".into()));
        assert!(!first.iter().any(|a| a.starts_with("--skip=")));
        let next = log_args(&f, 401, 400).unwrap();
        assert!(next.contains(&"--skip=401".into()));
        assert!(next.contains(&"--max-count=400".into()));
        // El orden se mantiene: `--skip` va antes de las revisiones.
        let skip = next.iter().position(|a| a == "--skip=401").unwrap();
        let rev = next.iter().position(|a| a == "HEAD").unwrap();
        assert!(skip < rev);
        assert_eq!(next.last().map(String::as_str), Some("--"));
    }

    #[test]
    fn log_args_sigue_validando_las_refs() {
        let bad = HistoryFilterDto {
            branches: vec!["--all".into()],
            ..Default::default()
        };
        assert_eq!(log_args(&bad, 0, 10).unwrap_err().code, "vc.invalid-ref");
    }

    #[test]
    fn log_args_aplica_la_validacion_de_git_revision() {
        let range = HistoryFilterDto {
            branches: vec!["a..b".into()],
            ..Default::default()
        };
        assert_eq!(log_args(&range, 0, 10).unwrap_err().code, "vc.invalid-ref");
        let control = HistoryFilterDto {
            hash: Some("a\nb".into()),
            ..Default::default()
        };
        assert_eq!(
            log_args(&control, 0, 10).unwrap_err().code,
            "vc.invalid-ref"
        );
        let spaced = HistoryFilterDto {
            branches: vec![" main ".into()],
            ..Default::default()
        };
        let args = log_args(&spaced, 0, 10).unwrap();
        assert!(args.contains(&"main".to_string()));
    }

    #[test]
    fn detecta_repo_vacio_por_el_mensaje_de_git() {
        assert!(is_empty_repo_error(
            "fatal: ambiguous argument 'HEAD': unknown revision or path not in the working tree."
        ));
        assert!(is_empty_repo_error(
            "fatal: your current branch 'main' does not have any commits yet"
        ));
        assert!(!is_empty_repo_error("fatal: not a git repository"));
    }
}
