//! Casos de uso de salud, fsck y mantenimiento programado (F-17.2–F-17.4).

use std::sync::Arc;

use arka_contract::{
    ClearStaleLock, FsckFindingDto, FsckFindingKindDto, FsckReportDto, MaintenanceStatusDto,
    MaintenanceTaskDto, PruneRemote, RecordRepoSizeSample, RepoHealthDto, RepoSizeSampleDto,
    RunMaintenance, StaleRemoteBranchDto, StartMaintenance, StopMaintenance, VcFsck,
    VcMaintenanceStatus, VcRepoHealth, VcRepoSizeHistory,
};
use async_trait::async_trait;

use super::handlers::repo_size_dto;
use super::ports::{
    RepositoryMaintenanceReader, RepositoryMaintenanceWriter, WorktreeGateway, progress_of,
};
use crate::shared::{AppResult, Clock, Ctx, DocumentStore, DocumentStoreExt, Handler};
use crate::version_control::domain::{
    FsckFinding, FsckFindingKind, FsckReport, MaintenanceStatus, RemoteName, RepositorySizeHistory,
    SIZE_HISTORY_RETENTION_DAYS, SizeSample, StaleRemoteBranch, WorktreeSet,
};

/// Persistencia del histórico diario de tamaño (F-17.2).
pub type SizeHistoryStore = dyn DocumentStore<RepositorySizeHistory>;

fn stale_dto(branch: &StaleRemoteBranch) -> StaleRemoteBranchDto {
    StaleRemoteBranchDto {
        remote: branch.remote.clone(),
        full_name: branch.full_name.clone(),
        branch: branch.branch.clone(),
    }
}

fn fsck_finding_dto(finding: &FsckFinding) -> FsckFindingDto {
    FsckFindingDto {
        kind: match finding.kind {
            FsckFindingKind::Dangling => FsckFindingKindDto::Dangling,
            FsckFindingKind::Broken => FsckFindingKindDto::Broken,
        },
        object_type: finding.object_type.clone(),
        hash: finding.hash.clone(),
        message: finding.message.clone(),
    }
}

fn fsck_dto(report: &FsckReport) -> FsckReportDto {
    FsckReportDto {
        ok: report.ok(),
        dangling: report.dangling.iter().map(fsck_finding_dto).collect(),
        broken: report.broken.iter().map(fsck_finding_dto).collect(),
        warnings: report.warnings.clone(),
        errors: report.errors.clone(),
    }
}

fn maintenance_dto(status: &MaintenanceStatus) -> MaintenanceStatusDto {
    MaintenanceStatusDto {
        supported: status.supported,
        enabled: status.enabled,
        tasks: status
            .tasks
            .iter()
            .map(|t| MaintenanceTaskDto {
                name: t.name.clone(),
                schedule: t.schedule.clone(),
            })
            .collect(),
    }
}

/// F-17.2: tamaño, remotos, ramas obsoletas y worktrees huérfanos en una sola lectura.
pub struct RepoHealthQueryHandler {
    maintenance: Arc<dyn RepositoryMaintenanceReader>,
    worktrees: Arc<dyn WorktreeGateway>,
}

impl RepoHealthQueryHandler {
    pub fn new(
        maintenance: Arc<dyn RepositoryMaintenanceReader>,
        worktrees: Arc<dyn WorktreeGateway>,
    ) -> Self {
        Self {
            maintenance,
            worktrees,
        }
    }
}

#[async_trait]
impl Handler<VcRepoHealth> for RepoHealthQueryHandler {
    async fn handle(&self, p: VcRepoHealth, _ctx: &Ctx) -> AppResult<RepoHealthDto> {
        let (size, remotes, stale, worktrees) = futures::join!(
            self.maintenance.size(&p.repo),
            self.maintenance.remotes(&p.repo),
            self.maintenance.stale_remote_branches(&p.repo),
            self.worktrees.list(&p.repo),
        );
        let set = WorktreeSet::new(worktrees?);
        Ok(RepoHealthDto {
            size: repo_size_dto(&size?, None),
            remotes: remotes?,
            stale_remote_branches: stale?.iter().map(stale_dto).collect(),
            orphan_worktrees: set
                .prunable()
                .into_iter()
                .map(|w| arka_contract::PrunableWorktreeDto {
                    path: w.path.clone(),
                    reason: w.prunable_reason.clone(),
                })
                .collect(),
        })
    }
}

