//! F-26: submódulos y Git LFS (consultas y acciones; un handler por mensaje).

use crate::shared::RepoRelativePath;
use std::sync::Arc;

use arka_contract::{
    AddSubmodule, ConfigureLfs, LargeFilesDto, LfsFetch, LfsFsckDto, LfsPull, LfsStatusDto,
    LfsTrackPreviewDto, RemoveSubmodule, SubmoduleAddPreviewDto, SubmoduleDto,
    SubmoduleRemotePreviewDto, SubmoduleRemovePreviewDto, SyncSubmodules, UpdateSubmoduleRemote,
    UpdateSubmodules, VcLargeFiles, VcLfsFsck, VcLfsStatus, VcLfsTrackPreview,
    VcSubmoduleAddPreview, VcSubmoduleRemotePreview, VcSubmoduleRemovePreview, VcSubmodules,
};
use async_trait::async_trait;

use super::ports::{LfsGateway, SubmoduleGateway, progress_of};
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    LARGE_FILE_DEFAULT_MB, SUBMODULE_RANGE_LIMIT, SubmoduleRemovalStep, build_submodules,
    check_submodule_confirmation, large_file_report, lfs_patterns, lfs_status, plan_lfs_configure,
    plan_submodule_removal, removal_command, submodule_add_command, submodule_upstream,
    validate_lfs_include, validate_submodule_branch, validate_submodule_path,
    validate_submodule_url,
};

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
        let path = p.path.as_deref().map(str::trim).filter(|p| !p.is_empty());
        let path = match path {
            Some(p) if p.contains('\\') => {
                return fail("submodule.invalid-path", "Ruta de submódulo no válida");
            }
            Some(p) => Some(RepoRelativePath::parse(
                p,
                "submodule.invalid-path",
                "Ruta de submódulo no válida",
            )?),
            None => None,
        };
        self.submodules
            .update(
                &p.repo,
                path.as_ref().map(RepoRelativePath::value),
                progress_of(ctx),
            )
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
        let path = p.path.as_deref().map(str::trim).filter(|p| !p.is_empty());
        let path = match path {
            Some(p) if p.contains('\\') => {
                return fail("submodule.invalid-path", "Ruta de submódulo no válida");
            }
            Some(p) => Some(RepoRelativePath::parse(
                p,
                "submodule.invalid-path",
                "Ruta de submódulo no válida",
            )?),
            None => None,
        };
        self.submodules
            .sync(&p.repo, path.as_ref().map(RepoRelativePath::value))
            .await
    }
}

/// Submódulo conocido por el snapshot (nombre de `.gitmodules` y si está inicializado).
struct KnownSubmodule {
    name: String,
    initialized: bool,
    branch: Option<String>,
}

async fn find_submodule(
    gateway: &dyn SubmoduleGateway,
    repo: &str,
    path: &str,
) -> AppResult<KnownSubmodule> {
    let snap = gateway.snapshot(repo).await?;
    let line = snap.current.iter().find(|l| l.path == path);
    let config = snap.config.iter().find(|c| c.path == path);
    if line.is_none() && config.is_none() {
        return fail(
            "submodule.not-found",
            format!("No hay ningún submódulo en {path}"),
        );
    }
    Ok(KnownSubmodule {
        name: config.map_or_else(|| path.to_string(), |c| c.name.clone()),
        initialized: line.is_some_and(|l| l.prefix != '-'),
        branch: config.and_then(|c| c.branch.clone()),
    })
}

/// F-26.4: valida URL, ruta y rama y comprueba que el destino esté libre.
pub struct SubmoduleAddPreviewHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl SubmoduleAddPreviewHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<VcSubmoduleAddPreview> for SubmoduleAddPreviewHandler {
    async fn handle(
        &self,
        p: VcSubmoduleAddPreview,
        _ctx: &Ctx,
    ) -> AppResult<SubmoduleAddPreviewDto> {
        let url = validate_submodule_url(&p.url)?.to_string();
        let path = validate_submodule_path(&p.path)?;
        let branch = validate_submodule_branch(p.branch.as_deref())?;
        Ok(SubmoduleAddPreviewDto {
            exists: self.submodules.path_exists(&p.repo, &path).await?,
            command: submodule_add_command(&url, &path, branch.as_deref()),
            path,
            url,
            branch,
        })
    }
}

