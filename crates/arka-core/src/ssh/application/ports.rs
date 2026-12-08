//! Puertos del contexto `ssh` (F-24, ADR-0010).

use arka_contract::{RemoteDirectoryDto, RemoteRepoStatusDto, SshProbeDto};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx, DocumentStore};
use crate::ssh::domain::{RemotePath, SshConnection, SshRepository};

/// Conexiones guardadas (JSON sin secretos).
pub type SshConnectionsStore = dyn DocumentStore<Vec<SshConnection>>;
/// Repositorios remotos añadidos a Repositorios.
pub type SshRepositoriesStore = dyn DocumentStore<Vec<SshRepository>>;

/// Identificadores de conexiones nuevas.
pub trait SshIdGenerator: Send + Sync {
    fn next_id(&self) -> String;
}

/// Resultado de buscar repositorios remotos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteScan {
    /// Rutas absolutas de los repositorios (la carpeta que contiene `.git`).
    pub repositories: Vec<String>,
    pub truncated: bool,
}

/// Clonado en el servidor (F-24.4), ya validado por el dominio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCloneRequest {
    pub url: String,
    pub destination: RemotePath,
    pub branch: Option<String>,
    pub depth: Option<u32>,
}

/// Operaciones en una máquina remota a través del cliente `ssh`.
#[async_trait]
pub trait SshGateway: Send + Sync {
    /// F-24.1: comprueba la conexión (sin preguntar nada) y describe el servidor.
    async fn probe(&self, connection: &SshConnection) -> AppResult<SshProbeDto>;
    /// F-24.2: subcarpetas de `path`.
    async fn list_directory(
        &self,
        connection: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteDirectoryDto>;
    /// F-24.3: carpetas con `.git` bajo `root` hasta `depth` niveles.
    async fn find_repositories(
        &self,
        connection: &SshConnection,
        root: &RemotePath,
        depth: u8,
        limit: usize,
    ) -> AppResult<RemoteScan>;
    /// F-24.4: `git clone` en el servidor; el progreso sale por `ctx`.
    async fn clone_repository(
        &self,
        connection: &SshConnection,
        request: &RemoteCloneRequest,
        ctx: &Ctx,
    ) -> AppResult<()>;
    /// F-24.5: rama y cambios del repositorio remoto.
    async fn repository_status(
        &self,
        connection: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteRepoStatusDto>;
}
