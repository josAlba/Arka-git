//! Dobles de prueba de `settings` (solo tests).

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;

use super::ports::GitConfigGateway;
use crate::settings::domain::git_config::{ConfigKey, ConfigLevel, ToolKind};
use crate::shared::{AppResult, DomainError};

/// Escritura registrada: ámbito, repositorio, clave y valor.
pub type SetCall = (ConfigLevel, Option<String>, String, String);

/// F-39: configuración de git en memoria. Registra escrituras y procesos lanzados.
#[derive(Default)]
pub struct FakeGitConfig {
    pub lists: Mutex<HashMap<&'static str, String>>,
    pub values: Mutex<HashMap<String, String>>,
    pub diff_help: Mutex<String>,
    pub merge_help: Mutex<String>,
    pub sets: Mutex<Vec<SetCall>>,
    pub unsets: Mutex<Vec<(ConfigLevel, Option<String>, String)>>,
    pub launched: Mutex<Vec<(String, Vec<String>)>>,
    /// Falla la lectura local (repositorio inexistente).
    pub local_error: Mutex<Option<DomainError>>,
}

impl FakeGitConfig {
    pub fn with_list(self, level: ConfigLevel, out: &str) -> Self {
        self.lists
            .lock()
            .unwrap()
            .insert(level.name(), out.to_string());
        self
    }

    pub fn with_value(self, key: &str, value: &str) -> Self {
        self.values
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
        self
    }

    pub fn with_help(self, kind: ToolKind, out: &str) -> Self {
        match kind {
            ToolKind::Diff => *self.diff_help.lock().unwrap() = out.to_string(),
            ToolKind::Merge => *self.merge_help.lock().unwrap() = out.to_string(),
        }
        self
    }
}

#[async_trait]
impl GitConfigGateway for FakeGitConfig {
    async fn list(&self, level: ConfigLevel, _repo: Option<&str>) -> AppResult<String> {
        if level == ConfigLevel::Local
            && let Some(e) = self.local_error.lock().unwrap().clone()
        {
            return Err(e);
        }
        Ok(self
            .lists
            .lock()
            .unwrap()
            .get(level.name())
            .cloned()
            .unwrap_or_default())
    }

    async fn set(
        &self,
        level: ConfigLevel,
        repo: Option<&str>,
        key: &ConfigKey,
        value: &str,
    ) -> AppResult<()> {
        self.sets.lock().unwrap().push((
            level,
            repo.map(str::to_string),
            key.as_str().to_string(),
            value.to_string(),
        ));
        Ok(())
    }

    async fn unset(
        &self,
        level: ConfigLevel,
        repo: Option<&str>,
        key: &ConfigKey,
    ) -> AppResult<()> {
        self.unsets.lock().unwrap().push((
            level,
            repo.map(str::to_string),
            key.as_str().to_string(),
        ));
        Ok(())
    }

    async fn get(&self, _repo: Option<&str>, key: &str) -> AppResult<Option<String>> {
        Ok(self.values.lock().unwrap().get(key).cloned())
    }

    async fn tool_help(&self, kind: ToolKind, _repo: Option<&str>) -> AppResult<String> {
        Ok(match kind {
            ToolKind::Diff => self.diff_help.lock().unwrap().clone(),
            ToolKind::Merge => self.merge_help.lock().unwrap().clone(),
        })
    }

    async fn parent_of(&self, _repo: &str, commit: &str) -> AppResult<String> {
        Ok(format!("{commit}^"))
    }

    async fn launch(&self, repo: &str, args: &[String]) -> AppResult<()> {
        self.launched
            .lock()
            .unwrap()
            .push((repo.to_string(), args.to_vec()));
        Ok(())
    }
}

/// F-42.8: autostart en memoria; registra cada cambio y puede fallar.
#[derive(Default)]
pub struct FakeAutostart {
    pub calls: Mutex<Vec<bool>>,
    pub error: Mutex<Option<DomainError>>,
}

#[async_trait]
impl super::ports::AutostartPort for FakeAutostart {
    async fn set_enabled(&self, enabled: bool) -> AppResult<()> {
        if let Some(e) = self.error.lock().unwrap().clone() {
            return Err(e);
        }
        self.calls.lock().unwrap().push(enabled);
        Ok(())
    }
}