/// F-26.4: añade el submódulo y deja el cambio preparado, sin commit.
pub struct AddSubmoduleHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl AddSubmoduleHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<AddSubmodule> for AddSubmoduleHandler {
    async fn handle(&self, p: AddSubmodule, ctx: &Ctx) -> AppResult<()> {
        let url = validate_submodule_url(&p.url)?;
        let path = validate_submodule_path(&p.path)?;
        let branch = validate_submodule_branch(p.branch.as_deref())?;
        if self.submodules.path_exists(&p.repo, &path).await? {
            return fail(
                "submodule.path-exists",
                format!("Ya existe algo en {path}: elige otra ruta"),
            );
        }
        self.submodules
            .add(&p.repo, url, &path, branch.as_deref(), progress_of(ctx))
            .await
    }
}

/// F-26.5: comandos que se ejecutarían al quitar un submódulo.
pub struct SubmoduleRemovePreviewHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl SubmoduleRemovePreviewHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<VcSubmoduleRemovePreview> for SubmoduleRemovePreviewHandler {
    async fn handle(
        &self,
        p: VcSubmoduleRemovePreview,
        _ctx: &Ctx,
    ) -> AppResult<SubmoduleRemovePreviewDto> {
        let path = validate_submodule_path(&p.path)?;
        let known = find_submodule(self.submodules.as_ref(), &p.repo, &path).await?;
        Ok(SubmoduleRemovePreviewDto {
            commands: plan_submodule_removal(p.keep_files, p.keep_gitmodules)
                .into_iter()
                .map(|s| removal_command(s, &path, &known.name))
                .collect(),
            name: known.name,
            path,
        })
    }
}

/// F-26.5: quita el submódulo tras la confirmación escrita (su ruta). Sin commit.
pub struct RemoveSubmoduleHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl RemoveSubmoduleHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<RemoveSubmodule> for RemoveSubmoduleHandler {
    async fn handle(&self, p: RemoveSubmodule, _ctx: &Ctx) -> AppResult<()> {
        let path = validate_submodule_path(&p.path)?;
        check_submodule_confirmation(&path, &p.confirm)?;
        let known = find_submodule(self.submodules.as_ref(), &p.repo, &path).await?;
        for step in plan_submodule_removal(p.keep_files, p.keep_gitmodules) {
            // Un submódulo sin inicializar no tiene nada que desinicializar.
            if step == SubmoduleRemovalStep::Deinit && !known.initialized {
                continue;
            }
            self.submodules
                .remove_step(&p.repo, step, &path, &known.name)
                .await?;
        }
        Ok(())
    }
}

/// F-26.6: vista previa del rango que traería «Actualizar al remoto».
pub struct SubmoduleRemotePreviewHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl SubmoduleRemotePreviewHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<VcSubmoduleRemotePreview> for SubmoduleRemotePreviewHandler {
    async fn handle(
        &self,
        p: VcSubmoduleRemotePreview,
        _ctx: &Ctx,
    ) -> AppResult<SubmoduleRemotePreviewDto> {
        let path = validate_submodule_path(&p.path)?;
        let known = find_submodule(self.submodules.as_ref(), &p.repo, &path).await?;
        if !known.initialized {
            return fail(
                "submodule.uninitialized",
                "Inicializa el submódulo antes de actualizarlo al remoto",
            );
        }
        let upstream = submodule_upstream(known.branch.as_deref());
        let mut range = self
            .submodules
            .remote_range(&p.repo, &path, &upstream, SUBMODULE_RANGE_LIMIT)
            .await?;
        let more = range.commits.len() > SUBMODULE_RANGE_LIMIT;
        range.commits.truncate(SUBMODULE_RANGE_LIMIT);
        Ok(SubmoduleRemotePreviewDto {
            command: format!("git submodule update --remote -- {path}"),
            path,
            upstream,
            from: range.from,
            to: range.to,
            commits: range.commits,
            more,
        })
    }
}

