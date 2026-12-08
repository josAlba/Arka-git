//! F-26: submódulos y Git LFS sobre la CLI de git (solo estado y acciones; LFS no se reimplementa).

use std::path::Path;

use arka_contract::LfsFileDto;
use arka_core::shared::{AppResult, Progress};
use arka_core::version_control::application::ports::{LfsGateway, SubmoduleGateway};
use arka_core::version_control::domain::{SubmoduleConfig, SubmoduleLine, SubmoduleSnapshot};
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
            _ => {}
        }
    }
    out.retain(|c| !c.path.is_empty());
    out
}

/// Interpreta `git lfs ls-files`: `<oid> <*|-> <ruta>` (`*` = descargado, `-` = solo puntero).
pub fn parse_lfs_ls_files(stdout: &str) -> Vec<LfsFileDto> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let oid = parts.next()?.trim();
            let marker = parts.next()?;
            let path = parts.next()?.trim();
            if oid.is_empty() || path.is_empty() {
                return None;
            }
            Some(LfsFileDto {
                path: path.to_string(),
                oid: oid.to_string(),
                downloaded: marker == "*",
            })
        })
        .collect()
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
        Ok(SubmoduleSnapshot {
            current: parse_submodule_status(&current),
            cached: parse_submodule_status(&cached),
            config: parse_gitmodules(&config),
            changes: parse_status_v2(&status).submodules,
        })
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
        let out = self.git.exec(repo, &git_args!["lfs", "ls-files"]).await?;
        Ok(parse_lfs_ls_files(&out))
    }

    async fn pull(&self, repo: &str, progress: Option<Progress>) -> AppResult<()> {
        self.git
            .exec_with(
                Some(repo),
                &git_args!["lfs", "pull"],
                &GitOptions::with_progress(progress),
            )
            .await
            .map(drop)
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
    }

    #[test]
    fn f_26_la_ruta_va_tras_doble_guion() {
        assert_eq!(
            path_args(git_args!["submodule", "sync"], Some("vendor/lib")),
            git_args!["submodule", "sync", "--", "vendor/lib"]
        );
    }
}
