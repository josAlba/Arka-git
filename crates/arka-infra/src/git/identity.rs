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

    async fn read_identity(&self, repo: &str, scope: &str) -> GitIdentity {
        let (user_name, email, signing_key, signing_format, sign_by_default) = tokio::join!(
            self.get(repo, scope, "user.name"),
            self.get(repo, scope, "user.email"),
            self.get(repo, scope, "user.signingkey"),
            self.get(repo, scope, "gpg.format"),
            self.get(repo, scope, "commit.gpgsign"),
        );
        let format = signing_key.as_ref().map(|_| {
            if signing_format.as_deref() == Some("ssh") {
                SigningFormat::Ssh
            } else {
                SigningFormat::Gpg
            }
        });
        GitIdentity {
            user_name,
            email,
            signing_key,
            signing_format: format,
            sign_by_default: sign_by_default.as_deref() == Some("true"),
        }
    }

    async fn write_identity(
        &self,
        repo: &str,
        scope: &str,
        p: &IdentityProfileDto,
    ) -> AppResult<()> {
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
                .exec(repo, &git_args!["config", scope, k, v])
                .await?;
        }
        if signing_key.is_none() {
            // puede no existir: git sale con 5 y se ignora
            let _ = self
                .git
                .try_exec(
                    repo,
                    &git_args!["config", scope, "--unset", "user.signingkey"],
                )
                .await;
        }
        Ok(())
    }
}

#[async_trait]
impl IdentityConfigGateway for GitIdentityConfig {
    async fn read(&self, repo: &str) -> AppResult<IdentityConfig> {
        let (local, global) = tokio::join!(
            self.read_identity(repo, "--local"),
            self.read_identity(repo, "--global"),
        );
        Ok(IdentityConfig { local, global })
    }

    async fn read_global(&self) -> AppResult<GitIdentity> {
        Ok(self.read_identity(".", "--global").await)
    }

    async fn write_local(&self, repo: &str, p: &IdentityProfileDto) -> AppResult<()> {
        self.write_identity(repo, "--local", p).await
    }

    async fn write_global(&self, p: &IdentityProfileDto) -> AppResult<()> {
        self.write_identity(".", "--global", p).await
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
