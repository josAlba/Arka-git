//! Sonda de entorno: versiones de `git` y `gh` instaladas.

use std::time::Duration;

use crate::git::GitRunner;
use crate::process::{self, RunOptions};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolVersions {
    pub git: Option<String>,
    pub gh: Option<String>,
}

#[derive(Clone)]
pub struct EnvironmentProbe {
    git: GitRunner,
    gh_path: String,
}

impl EnvironmentProbe {
    /// Usa la misma ruta de git que el resto de adaptadores (Ajustes) y `gh` del `PATH`.
    pub fn new(git: GitRunner) -> Self {
        Self {
            git,
            gh_path: "gh".into(),
        }
    }

    pub fn with_gh_path(mut self, gh: impl Into<String>) -> Self {
        self.gh_path = gh.into();
        self
    }

    pub async fn versions(&self) -> ToolVersions {
        let git_path = crate::binary::resolve_program(&self.git.git_path());
        let gh_path = crate::binary::resolve_program(&self.gh_path);
        let (git, gh) = tokio::join!(version(&git_path), version(&gh_path));
        ToolVersions {
            git: git.map(|g| parse_git_version(&g)),
            gh: gh.and_then(|g| parse_gh_version(&g)),
        }
    }
}

async fn version(program: &str) -> Option<String> {
    let opts = RunOptions {
        timeout: Some(Duration::from_secs(10)),
        ..Default::default()
    };
    let out = process::run(program, &["--version".to_string()], opts).await;
    (out.code == 0).then_some(out.stdout)
}

/// `git version 2.54.0 (Apple Git-157)` → `2.54.0 (Apple Git-157)`
pub fn parse_git_version(stdout: &str) -> String {
    let s = stdout.trim();
    s.strip_prefix("git version ").unwrap_or(s).to_string()
}

/// `gh version 2.60.1 (2024-10-24)\nhttps://…` → `2.60.1 (2024-10-24)`
pub fn parse_gh_version(stdout: &str) -> Option<String> {
    let first = stdout.lines().next()?.trim();
    Some(
        first
            .strip_prefix("gh version ")
            .unwrap_or(first)
            .trim()
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_versiones() {
        assert_eq!(
            parse_git_version("git version 2.54.0 (Apple Git-157)\n"),
            "2.54.0 (Apple Git-157)"
        );
        assert_eq!(
            parse_git_version("git version 2.47.1.windows.1\r\n"),
            "2.47.1.windows.1"
        );
        assert_eq!(
            parse_gh_version(
                "gh version 2.60.1 (2024-10-24)\nhttps://github.com/cli/cli/releases/tag/v2.60.1\n"
            )
            .as_deref(),
            Some("2.60.1 (2024-10-24)")
        );
    }

    #[tokio::test]
    async fn detecta_git_y_tolera_binarios_ausentes() {
        let v = EnvironmentProbe::new(GitRunner::new())
            .with_gh_path("arka-gh-inexistente")
            .versions()
            .await;
        assert!(
            v.git
                .is_some_and(|g| g.chars().next().is_some_and(|c| c.is_ascii_digit()))
        );
        assert_eq!(v.gh, None);
    }
}
