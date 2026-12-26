//! F-26: submódulos y Git LFS sobre la CLI de git (solo estado y acciones; LFS no se reimplementa).

use std::path::Path;

use arka_contract::{LfsFileDto, LfsFsckDto, LfsFsckIssueDto, SubmoduleCommitDto};
use arka_core::shared::{AppResult, DomainError, Progress};
use arka_core::version_control::application::ports::{
    LfsGateway, SubmoduleGateway, SubmoduleRange,
};
use arka_core::version_control::domain::{
    RepoFileSize, SubmoduleConfig, SubmoduleLine, SubmoduleRemovalStep, SubmoduleSnapshot,
    SubmoduleTracking, submodule_upstream,
};
use async_trait::async_trait;

use super::parsers::parse_status_v2;
use super::runner::{GitOptions, GitRunner};
use crate::git_args;

/// Interpreta `git submodule status [--cached] --recursive`:
/// `<prefijo><sha> <ruta>[ (<describe>)]`.
pub fn parse_submodule_status(stdout: &str) -> Vec<SubmoduleLine> {
    stdout
        .lines()
        .filter(|l| l.len() > 1)
        .filter_map(|line| {
            let prefix = line.chars().next()?;
            let rest = &line[prefix.len_utf8()..];
            let (commit, after) = rest.split_once(' ')?;
            // La descripción opcional va al final entre paréntesis.
            let path = match after.rfind(" (") {
                Some(i) if after.ends_with(')') => &after[..i],
                _ => after,
            };
            Some(SubmoduleLine {
                prefix,
                commit: commit.to_string(),
                path: path.to_string(),
            })
        })
        .collect()
}

/// Interpreta `git config -f .gitmodules --get-regexp ^submodule\.` (`submodule.<n>.<clave> <valor>`).
pub fn parse_gitmodules(stdout: &str) -> Vec<SubmoduleConfig> {
    let mut out: Vec<SubmoduleConfig> = Vec::new();
    for line in stdout.lines() {
        let Some((key, value)) = line.split_once(' ') else {
            continue;
        };
        let Some(rest) = key.strip_prefix("submodule.") else {
            continue;
        };
        let Some((name, field)) = rest.rsplit_once('.') else {
            continue;
        };
        let idx = match out.iter().position(|c| c.name == name) {
            Some(i) => i,
            None => {
                out.push(SubmoduleConfig {
                    name: name.to_string(),
                    ..Default::default()
                });
                out.len() - 1
            }
        };
        match field {
            "path" => out[idx].path = value.trim().to_string(),
            "url" => out[idx].url = Some(value.trim().to_string()),
            "branch" => out[idx].branch = Some(value.trim().to_string()),
            _ => {}
        }
    }
    out.retain(|c| !c.path.is_empty());
    out
}

/// F-26.9: tamaño legible de git-lfs (`12 B`, `1.5 KB`, `3.4 MiB`) en bytes.
pub fn parse_human_size(raw: &str) -> Option<u64> {
    let mut parts = raw.split_whitespace();
    let number: f64 = parts.next()?.parse().ok()?;
    let unit = parts.next().unwrap_or("B");
    if parts.next().is_some() || number < 0.0 {
        return None;
    }
    let factor: f64 = match unit {
        "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "PB" => 1e15,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((number * factor).round() as u64)
}

/// Interpreta `git lfs ls-files [-s]`: `<oid> <*|-> <ruta>[ (<tamaño>)]`
/// (`*` = descargado, `-` = solo puntero).
pub fn parse_lfs_ls_files(stdout: &str) -> Vec<LfsFileDto> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let oid = parts.next()?.trim();
            let marker = parts.next()?;
            let rest = parts.next()?.trim();
            // Con `-s` el tamaño va al final entre paréntesis.
            let (path, size) = match rest.rfind(" (") {
                Some(i) if rest.ends_with(')') => {
                    match parse_human_size(&rest[i + 2..rest.len() - 1]) {
                        Some(size) => (&rest[..i], Some(size)),
                        None => (rest, None),
                    }
                }
                _ => (rest, None),
            };
            if oid.is_empty() || path.is_empty() {
                return None;
            }
            Some(LfsFileDto {
                path: path.to_string(),
                oid: oid.to_string(),
                downloaded: marker == "*",
                size,
                cached: None,
            })
        })
        .collect()
}

