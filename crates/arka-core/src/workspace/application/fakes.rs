//! Dobles in-memory de los puertos de `workspace`.

use std::collections::HashSet;
use std::sync::Mutex;

use arka_contract::{InspectDto, ProjectSnapshotDto};
use async_trait::async_trait;

use super::ports::{CloneRequest, InitRequest, RepositoryFactory, RepositoryInspector};
use crate::shared::{AppResult, Ctx, DomainError, fail};

#[derive(Default)]
pub struct FakeInspector {
    pub repos: HashSet<String>,
    pub snapshot: Option<ProjectSnapshotDto>,
}

#[async_trait]
impl RepositoryInspector for FakeInspector {
    async fn inspect(&self, path: &str) -> AppResult<InspectDto> {
        let is_repository = self.repos.contains(path);
        Ok(InspectDto {
            is_repository,
            root: is_repository.then(|| path.to_string()),
        })
    }
    async fn snapshot(&self, _path: &str) -> AppResult<ProjectSnapshotDto> {
        self.snapshot
            .clone()
            .ok_or_else(|| DomainError::new("x", "x"))
    }
}

#[derive(Default)]
pub struct FakeFactory {
    pub existing: HashSet<String>,
    pub failure: Option<DomainError>,
    pub calls: Mutex<Vec<String>>,
    pub inits: Mutex<Vec<InitRequest>>,
    pub clones: Mutex<Vec<CloneRequest>>,
}

impl FakeFactory {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn result(&self) -> AppResult<()> {
        match &self.failure {
            Some(e) => fail(&e.code, e.message.clone()),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl RepositoryFactory for FakeFactory {
    async fn init(&self, req: InitRequest) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("init:{}:{}", req.path, req.initial_branch));
        self.inits.lock().unwrap().push(req);
        self.result()
    }
    async fn clone_repo(&self, req: CloneRequest, ctx: &Ctx) -> AppResult<()> {
        ctx.emit("Receiving objects: 100%");
        self.calls
            .lock()
            .unwrap()
            .push(format!("clone:{}->{}", req.url, req.path));
        self.clones.lock().unwrap().push(req);
        self.result()
    }
    async fn path_exists(&self, path: &str) -> bool {
        self.existing.contains(path)
    }
    fn join_path(&self, parent: &str, child: &str) -> String {
        format!("{parent}/{child}")
    }
}
