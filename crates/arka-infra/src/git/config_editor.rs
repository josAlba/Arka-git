//! F-39: adaptador de la configuración de git y de las herramientas externas de diff/merge.
//!
//! Todo pasa por `git config` / `git difftool` / `git mergetool` con argumentos en array: nunca
//! se editan los `.gitconfig` a mano ni se usa un shell.

use arka_core::settings::application::GitConfigGateway;
use arka_core::settings::domain::git_config::{ConfigKey, ConfigLevel, ToolKind};
use arka_core::shared::AppResult;
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner};
use crate::git_args;

/// Directorio desde el que se lanza git cuando no hay repositorio (global/sistema).
fn neutral_cwd() -> String {
    std::env::temp_dir().to_string_lossy().into_owned()
}

#[derive(Clone)]
pub struct GitConfigCli {
    git: GitRunner,
}

impl GitConfigCli {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    fn cwd(repo: Option<&str>) -> String {
        repo.map(str::to_string).unwrap_or_else(neutral_cwd)
    }
}

#[async_trait]
impl GitConfigGateway for GitConfigCli {
    async fn list(&self, level: ConfigLevel, repo: Option<&str>) -> AppResult<String> {
        let cwd = Self::cwd(repo);
        let args = git_args!["config", level.flag(), "--list", "--show-origin", "-z"];
        // Sin archivo de configuración git sale con 1 (global/sistema) o 128 (sin repo local).
        let ok_codes = match level {
            ConfigLevel::Local => vec![0],
            ConfigLevel::Global | ConfigLevel::System => vec![0, 1],
        };
        let out = self
            .git
            .exec_with(
                Some(&cwd),
                &args,
                &GitOptions {
                    ok_codes: Some(ok_codes),
                    ..Default::default()
                },
            )
            .await;
        match out {
            Ok(out) => Ok(out),
            // Sin `~/.gitconfig` o `/etc/gitconfig` (git sale con 128): no hay entradas.
            Err(_) if level != ConfigLevel::Local => Ok(String::new()),
            Err(e) => Err(e),
        }
    }

    async fn set(
        &self,
        level: ConfigLevel,
        repo: Option<&str>,
        key: &ConfigKey,
        value: &str,
    ) -> AppResult<()> {
        self.git
            .exec(
                &Self::cwd(repo),
                &git_args!["config", level.flag(), key.as_str(), value],
            )
            .await
            .map(|_| ())
    }

    async fn unset(
        &self,
        level: ConfigLevel,
        repo: Option<&str>,
        key: &ConfigKey,
    ) -> AppResult<()> {
        // 5 = la clave ya no existe: el resultado es el mismo.
        self.git
            .exec_with(
                Some(&Self::cwd(repo)),
                &git_args!["config", level.flag(), "--unset-all", key.as_str()],
                &GitOptions {
                    ok_codes: Some(vec![0, 5]),
                    ..Default::default()
                },
            )
            .await
            .map(|_| ())
    }

    async fn get(&self, repo: Option<&str>, key: &str) -> AppResult<Option<String>> {
        let out = self
            .git
            .exec_with(
                Some(&Self::cwd(repo)),
                &git_args!["config", "--get", key],
                &GitOptions {
                    ok_codes: Some(vec![0, 1]),
                    ..Default::default()
                },
            )
            .await?;
        let value = out.trim_end_matches(['\n', '\r']);
        Ok((!value.is_empty()).then(|| value.to_string()))
    }

    async fn tool_help(&self, kind: ToolKind, repo: Option<&str>) -> AppResult<String> {
        let out = self
            .git
            .run_raw(
                Some(&Self::cwd(repo)),
                &git_args![kind.command(), "--tool-help"],
                &GitOptions::default(),
            )
            .await;
        // `--tool-help` escribe en stdout y sale con 0; algunas versiones antiguas usan stderr.
        Ok(if out.stdout.trim().is_empty() {
            out.stderr
        } else {
            out.stdout
        })
    }

    async fn parent_of(&self, repo: &str, commit: &str) -> AppResult<String> {
        let parent = format!("{commit}^");
        if let Some(out) = self
            .git
            .try_exec(repo, &git_args!["rev-parse", "--verify", "--quiet", parent])
            .await
            && !out.trim().is_empty()
        {
            return Ok(out.trim().to_string());
        }
        // Commit raíz: se compara con el árbol vacío (sirve para SHA-1 y SHA-256).
        let empty = self
            .git
            .exec_with(
                Some(repo),
                &git_args!["hash-object", "-t", "tree", "--stdin"],
                &GitOptions {
                    input: Some(String::new()),
                    ..Default::default()
                },
            )
            .await?;
        Ok(empty.trim().to_string())
    }

    async fn launch(&self, repo: &str, args: &[String]) -> AppResult<()> {
        self.git.spawn_detached(repo, args)
    }
}