/// F-26.12: `git lfs ls-files --json` (git-lfs ≥ 3.3). `None` si la salida no es ese JSON
/// (versión antigua): entonces se usa el formato de texto.
pub fn parse_lfs_ls_files_json(stdout: &str) -> Option<Vec<LfsFileDto>> {
    #[derive(serde::Deserialize)]
    struct Out {
        files: Option<Vec<Entry>>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        name: String,
        oid: String,
        #[serde(default)]
        size: Option<u64>,
        #[serde(default)]
        checkout: bool,
        #[serde(default)]
        downloaded: bool,
    }
    let out: Out = serde_json::from_str(stdout.trim()).ok()?;
    Some(
        out.files
            .unwrap_or_default()
            .into_iter()
            .filter(|e| !e.name.is_empty() && !e.oid.is_empty())
            .map(|e| LfsFileDto {
                path: e.name,
                oid: e.oid,
                downloaded: e.checkout,
                size: e.size,
                cached: Some(e.downloaded),
            })
            .collect(),
    )
}

/// F-26.14: como mucho se guarda esta salida de `git lfs fsck`.
const FSCK_OUTPUT_LIMIT: usize = 8_000;

/// F-26.14: interpreta `git lfs fsck`: cada problema es `<objects|pointer>: <tipo>: <detalle>`.
pub fn parse_lfs_fsck(output: &str, code: i32) -> LfsFsckDto {
    let issues: Vec<LfsFsckIssueDto> = output
        .lines()
        .filter_map(|line| {
            let (scope, rest) = line.trim().split_once(": ")?;
            if scope != "objects" && scope != "pointer" {
                return None;
            }
            let (kind, detail) = rest.split_once(": ")?;
            (!kind.contains(' ')).then(|| LfsFsckIssueDto {
                scope: scope.to_string(),
                kind: kind.to_string(),
                detail: detail.trim().to_string(),
            })
        })
        .collect();
    let mut text = output.trim().to_string();
    if text.len() > FSCK_OUTPUT_LIMIT {
        let mut end = FSCK_OUTPUT_LIMIT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    }
    LfsFsckDto {
        ok: code == 0 && issues.is_empty(),
        issues,
        output: text,
    }
}

/// F-26.14: LFS está activo en el repositorio si el filtro está configurado y el hook `pre-push`
/// llama a git-lfs (lo que deja `git lfs install`).
pub fn lfs_hooks_ready(filter_process: Option<&str>, pre_push: Option<&str>) -> bool {
    filter_process.is_some_and(|f| f.contains("git-lfs"))
        && pre_push.is_some_and(|h| h.contains("git lfs pre-push") || h.contains("git-lfs"))
}

/// F-26.13: argumentos de `git lfs pull|fetch [--include=<ruta>]` (la ruta ya validada).
pub fn lfs_transfer_args(action: &str, include: Option<&str>) -> Vec<String> {
    let mut args = git_args!["lfs", action];
    if let Some(path) = include {
        args.push(format!("--include={path}"));
    }
    args
}

/// F-26.10: interpreta `git ls-tree -r -l -z HEAD` (`<modo> <tipo> <oid> <tamaño>\t<ruta>`):
/// solo blobs (los gitlinks de submódulos no tienen tamaño).
pub fn parse_ls_tree_sizes(stdout: &str) -> Vec<RepoFileSize> {
    stdout
        .split('\0')
        .filter_map(|record| {
            let (meta, path) = record.split_once('\t')?;
            let fields: Vec<&str> = meta.split_whitespace().collect();
            let [_, kind, _, size] = fields.as_slice() else {
                return None;
            };
            if *kind != "blob" || path.is_empty() {
                return None;
            }
            Some(RepoFileSize {
                path: path.to_string(),
                size: size.parse().ok()?,
                tracked: true,
            })
        })
        .collect()
}

/// F-26.10: como mucho se miden estos archivos nuevos sin seguimiento.
const MAX_UNTRACKED_SIZES: usize = 20_000;

/// F-26.11: argumentos de `git lfs track|untrack -- <patrón>`.
pub fn lfs_pattern_args(action: &str, pattern: &str) -> Vec<String> {
    git_args!["lfs", action, "--", pattern]
}