/// F-26.6: mueve el submódulo al HEAD de su rama remota; el nuevo puntero queda sin commit.
pub struct UpdateSubmoduleRemoteHandler {
    submodules: Arc<dyn SubmoduleGateway>,
}

impl UpdateSubmoduleRemoteHandler {
    pub fn new(submodules: Arc<dyn SubmoduleGateway>) -> Self {
        Self { submodules }
    }
}

#[async_trait]
impl Handler<UpdateSubmoduleRemote> for UpdateSubmoduleRemoteHandler {
    async fn handle(&self, p: UpdateSubmoduleRemote, ctx: &Ctx) -> AppResult<()> {
        let path = validate_submodule_path(&p.path)?;
        let known = find_submodule(self.submodules.as_ref(), &p.repo, &path).await?;
        if !known.initialized {
            return fail(
                "submodule.uninitialized",
                "Inicializa el submódulo antes de actualizarlo al remoto",
            );
        }
        self.submodules
            .update_remote(&p.repo, &path, progress_of(ctx))
            .await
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
        let (files, hooks) = if version.is_some() {
            (
                self.lfs.files(&p.repo).await.unwrap_or_default(),
                self.lfs.hooks_installed(&p.repo).await,
            )
        } else {
            (Vec::new(), false)
        };
        let mut status = lfs_status(&attributes, version, files);
        status.hooks_installed = hooks;
        Ok(status)
    }
}

/// F-26.12: sin `git-lfs` ninguna acción de LFS se ejecuta.
async fn require_lfs(lfs: &dyn LfsGateway, repo: &str) -> AppResult<()> {
    if lfs.version(repo).await.is_none() {
        return fail(
            "lfs.not-installed",
            "git-lfs no está instalado. Instálalo para descargar los archivos grandes.",
        );
    }
    Ok(())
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
        let include = validate_lfs_include(p.include.as_deref())?;
        require_lfs(self.lfs.as_ref(), &p.repo).await?;
        self.lfs
            .pull(&p.repo, include.as_deref(), progress_of(ctx))
            .await
    }
}

/// F-26.13: trae los objetos a `.git/lfs` sin tocar el árbol (`git lfs fetch`).
pub struct LfsFetchHandler {
    lfs: Arc<dyn LfsGateway>,
}

impl LfsFetchHandler {
    pub fn new(lfs: Arc<dyn LfsGateway>) -> Self {
        Self { lfs }
    }
}

#[async_trait]
impl Handler<LfsFetch> for LfsFetchHandler {
    async fn handle(&self, p: LfsFetch, ctx: &Ctx) -> AppResult<()> {
        let include = validate_lfs_include(p.include.as_deref())?;
        require_lfs(self.lfs.as_ref(), &p.repo).await?;
        self.lfs
            .fetch(&p.repo, include.as_deref(), progress_of(ctx))
            .await
    }
}

/// F-26.14: comprobación de integridad de los objetos y punteros (`git lfs fsck --dry-run`).
pub struct LfsFsckQueryHandler {
    lfs: Arc<dyn LfsGateway>,
}

impl LfsFsckQueryHandler {
    pub fn new(lfs: Arc<dyn LfsGateway>) -> Self {
        Self { lfs }
    }
}

#[async_trait]
impl Handler<VcLfsFsck> for LfsFsckQueryHandler {
    async fn handle(&self, p: VcLfsFsck, _ctx: &Ctx) -> AppResult<LfsFsckDto> {
        require_lfs(self.lfs.as_ref(), &p.repo).await?;
        self.lfs.fsck(&p.repo).await
    }
}

/// F-26.10: archivos grandes que convendría llevar a LFS.
pub struct LargeFilesQueryHandler {
    lfs: Arc<dyn LfsGateway>,
}

impl LargeFilesQueryHandler {
    pub fn new(lfs: Arc<dyn LfsGateway>) -> Self {
        Self { lfs }
    }
}

