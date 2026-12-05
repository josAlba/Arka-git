//! Dobles in-memory de los puertos de `identity`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use arka_contract::IdentityProfileDto;
use async_trait::async_trait;

use super::ports::{GitIdentity, IdGenerator, IdentityConfig, IdentityConfigGateway};
use crate::shared::{AppResult, DomainError};

pub struct FakeGitIdentity {
    pub config: Mutex<IdentityConfig>,
    pub remotes: Vec<String>,
    pub read_error: Option<DomainError>,
    pub written: Mutex<Vec<IdentityProfileDto>>,
    pub global_written: Mutex<Vec<IdentityProfileDto>>,
    /// Home para expandir `~` en las reglas (F-20.3).
    pub home: Option<String>,
}

impl Default for FakeGitIdentity {
    fn default() -> Self {
        Self::new()
    }
}

fn identity_of(profile: &IdentityProfileDto) -> GitIdentity {
    GitIdentity {
        user_name: Some(profile.user_name.clone()),
        email: Some(profile.email.clone()),
        signing_key: profile.signing_key.clone(),
        signing_format: profile.signing_format,
        sign_by_default: profile.sign_by_default,
    }
}

impl FakeGitIdentity {
    /// Identidad global "Ana <ana@personal.com>" y nada en local.
    pub fn new() -> Self {
        let global = GitIdentity {
            user_name: Some("Ana".into()),
            email: Some("ana@personal.com".into()),
            ..Default::default()
        };
        Self::with(IdentityConfig {
            local: GitIdentity::default(),
            global,
        })
    }
    pub fn with(config: IdentityConfig) -> Self {
        Self {
            config: Mutex::new(config),
            remotes: vec![],
            read_error: None,
            written: Mutex::default(),
            global_written: Mutex::default(),
            home: None,
        }
    }
}

#[async_trait]
impl IdentityConfigGateway for FakeGitIdentity {
    async fn read(&self, _repo: &str) -> AppResult<IdentityConfig> {
        match &self.read_error {
            Some(e) => Err(e.clone()),
            None => Ok(self.config.lock().unwrap().clone()),
        }
    }
    async fn write_local(&self, _repo: &str, profile: &IdentityProfileDto) -> AppResult<()> {
        self.written.lock().unwrap().push(profile.clone());
        self.config.lock().unwrap().local = identity_of(profile);
        Ok(())
    }
    async fn write_global(&self, profile: &IdentityProfileDto) -> AppResult<()> {
        self.global_written.lock().unwrap().push(profile.clone());
        self.config.lock().unwrap().global = identity_of(profile);
        Ok(())
    }
    async fn remote_urls(&self, _repo: &str) -> AppResult<Vec<String>> {
        Ok(self.remotes.clone())
    }
    fn home_dir(&self) -> Option<String> {
        self.home.clone()
    }
}

/// Genera `p1`, `p2`…
#[derive(Default)]
pub struct SeqIds(AtomicU32);

impl IdGenerator for SeqIds {
    fn next_id(&self) -> String {
        format!("p{}", self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}