/// F-26.3: `git rev-list --left-right --count HEAD...<upstream>` → `(ahead, behind)`.
pub fn parse_left_right(stdout: &str) -> Option<(u32, u32)> {
    let mut parts = stdout.split_whitespace();
    let ahead = parts.next()?.parse().ok()?;
    let behind = parts.next()?.parse().ok()?;
    Some((ahead, behind))
}

/// `%H␟%h␟%s` de los commits del rango de «Actualizar al remoto».
pub const RANGE_FORMAT: &str = "%H%x1f%h%x1f%s";

/// F-26.6: interpreta `git log --format=RANGE_FORMAT`.
pub fn parse_range_log(stdout: &str) -> Vec<SubmoduleCommitDto> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\u{1f}');
            let hash = parts.next()?.trim();
            if hash.is_empty() {
                return None;
            }
            Some(SubmoduleCommitDto {
                hash: hash.to_string(),
                short_hash: parts.next().unwrap_or_default().to_string(),
                summary: parts.next().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// Argumentos de git para un paso de la retirada (F-26.5). La ruta es literal: `lib[1]` no puede
/// llevarse por delante a `lib1`.
pub fn removal_args(step: SubmoduleRemovalStep, path: &str, name: &str) -> Vec<String> {
    match step {
        SubmoduleRemovalStep::Deinit => git_args![
            "--literal-pathspecs",
            "submodule",
            "deinit",
            "-f",
            "--",
            path
        ],
        SubmoduleRemovalStep::Remove => {
            git_args!["--literal-pathspecs", "rm", "-f", "-q", "--", path]
        }
        SubmoduleRemovalStep::RemoveCached => {
            git_args!["--literal-pathspecs", "rm", "--cached", "-q", "--", path]
        }
        SubmoduleRemovalStep::DropGitmodulesEntry => git_args![
            "config",
            "-f",
            ".gitmodules",
            "--remove-section",
            format!("submodule.{name}")
        ],
    }
}

fn path_args(base: Vec<String>, path: Option<&str>) -> Vec<String> {
    let mut args = base;
    if let Some(p) = path {
        args.push("--".into());
        args.push(p.to_string());
    }
    args
}

#[derive(Clone)]
pub struct GitSubmodules {
    git: GitRunner,
}

impl GitSubmodules {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

#[async_trait]
impl SubmoduleGateway for GitSubmodules {
    async fn snapshot(&self, repo: &str) -> AppResult<SubmoduleSnapshot> {
        let current = self
            .git
            .exec(repo, &git_args!["submodule", "status", "--recursive"])
            .await?;
        let cached = self
            .git
            .try_exec(
                repo,
                &git_args!["submodule", "status", "--cached", "--recursive"],
            )
            .await
            .unwrap_or_default();
        // Sin `.gitmodules`, `git config -f` falla: no hay configuración que mostrar.
        let config = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "config",
                    "-f",
                    ".gitmodules",
                    "--get-regexp",
                    r"^submodule\."
                ],
            )
            .await
            .unwrap_or_default();
        let status = self
            .git
            .try_exec(repo, &git_args!["status", "--porcelain=v2", "-z"])
            .await
            .unwrap_or_default();
        let current = parse_submodule_status(&current);
        let config = parse_gitmodules(&config);
        // F-26.3: ahead/behind de cada submódulo inicializado frente a su rama remota local.
        let mut tracking = Vec::new();
        for line in current.iter().filter(|l| l.prefix != '-') {
            let branch = config
                .iter()
                .find(|c| c.path == line.path)
                .and_then(|c| c.branch.as_deref());
            let dir = Path::new(repo).join(&line.path);
            let out = self
                .git
                .try_exec(
                    &dir.to_string_lossy(),
                    &git_args![
                        "rev-list",
                        "--left-right",
                        "--count",
                        format!("HEAD...{}", submodule_upstream(branch))
                    ],
                )
                .await;
            if let Some((ahead, behind)) = out.as_deref().and_then(parse_left_right) {
                tracking.push(SubmoduleTracking {
                    path: line.path.clone(),
                    ahead,
                    behind,
                });
            }
        }
        Ok(SubmoduleSnapshot {
            current,
            cached: parse_submodule_status(&cached),
            config,
            changes: parse_status_v2(&status).submodules,
            tracking,
        })
    }

    async fn path_exists(&self, repo: &str, path: &str) -> AppResult<bool> {
        if tokio::fs::symlink_metadata(Path::new(repo).join(path))
            .await
            .is_ok()
        {
            return Ok(true);
        }
        let out = self
            .git
            .exec(repo, &git_args!["ls-files", "-z", "--", path])
            .await?;
        Ok(!out.trim_matches('\0').is_empty())
    }

    async fn add(
        &self,
        repo: &str,
        url: &str,
        path: &str,
        branch: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        let mut args = git_args!["submodule", "add", "--progress"];
        if let Some(b) = branch {
            args.push("-b".into());
            args.push(b.to_string());
        }
        args.extend(git_args!["--", url, path]);
        self.git
            .exec_with(Some(repo), &args, &GitOptions::with_progress(progress))
            .await
            .map(drop)
    }

    async fn remove_step(
        &self,
        repo: &str,
        step: SubmoduleRemovalStep,
        path: &str,
        name: &str,
    ) -> AppResult<()> {
        self.git.exec(repo, &removal_args(step, path, name)).await?;
        if step == SubmoduleRemovalStep::DropGitmodulesEntry {
            // El cambio de `.gitmodules` queda preparado, igual que con `git rm`.
            self.git
                .exec(repo, &git_args!["add", "--", ".gitmodules"])
                .await?;
        }
        Ok(())
    }

    async fn remote_range(
        &self,
        repo: &str,
        path: &str,
        upstream: &str,
        limit: usize,
    ) -> AppResult<SubmoduleRange> {
        let dir = Path::new(repo).join(path).to_string_lossy().into_owned();
        let from = self
            .git
            .try_exec(&dir, &git_args!["rev-parse", "--verify", "--quiet", "HEAD"])
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let to = self
            .git
            .try_exec(
                &dir,
                &git_args![
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    format!("{upstream}^{{commit}}")
                ],
            )
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let Some(to) = to else {
            return Err(DomainError::new(
                "submodule.no-upstream",
                format!(
                    "El submódulo no tiene {upstream}. Haz fetch dentro del submódulo o configura su rama."
                ),
            ));
        };
        let log = self
            .git
            .exec(
                &dir,
                &git_args![
                    "log",
                    format!("--format={RANGE_FORMAT}"),
                    "-n",
                    (limit + 1).to_string(),
                    format!("HEAD..{to}"),
                    "--"
                ],
            )
            .await?;
        Ok(SubmoduleRange {
            from,
            to: Some(to),
            commits: parse_range_log(&log),
        })
    }

    async fn update_remote(
        &self,
        repo: &str,
        path: &str,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        self.git
            .exec_with(
                Some(repo),
                &git_args!["submodule", "update", "--remote", "--progress", "--", path],
                &GitOptions::with_progress(progress),
            )
            .await
            .map(drop)
    }

    async fn update(
        &self,
        repo: &str,
        path: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        let args = path_args(
            git_args!["submodule", "update", "--init", "--recursive", "--progress"],
            path,
        );
        self.git
            .exec_with(Some(repo), &args, &GitOptions::with_progress(progress))
            .await
            .map(drop)
    }

    async fn sync(&self, repo: &str, path: Option<&str>) -> AppResult<()> {
        let args = path_args(git_args!["submodule", "sync", "--recursive"], path);
        self.git.exec(repo, &args).await.map(drop)
    }
}

#[derive(Clone)]
pub struct GitLfs {
    git: GitRunner,
}

impl GitLfs {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

#[async_trait]
impl LfsGateway for GitLfs {
    async fn gitattributes(&self, repo: &str) -> AppResult<String> {
        Ok(
            tokio::fs::read_to_string(Path::new(repo).join(".gitattributes"))
                .await
                .unwrap_or_default(),
        )
    }

    async fn version(&self, repo: &str) -> Option<String> {
        self.git
            .try_exec(repo, &git_args!["lfs", "version"])
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    async fn files(&self, repo: &str) -> AppResult<Vec<LfsFileDto>> {
        // F-26.12: JSON si la versión lo admite; si no, texto con el OID completo y el tamaño.
        if let Some(files) = self
            .git
            .try_exec(repo, &git_args!["lfs", "ls-files", "--json"])
            .await
            .as_deref()
            .and_then(parse_lfs_ls_files_json)
        {
            return Ok(files);
        }
        let out = self
            .git
            .exec(repo, &git_args!["lfs", "ls-files", "--long", "--size"])
            .await?;
        Ok(parse_lfs_ls_files(&out))
    }

    async fn file_sizes(&self, repo: &str) -> AppResult<Vec<RepoFileSize>> {
        // Sin commits no hay árbol que medir: solo cuentan los archivos nuevos.
        let tree = self
            .git
            .try_exec(repo, &git_args!["ls-tree", "-r", "-l", "-z", "HEAD"])
            .await
            .unwrap_or_default();
        let mut out = parse_ls_tree_sizes(&tree);
        let untracked = self
            .git
            .exec(
                repo,
                &git_args!["ls-files", "-z", "--others", "--exclude-standard"],
            )
            .await?;
        for path in untracked
            .split('\0')
            .filter(|p| !p.is_empty())
            .take(MAX_UNTRACKED_SIZES)
        {
            if let Ok(meta) = tokio::fs::metadata(Path::new(repo).join(path)).await
                && meta.is_file()
            {
                out.push(RepoFileSize {
                    path: path.to_string(),
                    size: meta.len(),
                    tracked: false,
                });
            }
        }
        Ok(out)
    }

    async fn install(&self, repo: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["lfs", "install", "--local"])
            .await
            .map(drop)
    }

    async fn track(&self, repo: &str, pattern: &str) -> AppResult<()> {
        self.git
            .exec(repo, &lfs_pattern_args("track", pattern))
            .await
            .map(drop)
    }

    async fn untrack(&self, repo: &str, pattern: &str) -> AppResult<()> {
        self.git
            .exec(repo, &lfs_pattern_args("untrack", pattern))
            .await
            .map(drop)
    }

    async fn pull(
        &self,
        repo: &str,
        include: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        self.git
            .exec_with(
                Some(repo),
                &lfs_transfer_args("pull", include),
                &GitOptions::with_progress(progress),
            )
            .await
            .map(drop)
    }

    async fn fetch(
        &self,
        repo: &str,
        include: Option<&str>,
        progress: Option<Progress>,
    ) -> AppResult<()> {
        self.git
            .exec_with(
                Some(repo),
                &lfs_transfer_args("fetch", include),
                &GitOptions::with_progress(progress),
            )
            .await
            .map(drop)
    }

    async fn fsck(&self, repo: &str) -> AppResult<LfsFsckDto> {
        // `--dry-run`: informa sin mover los objetos dañados a `.git/lfs/bad`.
        let out = self
            .git
            .run_raw(
                Some(repo),
                &git_args!["lfs", "fsck", "--dry-run"],
                &GitOptions::default(),
            )
            .await;
        let text = format!("{}\n{}", out.stdout, out.stderr);
        let report = parse_lfs_fsck(&text, out.code);
        if out.interrupted.is_none() && (out.code == 0 || !report.issues.is_empty()) {
            return Ok(report);
        }
        super::runner::check(out, &[0]).map(|_| report)
    }

    async fn hooks_installed(&self, repo: &str) -> bool {
        let filter = self
            .git
            .try_exec(repo, &git_args!["config", "--get", "filter.lfs.process"])
            .await;
        let hook_path = self
            .git
            .try_exec(
                repo,
                &git_args!["rev-parse", "--git-path", "hooks/pre-push"],
            )
            .await
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        let pre_push = match hook_path {
            Some(p) => tokio::fs::read_to_string(Path::new(repo).join(p))
                .await
                .ok(),
            None => None,
        };
        lfs_hooks_ready(filter.as_deref(), pre_push.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_26_parsea_git_submodule_status() {
        let out = " 1111111111111111111111111111111111111111 vendor/lib (v1.2.0)\n\
                   -2222222222222222222222222222222222222222 docs/theme\n\
                   +3333333333333333333333333333333333333333 libs/con espacio (heads/main)\n\
                   U4444444444444444444444444444444444444444 conflicto\n";
        let lines = parse_submodule_status(out);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].prefix, ' ');
        assert_eq!(lines[0].path, "vendor/lib");
        assert_eq!(lines[1].prefix, '-');
        assert_eq!(lines[1].path, "docs/theme");
        assert_eq!(lines[2].prefix, '+');
        assert_eq!(lines[2].path, "libs/con espacio");
        assert_eq!(lines[3].prefix, 'U');
        assert!(parse_submodule_status("").is_empty());
    }

    #[test]
    fn f_26_parsea_gitmodules() {
        let out = "submodule.lib.path vendor/lib\n\
                   submodule.lib.url https://x/lib.git\n\
                   submodule.a.b.path docs/theme\n\
                   submodule.a.b.url git@x:theme.git\n\
                   submodule.huerfano.url https://x/h.git\n";
        let cfg = parse_gitmodules(out);
        assert_eq!(cfg.len(), 2);
        assert_eq!(cfg[0].name, "lib");
        assert_eq!(cfg[0].url.as_deref(), Some("https://x/lib.git"));
        assert_eq!(cfg[1].name, "a.b");
        assert_eq!(cfg[1].path, "docs/theme");
    }

    #[test]
    fn f_26_parsea_git_lfs_ls_files() {
        let out = "4d7a214614 * assets/logo.psd\n9e2f001ab3 - video/intro con espacio.mp4\n\n";
        let files = parse_lfs_ls_files(out);
        assert_eq!(files.len(), 2);
        assert!(files[0].downloaded);
        assert_eq!(files[1].path, "video/intro con espacio.mp4");
        assert!(!files[1].downloaded);
        assert_eq!(files[0].size, None);
    }

    #[test]
    fn f_26_9_parsea_el_tamano_de_git_lfs_ls_files_s() {
        let out = "4d7a214614 * assets/logo.psd (1.5 MB)\n\
                   9e2f001ab3 - video/intro (final).mp4 (12 B)\n\
                   aa11 * raro (sin tamaño)\n";
        let files = parse_lfs_ls_files(out);
        assert_eq!(files[0].path, "assets/logo.psd");
        assert_eq!(files[0].size, Some(1_500_000));
        assert_eq!(files[1].path, "video/intro (final).mp4");
        assert_eq!(files[1].size, Some(12));
        // Un paréntesis que no es un tamaño forma parte de la ruta.
        assert_eq!(files[2].path, "raro (sin tamaño)");
        assert_eq!(files[2].size, None);
        assert_eq!(parse_human_size("2 KiB"), Some(2048));
        assert_eq!(parse_human_size("3.4 GB"), Some(3_400_000_000));
        assert_eq!(parse_human_size("x MB"), None);
        assert_eq!(parse_human_size("1 parsec"), None);
    }

    #[test]
    fn f_26_12_parsea_ls_files_json_y_texto_largo() {
        let json = r#"{
 "files": [
  {"name": "assets/logo.psd", "size": 1500, "checkout": true, "downloaded": true,
   "oid_type": "sha256", "oid": "4d7a2146140000000000000000000000000000000000000000000000000000aa",
   "version": "https://git-lfs.github.com/spec/v1"},
  {"name": "video/intro con espacio.mp4", "size": 12, "checkout": false, "downloaded": true,
   "oid_type": "sha256", "oid": "9e2f", "version": "https://git-lfs.github.com/spec/v1"},
  {"name": "x.bin", "size": 1, "checkout": false, "downloaded": false, "oid": "aa"}
 ]
}"#;
        let files = parse_lfs_ls_files_json(json).unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].oid.len(), 64);
        assert!(files[0].downloaded);
        assert_eq!(files[0].size, Some(1500));
        assert_eq!(files[1].path, "video/intro con espacio.mp4");
        assert!(!files[1].downloaded);
        assert_eq!(files[1].cached, Some(true));
        assert_eq!(files[2].cached, Some(false));
        assert_eq!(parse_lfs_ls_files_json(r#"{"files": null}"#), Some(vec![]));
        // Versión antigua: no es JSON y se recurre al texto.
        assert_eq!(parse_lfs_ls_files_json("Error: unknown flag: --json"), None);
        let long =
            "4d7a2146140000000000000000000000000000000000000000000000000000aa * a.psd (1.5 KB)\n";
        let text = parse_lfs_ls_files(long);
        assert_eq!(text[0].oid.len(), 64);
        assert_eq!(text[0].cached, None);
    }

    #[test]
    fn f_26_14_parsea_fsck_y_detecta_hooks() {
        let ok = parse_lfs_fsck("Git LFS fsck OK\n", 0);
        assert!(ok.ok && ok.issues.is_empty());
        assert_eq!(ok.output, "Git LFS fsck OK");
        let bad = parse_lfs_fsck(
            "objects: corruptObject: a.bin (4d7a) is corrupt\n\
             pointer: nonCanonicalPointer: Pointer for 9e2f (blob 1234) was not canonical\n\
             otra línea: sin: formato\n",
            1,
        );
        assert!(!bad.ok);
        assert_eq!(bad.issues.len(), 2);
        assert_eq!(bad.issues[0].scope, "objects");
        assert_eq!(bad.issues[0].kind, "corruptObject");
        assert_eq!(bad.issues[0].detail, "a.bin (4d7a) is corrupt");
        assert_eq!(bad.issues[1].kind, "nonCanonicalPointer");
        let big = parse_lfs_fsck(&"é".repeat(10_000), 0);
        assert!(big.output.len() <= FSCK_OUTPUT_LIMIT + '…'.len_utf8());
        assert!(lfs_hooks_ready(
            Some("git-lfs filter-process"),
            Some("#!/bin/sh\ngit lfs pre-push \"$@\"\n")
        ));
        assert!(!lfs_hooks_ready(Some("git-lfs filter-process"), None));
        assert!(!lfs_hooks_ready(None, Some("git lfs pre-push")));
        assert!(!lfs_hooks_ready(
            Some("git-lfs filter-process"),
            Some("npm test")
        ));
        assert_eq!(
            lfs_transfer_args("pull", Some("a b.psd")),
            git_args!["lfs", "pull", "--include=a b.psd"]
        );
        assert_eq!(lfs_transfer_args("fetch", None), git_args!["lfs", "fetch"]);
    }

    #[test]
    fn f_26_10_parsea_los_tamanos_de_ls_tree() {
        let out = "100644 blob aaaa    1234\tassets/logo.psd\0\
                   160000 commit bbbb       -\tvendor/lib\0\
                   100755 blob cccc 9\truta con espacio.bin\0";
        let sizes = parse_ls_tree_sizes(out);
        assert_eq!(sizes.len(), 2);
        assert_eq!(sizes[0].path, "assets/logo.psd");
        assert_eq!(sizes[0].size, 1234);
        assert!(sizes[0].tracked);
        assert_eq!(sizes[1].path, "ruta con espacio.bin");
        assert!(parse_ls_tree_sizes("").is_empty());
        assert_eq!(
            lfs_pattern_args("track", "*.psd"),
            git_args!["lfs", "track", "--", "*.psd"]
        );
    }

    #[test]
    fn f_26_3_parsea_ahead_behind_rango_y_rama() {
        assert_eq!(parse_left_right("2\t5\n"), Some((2, 5)));
        assert_eq!(parse_left_right(""), None);
        assert_eq!(parse_left_right("x 1"), None);
        let log = "aaaa\u{1f}aaa\u{1f}feat: x\nbbbb\u{1f}bbb\u{1f}\n";
        let commits = parse_range_log(log);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].summary, "feat: x");
        assert_eq!(commits[1].short_hash, "bbb");
        let cfg = parse_gitmodules("submodule.lib.path vendor/lib\nsubmodule.lib.branch dev\n");
        assert_eq!(cfg[0].branch.as_deref(), Some("dev"));
        assert_eq!(
            removal_args(SubmoduleRemovalStep::RemoveCached, "vendor/lib", "lib"),
            git_args![
                "--literal-pathspecs",
                "rm",
                "--cached",
                "-q",
                "--",
                "vendor/lib"
            ]
        );
        assert_eq!(
            removal_args(
                SubmoduleRemovalStep::DropGitmodulesEntry,
                "vendor/lib",
                "lib"
            )
            .last(),
            Some(&"submodule.lib".to_string())
        );
    }

    #[test]
    fn f_26_la_ruta_va_tras_doble_guion() {
        assert_eq!(
            path_args(git_args!["submodule", "sync"], Some("vendor/lib")),
            git_args!["submodule", "sync", "--", "vendor/lib"]
        );
    }
}
