//! Doble de prueba de Engram.

use std::sync::Mutex;

use arka_contract::EngramObservationDto;
use async_trait::async_trait;

use crate::agent_memory::application::ports::{EngramGateway, EngramInstall};
use crate::shared::AppResult;

#[derive(Default)]
pub struct FakeEngram {
    pub install: Option<EngramInstall>,
    pub running: Mutex<Option<String>>,
    /// `carpeta → proyecto`.
    pub projects: Vec<(String, String)>,
    pub observations: Vec<EngramObservationDto>,
    /// Llamadas registradas: `recent:<proyecto>` / `search:<q>:<proyecto>` / `start`.
    pub calls: Mutex<Vec<String>>,
}

impl FakeEngram {
    pub fn installed(version: &str) -> Self {
        Self {
            install: Some(EngramInstall {
                path: "/usr/local/bin/engram".into(),
                version: Some(version.into()),
            }),
            ..Default::default()
        }
    }

    pub fn running(self, version: &str) -> Self {
        *self.running.lock().unwrap() = Some(version.into());
        self
    }

    fn log(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn filter(&self, project: Option<&str>, limit: u32) -> Vec<EngramObservationDto> {
        self.observations
            .iter()
            .filter(|o| project.is_none() || o.project.as_deref() == project)
            .take(limit as usize)
            .cloned()
            .collect()
    }
}

#[async_trait]
impl EngramGateway for FakeEngram {
    fn endpoint(&self) -> String {
        "http://127.0.0.1:7437".into()
    }
    async fn install(&self) -> Option<EngramInstall> {
        self.install.clone()
    }
    async fn health(&self) -> Option<String> {
        self.running.lock().unwrap().clone()
    }
    async fn project_for(&self, dir: &str) -> AppResult<Option<String>> {
        Ok(self
            .projects
            .iter()
            .find(|(d, _)| d == dir)
            .map(|(_, p)| p.clone()))
    }
    async fn recent(
        &self,
        project: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<EngramObservationDto>> {
        self.log(format!("recent:{}:{limit}", project.unwrap_or("*")));
        Ok(self.filter(project, limit))
    }
    async fn search(
        &self,
        query: &str,
        project: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<EngramObservationDto>> {
        self.log(format!("search:{query}:{}", project.unwrap_or("*")));
        Ok(self
            .filter(project, limit)
            .into_iter()
            .filter(|o| o.title.contains(query) || o.content.contains(query))
            .collect())
    }
    async fn start(&self) -> AppResult<()> {
        self.log("start".into());
        *self.running.lock().unwrap() = Some("started".into());
        Ok(())
    }
}