#[async_trait]
impl Handler<VcLargeFiles> for LargeFilesQueryHandler {
    async fn handle(&self, p: VcLargeFiles, _ctx: &Ctx) -> AppResult<LargeFilesDto> {
        let mb = p
            .threshold_mb
            .unwrap_or(LARGE_FILE_DEFAULT_MB)
            .clamp(1, 4096);
        let patterns = lfs_patterns(&self.lfs.gitattributes(&p.repo).await?);
        let sizes = self.lfs.file_sizes(&p.repo).await?;
        Ok(large_file_report(
            sizes,
            u64::from(mb) * 1024 * 1024,
            &patterns,
        ))
    }
}

/// F-26.11: valida los patrones de «Configurar LFS» y muestra los comandos.
pub struct LfsTrackPreviewHandler {
    lfs: Arc<dyn LfsGateway>,
}

impl LfsTrackPreviewHandler {
    pub fn new(lfs: Arc<dyn LfsGateway>) -> Self {
        Self { lfs }
    }
}

#[async_trait]
impl Handler<VcLfsTrackPreview> for LfsTrackPreviewHandler {
    async fn handle(&self, p: VcLfsTrackPreview, _ctx: &Ctx) -> AppResult<LfsTrackPreviewDto> {
        let existing = lfs_patterns(&self.lfs.gitattributes(&p.repo).await?);
        let mut plan = plan_lfs_configure(p.install, &p.track, &p.untrack, &existing)?;
        plan.lfs_installed = self.lfs.version(&p.repo).await.is_some();
        Ok(plan)
    }
}

/// F-26.11: `git lfs install --local` y `track`/`untrack`. No hace commit.
pub struct ConfigureLfsHandler {
    lfs: Arc<dyn LfsGateway>,
}

impl ConfigureLfsHandler {
    pub fn new(lfs: Arc<dyn LfsGateway>) -> Self {
        Self { lfs }
    }
}

