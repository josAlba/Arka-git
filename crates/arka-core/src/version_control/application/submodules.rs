//! F-26: submódulos y Git LFS (consultas y acciones; un handler por mensaje).

use std::sync::Arc;

use arka_contract::{
    LfsPull, LfsStatusDto, SubmoduleDto, SyncSubmodules, UpdateSubmodules, VcLfsStatus,
    VcSubmodules,
};
use async_trait::async_trait;

use super::ports::{LfsGateway, SubmoduleGateway, progress_of};
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{build_submodules, lfs_status};

/// Ruta relativa segura: no vacía, sin `..`, absoluta ni con aspecto de opción.
fn safe_path(raw: Option<&str>) -> AppResult<Option<&str>> {
    let Some(p) = raw.map(str::trim).filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    if p.starts_with('-')
        || p.starts_with('/')
        || p.contains('\\')
        || p.split('/').any(|seg| seg == "..")
    {
        return fail("submodule.invalid-path", "Ruta de submódulo no válida");
    }
    Ok(Some(p))
}

/// F-26.1: lista de submódulos con su estado.
pub struct SubmodulesQueryHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl SubmodulesQueryHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<VcSubmodules> for SubmodulesQueryHandler {
    async fn handle(&self, p: VcSubmodules, _ctx: &Ctx) -> AppResult<Vec<SubmoduleDto>> {
        Ok(build_submodules(&self.submodules.snapshot(&p.repo).await?))
    }
}

/// F-26.1: inicializa y actualiza submódulos (todos o uno).
pub struct UpdateSubmodulesHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl UpdateSubmodulesHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<UpdateSubmodules> for UpdateSubmodulesHandler {
    async fn handle(&self, p: UpdateSubmodules, ctx: &Ctx) -> AppResult<()> {
        let path = safe_path(p.path.as_deref())?;
        self.submodules
            .update(&p.repo, path, progress_of(ctx))
            .await
    }
}

/// F-26.1: sincroniza la URL de `.gitmodules` con la configuración local.
pub struct SyncSubmodulesHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl SyncSubmodulesHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<SyncSubmodules> for SyncSubmodulesHandler {
    async fn handle(&self, p: SyncSubmodules, _ctx: &Ctx) -> AppResult<()> {
        let path = safe_path(p.path.as_deref())?;
        self.submodules.sync(&p.repo, path).await
    }
}

/// F-26.2: uso de LFS, herramienta instalada y archivos rastreados.
pub struct LfsStatusQueryHandler {
    lfs: Arc<dyn LfsGateway>,
}

impl LfsStatusQueryHandler {
    pub fn new(lfs: Arc<dyn LfsGateway>) -> Self {
        Self { lfs }
    }
}

#[async_trait]
impl Handler<VcLfsStatus> for LfsStatusQueryHandler {
    async fn handle(&self, p: VcLfsStatus, _ctx: &Ctx) -> AppResult<LfsStatusDto> {
        let attributes = self.lfs.gitattributes(&p.repo).await?;
        let version = self.lfs.version(&p.repo).await;
        // Sin `git-lfs` no se puede listar: se avisa en la UI en vez de fallar.
        let files = if version.is_some() {
            self.lfs.files(&p.repo).await.unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(lfs_status(&attributes, version, files))
    }
}

/// F-26.2: descarga el contenido real de los punteros (`git lfs pull`).
pub struct LfsPullHandler {
    lfs: Arc<dyn LfsGateway>,
}

impl LfsPullHandler {
    pub fn new(lfs: Arc<dyn LfsGateway>) -> Self {
        Self { lfs }
    }
}

#[async_trait]
impl Handler<LfsPull> for LfsPullHandler {
    async fn handle(&self, p: LfsPull, ctx: &Ctx) -> AppResult<()> {
        if self.lfs.version(&p.repo).await.is_none() {
            return fail(
                "lfs.not-installed",
                "git-lfs no está instalado. Instálalo para descargar los archivos grandes.",
            );
        }
        self.lfs.pull(&p.repo, progress_of(ctx)).await
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::*;

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::{FakeLfs, FakeSubmodules};
    use crate::version_control::domain::{SubmoduleLine, SubmoduleSnapshot};

    #[test]
    fn f_26_lista_submodulos_desde_el_snapshot() {
        let fake = Arc::new(FakeSubmodules {
            snapshot: SubmoduleSnapshot {
                current: vec![SubmoduleLine {
                    prefix: '-',
                    commit: "abc".into(),
                    path: "vendor/lib".into(),
                }],
                ..Default::default()
            },
            ..Default::default()
        });
        let out = run(
            &SubmodulesQueryHandler::new(fake),
            VcSubmodules { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(out[0].state, SubmoduleStateDto::Uninitialized);
    }

    #[test]
    fn f_26_update_y_sync_validan_la_ruta() {
        let fake = Arc::new(FakeSubmodules::default());
        run(
            &UpdateSubmodulesHandler::new(fake.clone()),
            UpdateSubmodules {
                repo: "/r".into(),
                path: None,
            },
        )
        .unwrap();
        run(
            &SyncSubmodulesHandler::new(fake.clone()),
            SyncSubmodules {
                repo: "/r".into(),
                path: Some("vendor/lib".into()),
            },
        )
        .unwrap();
        assert_eq!(fake.calls(), vec!["update:*", "sync:vendor/lib"]);
        for bad in ["../fuera", "/abs", "--recursive"] {
            let e = run(
                &UpdateSubmodulesHandler::new(fake.clone()),
                UpdateSubmodules {
                    repo: "/r".into(),
                    path: Some(bad.into()),
                },
            )
            .unwrap_err();
            assert_eq!(e.code, "submodule.invalid-path", "{bad}");
        }
    }

    #[test]
    fn f_26_sin_git_lfs_avisa_y_no_lista_ni_descarga() {
        let fake = Arc::new(FakeLfs {
            attributes: "*.psd filter=lfs diff=lfs merge=lfs -text\n".into(),
            ..Default::default()
        });
        let s = run(
            &LfsStatusQueryHandler::new(fake.clone()),
            VcLfsStatus { repo: "/r".into() },
        )
        .unwrap();
        assert!(s.uses_lfs && !s.installed);
        assert_eq!(s.patterns, vec!["*.psd"]);
        let e = run(
            &LfsPullHandler::new(fake.clone()),
            LfsPull { repo: "/r".into() },
        )
        .unwrap_err();
        assert_eq!(e.code, "lfs.not-installed");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn f_26_con_git_lfs_lista_punteros_y_descarga() {
        let fake = Arc::new(FakeLfs {
            attributes: "*.bin filter=lfs -text\n".into(),
            version: Some("git-lfs/3.5.1".into()),
            files: vec![LfsFileDto {
                path: "a.bin".into(),
                oid: "abc".into(),
                downloaded: false,
            }],
            ..Default::default()
        });
        let s = run(
            &LfsStatusQueryHandler::new(fake.clone()),
            VcLfsStatus { repo: "/r".into() },
        )
        .unwrap();
        assert!(s.installed);
        assert!(!s.files[0].downloaded);
        run(
            &LfsPullHandler::new(fake.clone()),
            LfsPull { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(fake.calls(), vec!["pull"]);
    }
}
