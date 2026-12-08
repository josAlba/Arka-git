//! Dobles del contexto `ssh` para los tests del núcleo.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use arka_contract::{RemoteDirectoryDto, RemoteEntryDto, RemoteRepoStatusDto, SshProbeDto};
use async_trait::async_trait;

use super::ports::{RemoteCloneRequest, RemoteScan, SshGateway, SshIdGenerator};
use crate::shared::{AppResult, Ctx, DomainError};
use crate::ssh::domain::{RemotePath, SshConnection};

#[derive(Default)]
pub struct SeqSshIds(AtomicU32);

impl SshIdGenerator for SeqSshIds {
    fn next_id(&self) -> String {
        format!("ssh{}", self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

/// Gateway falso: responde con datos fijos y recuerda cada llamada (`operación destino ruta`).
#[derive(Default)]
pub struct FakeSshGateway {
    pub failure: Option<DomainError>,
    pub scan: RemoteScan,
    pub calls: Mutex<Vec<String>>,
    pub clones: Mutex<Vec<RemoteCloneRequest>>,
}

impl FakeSshGateway {
    pub fn failing(code: &str) -> Self {
        Self {
            failure: Some(DomainError::new(code, "fallo simulado")),
            ..Self::default()
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, op: &str, c: &SshConnection, path: &str) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{op} {} {path}", c.destination()));
        match &self.failure {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl SshGateway for FakeSshGateway {
    async fn probe(&self, c: &SshConnection) -> AppResult<SshProbeDto> {
        self.record("probe", c, "")?;
        Ok(SshProbeDto {
            os: "Linux".into(),
            git_version: Some("git version 2.43.0".into()),
            home: "/home/ana".into(),
        })
    }

    async fn list_directory(
        &self,
        c: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteDirectoryDto> {
        self.record("ls", c, path.as_str())?;
        Ok(RemoteDirectoryDto {
            path: "/home/ana".into(),
            parent: Some("/home".into()),
            entries: vec![RemoteEntryDto {
                name: "src".into(),
                path: "/home/ana/src".into(),
                is_repository: false,
                hidden: false,
            }],
        })
    }

    async fn find_repositories(
        &self,
        c: &SshConnection,
        root: &RemotePath,
        depth: u8,
        limit: usize,
    ) -> AppResult<RemoteScan> {
        self.record("find", c, &format!("{} {depth} {limit}", root.as_str()))?;
        Ok(self.scan.clone())
    }

    async fn clone_repository(
        &self,
        c: &SshConnection,
        request: &RemoteCloneRequest,
        ctx: &Ctx,
    ) -> AppResult<()> {
        self.record("clone", c, request.destination.as_str())?;
        ctx.emit("Receiving objects: 100% (3/3), done.");
        self.clones.lock().unwrap().push(request.clone());
        Ok(())
    }

    async fn repository_status(
        &self,
        c: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteRepoStatusDto> {
        self.record("status", c, path.as_str())?;
        Ok(RemoteRepoStatusDto {
            branch: Some("main".into()),
            dirty_count: 2,
            ahead: 1,
            behind: 0,
        })
    }
}
