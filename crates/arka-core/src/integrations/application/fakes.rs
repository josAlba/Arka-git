//! Doble de `ForgeApi` para los tests del núcleo.

use std::sync::Mutex;

use async_trait::async_trait;

use super::ports::{ForgeApi, ForgeAuth};
use crate::github::domain::repository::RemoteRepository;
use crate::integrations::domain::ForgeUser;
use crate::shared::{AppResult, DomainError};

pub struct FakeForgeApi {
    user: Option<ForgeUser>,
    verify_calls: Mutex<u32>,
    last_token: Mutex<Option<String>>,
}

fn repo(owner: &str, name: &str) -> RemoteRepository {
    RemoteRepository {
        name: name.into(),
        name_with_owner: format!("{owner}/{name}"),
        owner: owner.into(),
        description: None,
        url: format!("https://github.com/{owner}/{name}"),
        clone_url: format!("https://github.com/{owner}/{name}.git"),
        is_private: false,
        updated_at: String::new(),
        language: None,
    }
}

impl FakeForgeApi {
    pub fn with_user(login: &str) -> Self {
        Self {
            user: Some(ForgeUser {
                login: login.into(),
                name: None,
                avatar_url: None,
            }),
            verify_calls: Mutex::new(0),
            last_token: Mutex::new(None),
        }
    }

    pub fn rejecting() -> Self {
        Self {
            user: None,
            verify_calls: Mutex::new(0),
            last_token: Mutex::new(None),
        }
    }

    pub fn verify_calls(&self) -> u32 {
        *self.verify_calls.lock().unwrap()
    }

    pub fn last_token(&self) -> Option<String> {
        self.last_token.lock().unwrap().clone()
    }
}

#[async_trait]
impl ForgeApi for FakeForgeApi {
    async fn verify(&self, auth: ForgeAuth<'_>) -> AppResult<ForgeUser> {
        *self.verify_calls.lock().unwrap() += 1;
        *self.last_token.lock().unwrap() = Some(auth.token.into());
        self.user
            .clone()
            .ok_or_else(|| DomainError::new("forge.unauthorized", "token rechazado"))
    }

    async fn own_repositories(
        &self,
        auth: ForgeAuth<'_>,
        _query: &str,
    ) -> AppResult<Vec<RemoteRepository>> {
        *self.last_token.lock().unwrap() = Some(auth.token.into());
        Ok(vec![repo("ana", "api"), repo("ana", "web")])
    }

    async fn search_public(
        &self,
        _auth: ForgeAuth<'_>,
        _query: &str,
    ) -> AppResult<Vec<RemoteRepository>> {
        Ok(vec![
            repo("ana", "api"),
            repo("rust-lang", "api-guidelines"),
        ])
    }
}
