//! Adaptador de `identity`: lee y escribe `user.*` en la configuración de git.

use arka_contract::{IdentityProfileDto, SigningFormat};
use arka_core::identity::application::ports::{GitIdentity, IdentityConfig, IdentityConfigGateway};
use arka_core::shared::AppResult;
use async_trait::async_trait;

use super::runner::GitRunner;
use crate::git_args;

#[derive(Clone)]
pub struct GitIdentityConfig {
    git: GitRunner,
}

impl GitIdentityConfig {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    async fn get(&self, repo: &str, scope: &str, key: &str) -> Option<String> {
        let v = self
            .git
            .try_exec(repo, &git_args!["config", scope, "--get", key])
            .await?;
        let v = v.trim();
        (!v.is_empty()).then(|| v.to_string())
    }
}

#[async_trait]
impl IdentityConfigGateway for GitIdentityConfig {
    async fn read(&self, repo: &str) -> AppResult<IdentityConfig> {
        let (ln, le, gn, ge) = tokio::join!(
            self.get(repo, "--local", "user.name"),
            self.get(repo, "--local", "user.email"),
            self.get(repo, "--global", "user.name"),
            self.get(repo, "--global", "user.email"),
        );
        Ok(IdentityConfig {
            local: GitIdentity {
                user_name: ln,
                email: le,
            },
            global: GitIdentity {
                user_name: gn,
                email: ge,
            },
        })
    }

    async fn write_local(&self, repo: &str, p: &IdentityProfileDto) -> AppResult<()> {
        let signing_key = p.signing_key.as_deref().filter(|k| !k.is_empty());
        let mut sets: Vec<(&str, String)> = vec![
            ("user.name", p.user_name.clone()),
            ("user.email", p.email.clone()),
        ];
        if let Some(key) = signing_key {
            let format = if p.signing_format == Some(SigningFormat::Ssh) {
                "ssh"
            } else {
                "openpgp"
            };
            sets.push(("user.signingkey", key.to_string()));
            sets.push(("gpg.format", format.to_string()));
        }
        let sign = p.sign_by_default && signing_key.is_some();
        sets.push(("commit.gpgsign", sign.to_string()));
        for (k, v) in sets {
            self.git
                .exec(repo, &git_args!["config", "--local", k, v])
                .await?;
        }
        if signing_key.is_none() {
            // puede no existir: git sale con 5 y se ignora
            let _ = self
                .git
                .try_exec(
                    repo,
                    &git_args!["config", "--local", "--unset", "user.signingkey"],
                )
                .await;
        }
        Ok(())
    }

    async fn remote_urls(&self, repo: &str) -> AppResult<Vec<String>> {
        let out = self
            .git
            .try_exec(repo, &git_args!["remote", "-v"])
            .await
            .unwrap_or_default();
        let mut urls: Vec<String> = Vec::new();
        for url in out.lines().filter_map(|l| l.split_whitespace().nth(1)) {
            if !urls.iter().any(|u| u == url) {
                urls.push(url.to_string());
            }
        }
        Ok(urls)
    }

    fn home_dir(&self) -> Option<String> {
        std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .ok()
            .filter(|h| !h.trim().is_empty())
    }
}
