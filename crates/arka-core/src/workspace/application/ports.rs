//! Puertos de `workspace`.

use arka_contract::{InspectDto, LicenseKind, ProjectSnapshotDto, ScanFolderResultDto};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx};

/// F-19.2: id opaco para grupos persistidos (lo genera la infraestructura).
pub trait GroupIdGenerator: Send + Sync {
    fn next_id(&self) -> String;
}

/// F-19.6: recorre una carpeta buscando repositorios git (sin seguir enlaces simbólicos).
#[async_trait]
pub trait RepositoryScanner: Send + Sync {
    async fn scan(&self, root: &str, depth: u8) -> AppResult<ScanFolderResultDto>;
}

#[async_trait]
pub trait RepositoryInspector: Send + Sync {
    /// ¿Es un repositorio git? Devuelve la raíz normalizada al formato del sistema.
    async fn inspect(&self, path: &str) -> AppResult<InspectDto>;
    /// Estado resumido para la tarjeta de proyecto (F-19.1).
    async fn snapshot(&self, path: &str) -> AppResult<ProjectSnapshotDto>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitRequest {
    /// Ruta final del repositorio (carpeta padre + nombre).
    pub path: String,
    pub name: String,
    pub initial_branch: String,
    pub gitignore_template: Option<String>,
    pub license: Option<LicenseKind>,
    pub with_readme: bool,
    pub author_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloneRequest {
    pub url: String,
    /// Ruta final del clon.
    pub path: String,
    pub branch: Option<String>,
    pub depth: Option<u32>,
    /// F-40.1: clonado parcial.
    pub filter: Option<arka_contract::PartialCloneFilterDto>,
    /// F-40.1: carpetas cono ya validadas (`Some(vec![])` = solo la raíz).
    pub sparse: Option<Vec<String>>,
    /// F-26.15: clonar sin descargar los objetos de LFS (`GIT_LFS_SKIP_SMUDGE=1`).
    pub skip_lfs: bool,
}

#[async_trait]
pub trait RepositoryFactory: Send + Sync {
    async fn init(&self, req: InitRequest) -> AppResult<()>;
    /// Emite progreso por `ctx` y respeta `ctx.is_cancelled()`.
    async fn clone_repo(&self, req: CloneRequest, ctx: &Ctx) -> AppResult<()>;
    async fn path_exists(&self, path: &str) -> bool;
    fn join_path(&self, parent: &str, child: &str) -> String;
}