#[async_trait]
impl Handler<ConfigureLfs> for ConfigureLfsHandler {
    async fn handle(&self, p: ConfigureLfs, _ctx: &Ctx) -> AppResult<()> {
        let existing = lfs_patterns(&self.lfs.gitattributes(&p.repo).await?);
        let plan = plan_lfs_configure(p.install, &p.track, &p.untrack, &existing)?;
        if plan.commands.is_empty() {
            return fail(
                "lfs.nothing-to-do",
                "No hay ningún cambio que aplicar en LFS",
            );
        }
        if self.lfs.version(&p.repo).await.is_none() {
            return fail(
                "lfs.not-installed",
                "git-lfs no está instalado. Instálalo para configurar los archivos grandes.",
            );
        }
        if plan.install {
            self.lfs.install(&p.repo).await?;
        }
        for pattern in &plan.track {
            self.lfs.track(&p.repo, pattern).await?;
        }
        for pattern in &plan.untrack {
            self.lfs.untrack(&p.repo, pattern).await?;
        }
        Ok(())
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

    fn with_lib(prefix: char) -> FakeSubmodules {
        FakeSubmodules {
            snapshot: SubmoduleSnapshot {
                current: vec![SubmoduleLine {
                    prefix,
                    commit: "abc".into(),
                    path: "vendor/lib".into(),
                }],
                config: vec![crate::version_control::domain::SubmoduleConfig {
                    name: "lib".into(),
                    path: "vendor/lib".into(),
                    url: Some("https://x/lib.git".into()),
                    branch: Some("dev".into()),
                }],
                ..Default::default()
            },
            existing: vec!["vendor/lib".into()],
            ..Default::default()
        }
    }

    #[test]
    fn f_26_4_anadir_valida_el_destino_y_no_pisa_nada() {
        let fake = Arc::new(with_lib(' '));
        let preview = run(
            &SubmoduleAddPreviewHandler::new(fake.clone()),
            VcSubmoduleAddPreview {
                repo: "/r".into(),
                url: " https://x/b.git ".into(),
                path: "./vendor/b/".into(),
                branch: Some("main".into()),
            },
        )
        .unwrap();
        assert_eq!(preview.path, "vendor/b");
        assert!(!preview.exists);
        assert_eq!(
            preview.command,
            "git submodule add -b main -- https://x/b.git vendor/b"
        );
        let taken = run(
            &SubmoduleAddPreviewHandler::new(fake.clone()),
            VcSubmoduleAddPreview {
                repo: "/r".into(),
                url: "https://x/b.git".into(),
                path: "vendor/lib".into(),
                branch: None,
            },
        )
        .unwrap();
        assert!(taken.exists);

        let add = AddSubmoduleHandler::new(fake.clone());
        let e = run(
            &add,
            AddSubmodule {
                repo: "/r".into(),
                url: "https://x/b.git".into(),
                path: "vendor/lib".into(),
                branch: None,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "submodule.path-exists");
        let e = run(
            &add,
            AddSubmodule {
                repo: "/r".into(),
                url: "--upload-pack=x".into(),
                path: "vendor/b".into(),
                branch: None,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "submodule.invalid-url");
        run(
            &add,
            AddSubmodule {
                repo: "/r".into(),
                url: "https://x/b.git".into(),
                path: "vendor/b".into(),
                branch: None,
            },
        )
        .unwrap();
        assert_eq!(fake.calls(), vec!["add:https://x/b.git:vendor/b:-"]);
    }

    #[test]
    fn f_26_5_quitar_exige_la_ruta_escrita_y_sigue_el_plan() {
        let fake = Arc::new(with_lib(' '));
        let preview = run(
            &SubmoduleRemovePreviewHandler::new(fake.clone()),
            VcSubmoduleRemovePreview {
                repo: "/r".into(),
                path: "vendor/lib".into(),
                keep_files: true,
                keep_gitmodules: false,
            },
        )
        .unwrap();
        assert_eq!(preview.name, "lib");
        assert_eq!(preview.commands.len(), 2);
        assert_eq!(preview.commands[0], "git rm --cached -- vendor/lib");

        let h = RemoveSubmoduleHandler::new(fake.clone());
        let msg = |confirm: &str, keep_files: bool| RemoveSubmodule {
            repo: "/r".into(),
            path: "vendor/lib".into(),
            keep_files,
            keep_gitmodules: false,
            confirm: confirm.into(),
        };
        let e = run(&h, msg("lib", false)).unwrap_err();
        assert_eq!(e.code, "submodule.confirm-mismatch");
        assert!(fake.calls().is_empty());
        run(&h, msg("vendor/lib", false)).unwrap();
        assert_eq!(
            fake.calls(),
            vec!["Deinit:vendor/lib:lib", "Remove:vendor/lib:lib"]
        );

        let e = run(
            &h,
            RemoveSubmodule {
                repo: "/r".into(),
                path: "otro".into(),
                keep_files: false,
                keep_gitmodules: false,
                confirm: "otro".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "submodule.not-found");

        // Sin inicializar no hay deinit.
        let fake = Arc::new(with_lib('-'));
        run(
            &RemoveSubmoduleHandler::new(fake.clone()),
            msg("vendor/lib", false),
        )
        .unwrap();
        assert_eq!(fake.calls(), vec!["Remove:vendor/lib:lib"]);
    }

    #[test]
    fn f_26_6_actualizar_al_remoto_muestra_el_rango_de_la_rama_configurada() {
        let mut fake = with_lib(' ');
        fake.range = crate::version_control::application::ports::SubmoduleRange {
            from: Some("abc".into()),
            to: Some("def".into()),
            commits: (0..=SUBMODULE_RANGE_LIMIT)
                .map(|i| SubmoduleCommitDto {
                    hash: format!("{i:040}"),
                    short_hash: format!("{i:07}"),
                    summary: format!("c{i}"),
                })
                .collect(),
        };
        let fake = Arc::new(fake);
        let p = run(
            &SubmoduleRemotePreviewHandler::new(fake.clone()),
            VcSubmoduleRemotePreview {
                repo: "/r".into(),
                path: "vendor/lib".into(),
            },
        )
        .unwrap();
        assert_eq!(p.upstream, "origin/dev");
        assert_eq!(p.commits.len(), SUBMODULE_RANGE_LIMIT);
        assert!(p.more);
        assert_eq!(p.command, "git submodule update --remote -- vendor/lib");
        run(
            &UpdateSubmoduleRemoteHandler::new(fake.clone()),
            UpdateSubmoduleRemote {
                repo: "/r".into(),
                path: "vendor/lib".into(),
            },
        )
        .unwrap();
        assert_eq!(
            fake.calls(),
            vec![
                format!("range:vendor/lib:origin/dev:{SUBMODULE_RANGE_LIMIT}"),
                "update-remote:vendor/lib".to_string()
            ]
        );
        let fake = Arc::new(with_lib('-'));
        let e = run(
            &UpdateSubmoduleRemoteHandler::new(fake),
            UpdateSubmoduleRemote {
                repo: "/r".into(),
                path: "vendor/lib".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "submodule.uninitialized");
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
            LfsPull {
                repo: "/r".into(),
                include: None,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "lfs.not-installed");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn f_26_12_sin_git_lfs_ninguna_accion_nueva_se_ejecuta() {
        let fake = Arc::new(FakeLfs {
            attributes: "*.psd filter=lfs -text\n".into(),
            hooks: true,
            ..Default::default()
        });
        let s = run(
            &LfsStatusQueryHandler::new(fake.clone()),
            VcLfsStatus { repo: "/r".into() },
        )
        .unwrap();
        // Sin la herramienta no se consulta (ni se afirma) que los hooks estén.
        assert!(!s.hooks_installed);
        let fetch = run(
            &LfsFetchHandler::new(fake.clone()),
            LfsFetch {
                repo: "/r".into(),
                include: None,
            },
        )
        .unwrap_err();
        assert_eq!(fetch.code, "lfs.not-installed");
        let fsck = run(
            &LfsFsckQueryHandler::new(fake.clone()),
            VcLfsFsck { repo: "/r".into() },
        )
        .unwrap_err();
        assert_eq!(fsck.code, "lfs.not-installed");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn f_26_13_descarga_o_trae_todo_o_una_ruta() {
        let fake = Arc::new(FakeLfs {
            version: Some("git-lfs/3.5.1".into()),
            ..Default::default()
        });
        let pull = LfsPullHandler::new(fake.clone());
        let fetch = LfsFetchHandler::new(fake.clone());
        run(
            &pull,
            LfsPull {
                repo: "/r".into(),
                include: Some(" assets/a.psd ".into()),
            },
        )
        .unwrap();
        run(
            &fetch,
            LfsFetch {
                repo: "/r".into(),
                include: None,
            },
        )
        .unwrap();
        run(
            &fetch,
            LfsFetch {
                repo: "/r".into(),
                include: Some("video/b.mp4".into()),
            },
        )
        .unwrap();
        let bad = run(
            &pull,
            LfsPull {
                repo: "/r".into(),
                include: Some("a,b".into()),
            },
        )
        .unwrap_err();
        assert_eq!(bad.code, "lfs.invalid-path");
        assert_eq!(
            fake.calls(),
            vec!["pull:assets/a.psd", "fetch", "fetch:video/b.mp4"]
        );
    }

    #[test]
    fn f_26_14_fsck_y_hooks_instalados() {
        let fake = Arc::new(FakeLfs {
            attributes: "*.bin filter=lfs -text\n".into(),
            version: Some("git-lfs/3.5.1".into()),
            hooks: false,
            fsck: LfsFsckDto {
                ok: false,
                issues: vec![LfsFsckIssueDto {
                    scope: "objects".into(),
                    kind: "corruptObject".into(),
                    detail: "a.bin".into(),
                }],
                output: "objects: corruptObject: a.bin".into(),
            },
            ..Default::default()
        });
        let s = run(
            &LfsStatusQueryHandler::new(fake.clone()),
            VcLfsStatus { repo: "/r".into() },
        )
        .unwrap();
        assert!(s.installed && !s.hooks_installed);
        let r = run(
            &LfsFsckQueryHandler::new(fake.clone()),
            VcLfsFsck { repo: "/r".into() },
        )
        .unwrap();
        assert!(!r.ok);
        assert_eq!(r.issues[0].kind, "corruptObject");
        assert_eq!(fake.calls(), vec!["fsck"]);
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
                size: None,
                cached: None,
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
            LfsPull {
                repo: "/r".into(),
                include: None,
            },
        )
        .unwrap();
        assert_eq!(fake.calls(), vec!["pull"]);
    }

    #[test]
    fn f_26_10_detector_de_archivos_grandes_respeta_umbral_y_patrones() {
        use crate::version_control::domain::RepoFileSize;
        let mb = 1024 * 1024;
        let fake = Arc::new(FakeLfs {
            attributes: "*.psd filter=lfs diff=lfs merge=lfs -text\n".into(),
            sizes: vec![
                RepoFileSize {
                    path: "a.psd".into(),
                    size: 50 * mb,
                    tracked: true,
                },
                RepoFileSize {
                    path: "b.zip".into(),
                    size: 12 * mb,
                    tracked: false,
                },
                RepoFileSize {
                    path: "c.txt".into(),
                    size: 2 * mb,
                    tracked: true,
                },
            ],
            ..Default::default()
        });
        let h = LargeFilesQueryHandler::new(fake);
        let out = run(
            &h,
            VcLargeFiles {
                repo: "/r".into(),
                threshold_mb: None,
            },
        )
        .unwrap();
        assert_eq!(out.threshold_bytes, 10 * mb);
        assert_eq!(out.files.len(), 1);
        assert_eq!(out.files[0].path, "b.zip");
        let out = run(
            &h,
            VcLargeFiles {
                repo: "/r".into(),
                threshold_mb: Some(1),
            },
        )
        .unwrap();
        assert_eq!(out.files.len(), 2);
    }

    #[test]
    fn f_26_11_configurar_lfs_valida_y_ejecuta_en_orden() {
        let fake = Arc::new(FakeLfs {
            attributes: "*.png filter=lfs -text\n".into(),
            version: Some("git-lfs/3.6.1".into()),
            ..Default::default()
        });
        let preview = run(
            &LfsTrackPreviewHandler::new(fake.clone()),
            VcLfsTrackPreview {
                repo: "/r".into(),
                install: true,
                track: vec!["*.psd".into(), "*.png".into()],
                untrack: vec![],
            },
        )
        .unwrap();
        assert!(preview.lfs_installed);
        assert_eq!(preview.already, vec!["*.png"]);
        assert_eq!(preview.commands.len(), 2);
        let h = ConfigureLfsHandler::new(fake.clone());
        run(
            &h,
            ConfigureLfs {
                repo: "/r".into(),
                install: true,
                track: vec!["*.psd".into(), "*.png".into()],
                untrack: vec!["*.zip".into()],
            },
        )
        .unwrap();
        assert_eq!(
            fake.calls(),
            vec!["install", "track:*.psd", "untrack:*.zip"]
        );
        let e = run(
            &h,
            ConfigureLfs {
                repo: "/r".into(),
                install: false,
                track: vec!["*.png".into()],
                untrack: vec![],
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "lfs.nothing-to-do");
        let e = run(
            &h,
            ConfigureLfs {
                repo: "/r".into(),
                install: false,
                track: vec!["--global".into()],
                untrack: vec![],
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "lfs.invalid-pattern");
    }

    #[test]
    fn f_26_11_sin_git_lfs_no_se_configura_nada() {
        let fake = Arc::new(FakeLfs::default());
        let e = run(
            &ConfigureLfsHandler::new(fake.clone()),
            ConfigureLfs {
                repo: "/r".into(),
                install: true,
                track: vec!["*.psd".into()],
                untrack: vec![],
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "lfs.not-installed");
        assert!(fake.calls().is_empty());
    }
}