/// F-17.2: mide el tamaño actual y guarda la muestra del día (una por día y repositorio).
pub struct RecordRepoSizeSampleHandler {
    maintenance: Arc<dyn RepositoryMaintenanceReader>,
    store: Arc<SizeHistoryStore>,
    clock: Arc<dyn Clock>,
}

impl RecordRepoSizeSampleHandler {
    pub fn new(
        maintenance: Arc<dyn RepositoryMaintenanceReader>,
        store: Arc<SizeHistoryStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            maintenance,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<RecordRepoSizeSample> for RecordRepoSizeSampleHandler {
    async fn handle(&self, p: RecordRepoSizeSample, _ctx: &Ctx) -> AppResult<()> {
        let size = self.maintenance.size(&p.repo).await?;
        let sample = SizeSample {
            day: self.clock.now().date_naive().format("%Y-%m-%d").to_string(),
            total_bytes: size.total_bytes(),
            loose_bytes: size.loose_size_kib.saturating_mul(1024),
            pack_bytes: size.pack_size_kib.saturating_mul(1024),
        };
        self.store
            .modify(|history| {
                history.record(&p.repo, sample);
                Ok(())
            })
            .await
    }
}

/// F-17.2: muestras de los últimos días para la gráfica «Evolución del repositorio».
pub struct RepoSizeHistoryQueryHandler {
    store: Arc<SizeHistoryStore>,
    clock: Arc<dyn Clock>,
}

impl RepoSizeHistoryQueryHandler {
    pub fn new(store: Arc<SizeHistoryStore>, clock: Arc<dyn Clock>) -> Self {
        Self { store, clock }
    }
}

#[async_trait]
impl Handler<VcRepoSizeHistory> for RepoSizeHistoryQueryHandler {
    async fn handle(&self, p: VcRepoSizeHistory, _ctx: &Ctx) -> AppResult<Vec<RepoSizeSampleDto>> {
        let max = u32::try_from(SIZE_HISTORY_RETENTION_DAYS).unwrap_or(u32::MAX);
        let days = p.days.clamp(1, max);
        let history = self.store.load().await?;
        Ok(history
            .recent(&p.repo, self.clock.now().date_naive(), days)
            .into_iter()
            .map(|s| RepoSizeSampleDto {
                day: s.day,
                total_bytes: s.total_bytes,
                loose_bytes: s.loose_bytes,
                pack_bytes: s.pack_bytes,
            })
            .collect())
    }
}

/// F-17.2: poda las referencias obsoletas de un remoto concreto (siempre con confirmación en UI).
pub struct PruneRemoteHandler {
    maintenance: Arc<dyn RepositoryMaintenanceWriter>,
}

impl PruneRemoteHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceWriter>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<PruneRemote> for PruneRemoteHandler {
    async fn handle(&self, p: PruneRemote, ctx: &Ctx) -> AppResult<()> {
        let remote = RemoteName::new(&p.remote)?;
        ctx.emit(format!(
            "Podando las ramas remotas obsoletas de {}…",
            remote.value()
        ));
        self.maintenance
            .prune_remote(
                &p.repo,
                remote.value(),
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await
    }
}

/// F-17.3: ejecuta `git fsck` y devuelve un informe legible (roto, dangling, avisos).
pub struct FsckQueryHandler {
    maintenance: Arc<dyn RepositoryMaintenanceReader>,
}

impl FsckQueryHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceReader>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<VcFsck> for FsckQueryHandler {
    async fn handle(&self, p: VcFsck, ctx: &Ctx) -> AppResult<FsckReportDto> {
        ctx.emit("Verificando la integridad de los objetos…");
        let report = self
            .maintenance
            .fsck(&p.repo, progress_of(ctx), Some(ctx.cancelled.clone()))
            .await?;
        if report.ok() {
            ctx.emit("Integridad correcta");
        } else {
            ctx.emit(format!(
                "Se encontraron {} objeto(s) roto(s)",
                report.broken.len() + report.errors.len()
            ));
        }
        Ok(fsck_dto(&report))
    }
}

/// F-17.4: estado del mantenimiento programado.
pub struct MaintenanceStatusQueryHandler {
    maintenance: Arc<dyn RepositoryMaintenanceReader>,
}

impl MaintenanceStatusQueryHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceReader>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<VcMaintenanceStatus> for MaintenanceStatusQueryHandler {
    async fn handle(&self, p: VcMaintenanceStatus, _ctx: &Ctx) -> AppResult<MaintenanceStatusDto> {
        Ok(maintenance_dto(
            &self.maintenance.maintenance_status(&p.repo).await?,
        ))
    }
}

/// F-17.4: `git maintenance run` una vez.
pub struct RunMaintenanceHandler {
    maintenance: Arc<dyn RepositoryMaintenanceWriter>,
}

impl RunMaintenanceHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceWriter>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<RunMaintenance> for RunMaintenanceHandler {
    async fn handle(&self, p: RunMaintenance, ctx: &Ctx) -> AppResult<()> {
        ctx.emit("Ejecutando el mantenimiento del repositorio…");
        self.maintenance
            .maintenance_run(&p.repo, progress_of(ctx), Some(ctx.cancelled.clone()))
            .await?;
        ctx.emit("Mantenimiento completado");
        Ok(())
    }
}

/// F-17.4: programa el mantenimiento automático del sistema.
pub struct StartMaintenanceHandler {
    maintenance: Arc<dyn RepositoryMaintenanceWriter>,
}

impl StartMaintenanceHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceWriter>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<StartMaintenance> for StartMaintenanceHandler {
    async fn handle(&self, p: StartMaintenance, ctx: &Ctx) -> AppResult<()> {
        ctx.emit("Programando el mantenimiento automático del repositorio…");
        self.maintenance
            .maintenance_start(&p.repo, progress_of(ctx), Some(ctx.cancelled.clone()))
            .await
    }
}

/// F-17.4: detiene la programación automática.
pub struct StopMaintenanceHandler {
    maintenance: Arc<dyn RepositoryMaintenanceWriter>,
}

impl StopMaintenanceHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceWriter>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<StopMaintenance> for StopMaintenanceHandler {
    async fn handle(&self, p: StopMaintenance, ctx: &Ctx) -> AppResult<()> {
        ctx.emit("Deteniendo el mantenimiento automático…");
        self.maintenance.maintenance_stop(&p.repo).await
    }
}

/// #329: limpia un `index.lock` huérfano (el adaptador comprueba que no haya git vivo).
pub struct ClearStaleLockHandler {
    maintenance: Arc<dyn RepositoryMaintenanceWriter>,
}

impl ClearStaleLockHandler {
    pub fn new(maintenance: Arc<dyn RepositoryMaintenanceWriter>) -> Self {
        Self { maintenance }
    }
}

#[async_trait]
impl Handler<ClearStaleLock> for ClearStaleLockHandler {
    async fn handle(&self, p: ClearStaleLock, ctx: &Ctx) -> AppResult<()> {
        ctx.emit("Buscando bloqueos de git huérfanos…");
        if self.maintenance.clear_stale_lock(&p.repo).await? {
            ctx.emit("Bloqueo index.lock eliminado");
        } else {
            ctx.emit("No había ningún bloqueo que limpiar");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use futures::executor::block_on;
    use std::sync::Arc;

    use super::*;
    use crate::shared::DomainError;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::version_control::application::fakes::{FakeMaintenance, FakeWorktrees};
    use crate::version_control::domain::{
        FsckFinding, FsckFindingKind, FsckReport, MaintenanceStatus, MaintenanceTask,
        RepositorySize, StaleRemoteBranch, Worktree,
    };

    fn wt(path: &str, prunable: bool) -> Worktree {
        Worktree {
            path: path.into(),
            head: "abc".into(),
            branch: Some("viejo".into()),
            is_main: false,
            is_locked: false,
            lock_reason: None,
            is_prunable: prunable,
            prunable_reason: prunable.then(|| "gitdir no existe".into()),
            is_detached: false,
        }
    }

    #[test]
    fn f_17_2_la_salud_compone_tamano_ramas_y_worktrees_huerfanos() {
        let fake = Arc::new(FakeMaintenance {
            size: RepositorySize {
                loose_objects: 3,
                loose_size_kib: 2,
                in_pack: 20,
                packs: 1,
                pack_size_kib: 100,
                ..Default::default()
            },
            remotes: vec!["origin".into(), "upstream".into()],
            stale: vec![StaleRemoteBranch {
                remote: "origin".into(),
                full_name: "origin/feature/vieja".into(),
                branch: "feature/vieja".into(),
            }],
            ..Default::default()
        });
        let worktrees = Arc::new(FakeWorktrees::new(vec![
            Worktree {
                is_main: true,
                ..wt("/repo", false)
            },
            wt("/repo-viejo", true),
        ]));
        let health = run(
            &RepoHealthQueryHandler::new(fake, worktrees),
            VcRepoHealth {
                repo: "/repo".into(),
            },
        )
        .unwrap();
        assert_eq!(health.size.loose_objects, 3);
        assert_eq!(health.size.total_bytes, 102 * 1024);
        assert_eq!(health.remotes, ["origin", "upstream"]);
        assert_eq!(health.stale_remote_branches.len(), 1);
        assert_eq!(
            health.stale_remote_branches[0].full_name,
            "origin/feature/vieja"
        );
        assert_eq!(health.orphan_worktrees.len(), 1);
        assert_eq!(health.orphan_worktrees[0].path, "/repo-viejo");
    }

    /// Auditoría #417 (ISP): las queries de mantenimiento se construyen con un puerto de solo
    /// lectura; no pueden podar, optimizar ni tocar la programación del repositorio.
    #[test]
    fn audit_isp_las_queries_de_mantenimiento_solo_reciben_el_lector() {
        let reader: Arc<dyn RepositoryMaintenanceReader> = Arc::new(FakeMaintenance {
            remotes: vec!["origin".into()],
            ..Default::default()
        });
        let health = run(
            &RepoHealthQueryHandler::new(reader.clone(), Arc::new(FakeWorktrees::default())),
            VcRepoHealth { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(health.remotes, ["origin"]);
        assert!(
            run(
                &FsckQueryHandler::new(reader.clone()),
                VcFsck { repo: "/r".into() }
            )
            .is_ok()
        );
        assert!(
            run(
                &MaintenanceStatusQueryHandler::new(reader.clone()),
                VcMaintenanceStatus { repo: "/r".into() },
            )
            .is_ok()
        );
        assert!(
            run(
                &crate::version_control::application::handlers::RepoSizeQueryHandler::new(reader),
                arka_contract::VcRepoSize {
                    repo: "/r".into(),
                    baseline_bytes: None,
                },
            )
            .is_ok()
        );
    }

    #[test]
    fn f_17_2_la_salud_propaga_errores_del_puerto() {
        let fake = Arc::new(FakeMaintenance {
            error: Some(DomainError::new("git.not-a-repository", "no existe")),
            ..Default::default()
        });
        let e = run(
            &RepoHealthQueryHandler::new(fake, Arc::new(FakeWorktrees::default())),
            VcRepoHealth { repo: "/r".into() },
        )
        .unwrap_err();
        assert_eq!(e.code, "git.not-a-repository");
    }

    #[test]
    fn f_17_2_registrar_muestra_guarda_una_por_dia_y_el_historico_la_devuelve() {
        use crate::shared::{FixedClock, InMemoryDocumentStore};
        let fake = Arc::new(FakeMaintenance {
            size: RepositorySize {
                loose_size_kib: 2,
                pack_size_kib: 8,
                ..Default::default()
            },
            ..Default::default()
        });
        let store = Arc::new(InMemoryDocumentStore::new(RepositorySizeHistory::default()));
        let clock = Arc::new(FixedClock::at("2026-12-08T22:30:00Z"));
        let record = RecordRepoSizeSampleHandler::new(fake.clone(), store.clone(), clock.clone());
        run(&record, RecordRepoSizeSample { repo: "/r".into() }).unwrap();
        run(&record, RecordRepoSizeSample { repo: "/r".into() }).unwrap();

        let history = run(
            &RepoSizeHistoryQueryHandler::new(store.clone(), clock.clone()),
            VcRepoSizeHistory {
                repo: "/r".into(),
                days: 7,
            },
        )
        .unwrap();
        assert_eq!(
            history,
            vec![RepoSizeSampleDto {
                day: "2026-12-08".into(),
                total_bytes: 10 * 1024,
                loose_bytes: 2 * 1024,
                pack_bytes: 8 * 1024,
            }]
        );
        // Otro repositorio no comparte histórico y `days = 0` se trata como 1.
        let other = run(
            &RepoSizeHistoryQueryHandler::new(store, clock),
            VcRepoSizeHistory {
                repo: "/otro".into(),
                days: 0,
            },
        )
        .unwrap();
        assert!(other.is_empty());
    }

    #[test]
    fn f_17_2_registrar_muestra_propaga_errores_y_no_guarda() {
        use crate::shared::{FixedClock, InMemoryDocumentStore};
        let fake = Arc::new(FakeMaintenance {
            error: Some(DomainError::new("git.not-a-repository", "no existe")),
            ..Default::default()
        });
        let store = Arc::new(InMemoryDocumentStore::new(RepositorySizeHistory::default()));
        let clock = Arc::new(FixedClock::at("2026-12-08T10:00:00Z"));
        let e = run(
            &RecordRepoSizeSampleHandler::new(fake, store.clone(), clock),
            RecordRepoSizeSample { repo: "/r".into() },
        )
        .unwrap_err();
        assert_eq!(e.code, "git.not-a-repository");
        assert_eq!(
            block_on(store.load()).unwrap(),
            RepositorySizeHistory::default()
        );
    }

    #[test]
    fn f_17_2_podar_un_remoto_valida_el_nombre_y_delega_con_progreso() {
        let fake = Arc::new(FakeMaintenance::default());
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &PruneRemoteHandler::new(fake.clone()),
            PruneRemote {
                repo: "/r".into(),
                remote: " origin ".into(),
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(fake.calls(), ["pruneRemote:/r:origin"]);
        assert_eq!(*fake.cancelled.lock().unwrap(), Some(true));
        assert!(chunks.lock().unwrap().iter().any(|l| l.contains("Podando")));

        let before = fake.calls().len();
        let e = run(
            &PruneRemoteHandler::new(fake.clone()),
            PruneRemote {
                repo: "/r".into(),
                remote: "--force".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "remote.invalid-name");
        assert_eq!(fake.calls().len(), before, "no debe llegar a git");
    }

    #[test]
    fn f_17_3_fsck_proyecta_dangling_roto_y_errores() {
        let fake = Arc::new(FakeMaintenance {
            fsck: FsckReport {
                dangling: vec![FsckFinding {
                    kind: FsckFindingKind::Dangling,
                    object_type: Some("commit".into()),
                    hash: "abc".into(),
                    message: None,
                }],
                broken: vec![FsckFinding {
                    kind: FsckFindingKind::Broken,
                    object_type: Some("blob".into()),
                    hash: "def".into(),
                    message: Some("missing blob def".into()),
                }],
                warnings: vec!["warning in tree 1".into()],
                errors: vec!["error: inflate".into()],
            },
            ..Default::default()
        });
        let (ctx, chunks) = capturing_ctx();
        let report = run_with(
            &FsckQueryHandler::new(fake.clone()),
            VcFsck { repo: "/r".into() },
            &ctx,
        )
        .unwrap();
        assert!(!report.ok);
        assert_eq!(report.dangling.len(), 1);
        assert_eq!(report.broken[0].kind, FsckFindingKindDto::Broken);
        assert_eq!(report.broken[0].object_type.as_deref(), Some("blob"));
        assert_eq!(report.warnings.len(), 1);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(fake.calls(), ["fsck:/r"]);
        assert_eq!(*fake.cancelled.lock().unwrap(), Some(true));
        let chunks = chunks.lock().unwrap();
        assert!(chunks.iter().any(|l| l.contains("Verificando")));
        assert!(chunks.iter().any(|l| l.contains("roto")));
    }

    #[test]
    fn f_17_3_fsck_limpio_es_ok() {
        let fake = Arc::new(FakeMaintenance::default());
        let report = run(&FsckQueryHandler::new(fake), VcFsck { repo: "/r".into() }).unwrap();
        assert!(report.ok);
        assert!(report.dangling.is_empty() && report.broken.is_empty());
    }

    #[test]
    fn f_17_4_el_estado_proyecta_soporte_registro_y_tareas() {
        let fake = Arc::new(FakeMaintenance {
            status: MaintenanceStatus {
                supported: true,
                enabled: true,
                tasks: vec![MaintenanceTask {
                    name: "gc".into(),
                    schedule: "hourly".into(),
                }],
            },
            ..Default::default()
        });
        let status = run(
            &MaintenanceStatusQueryHandler::new(fake),
            VcMaintenanceStatus { repo: "/r".into() },
        )
        .unwrap();
        assert!(status.supported && status.enabled);
        assert_eq!(
            status.tasks,
            vec![MaintenanceTaskDto {
                name: "gc".into(),
                schedule: "hourly".into()
            }]
        );
    }

    #[test]
    fn f_329_limpiar_bloqueo_delega_en_el_puerto() {
        let fake = Arc::new(FakeMaintenance::default());
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &ClearStaleLockHandler::new(fake.clone()),
            ClearStaleLock { repo: "/r".into() },
            &ctx,
        )
        .unwrap();
        assert_eq!(fake.calls(), ["clearStaleLock:/r"]);
        assert!(
            chunks
                .lock()
                .unwrap()
                .iter()
                .any(|c| c.contains("eliminado"))
        );
    }

    #[test]
    fn f_17_4_run_start_y_stop_delegan_en_el_puerto() {
        let fake = Arc::new(FakeMaintenance::default());
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &RunMaintenanceHandler::new(fake.clone()),
            RunMaintenance { repo: "/r".into() },
            &ctx,
        )
        .unwrap();
        run_with(
            &StartMaintenanceHandler::new(fake.clone()),
            StartMaintenance { repo: "/r".into() },
            &ctx,
        )
        .unwrap();
        run_with(
            &StopMaintenanceHandler::new(fake.clone()),
            StopMaintenance { repo: "/r".into() },
            &ctx,
        )
        .unwrap();
        assert_eq!(
            fake.calls(),
            [
                "maintenanceRun:/r",
                "maintenanceStart:/r",
                "maintenanceStop:/r"
            ]
        );
        let chunks = chunks.lock().unwrap();
        assert!(
            chunks
                .iter()
                .any(|l| l.contains("Mantenimiento completado"))
        );
        assert!(chunks.iter().any(|l| l.contains("Programando")));
        assert!(chunks.iter().any(|l| l.contains("Deteniendo")));
    }

    #[test]
    fn f_17_4_los_errores_de_start_se_propagan() {
        let fake = Arc::new(FakeMaintenance {
            error: Some(DomainError::new(
                "maintenance.start-failed",
                "sin planificador",
            )),
            ..Default::default()
        });
        let e = block_on(
            StartMaintenanceHandler::new(fake)
                .handle(StartMaintenance { repo: "/r".into() }, &Ctx::default()),
        )
        .unwrap_err();
        assert_eq!(e.code, "maintenance.start-failed");
    }
}
