//! Puertos del contexto `ssh` (F-24, ADR-0010).

use arka_contract::{RemoteDirectoryDto, RemoteRepoStatusDto, SshProbeDto};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx, DocumentStore};
use crate::ssh::domain::keys::{ImportPlan, KeyName, NewSshKey, Passphrase, SshTestOutput};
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

// ───────────────────────────── F-32: claves SSH ─────────────────────────────

/// F-32.1: clave pública encontrada en la carpeta de claves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshKeyFile {
    /// Nombre sin `.pub`.
    pub name: String,
    pub public_path: String,
    /// Ruta de la privada si el archivo existe (nunca se lee).
    pub private_path: Option<String>,
    /// Primera línea de la `.pub` (algoritmo, blob y comentario).
    pub public_key: String,
}

/// F-32.1: `ssh-keygen -lf` interpretado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyFingerprint {
    pub bits: Option<u32>,
    pub fingerprint: String,
    pub comment: String,
    pub key_type: String,
}

/// F-32.1: huellas de `ssh-add -l` o por qué no hay agente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentKeys {
    Loaded(Vec<String>),
    Unavailable(String),
}

/// Claves del usuario a través de `ssh-keygen`, `ssh-add` y `ssh` (F-32).
#[async_trait]
pub trait SshKeyGateway: Send + Sync {
    /// Carpeta de claves (`~/.ssh`).
    fn directory(&self) -> String;
    /// Claves públicas (`*.pub`) ordenadas por nombre.
    async fn key_files(&self) -> AppResult<Vec<SshKeyFile>>;
    async fn fingerprint(&self, file: &SshKeyFile) -> AppResult<KeyFingerprint>;
    async fn agent_keys(&self) -> AgentKeys;
    /// Existe la privada o la `.pub` con ese nombre.
    async fn exists(&self, name: &KeyName) -> AppResult<bool>;
    /// `ssh-keygen` sin sobrescribir nada.
    async fn generate(&self, key: &NewSshKey) -> AppResult<()>;
    /// `ssh-add <privada>`; con passphrase, a través de `SSH_ASKPASS` (F-32.6).
    async fn add_to_agent(&self, name: &KeyName, passphrase: &Passphrase) -> AppResult<()>;
    /// F-32.7: copia la privada y su `.pub` a la carpeta de claves sin sobrescribir.
    async fn import(&self, plan: &ImportPlan) -> AppResult<()>;
    /// F-32.8: borra la privada y la `.pub` (y la saca del agente si puede).
    async fn delete(&self, name: &KeyName) -> AppResult<()>;
    /// `ssh -T git@<host>` (con `-i` si se indica clave).
    async fn test_connection(&self, host: &str, key: Option<&KeyName>) -> AppResult<SshTestOutput>;
}
