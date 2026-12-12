//! Casos de uso de integración de ramas (F-06): merge, rebase, cherry-pick, revert, reset y
//! continuación de operaciones en curso.

use std::sync::Arc;

use arka_contract::{
    AbortOperation, CherryPick, ContinueOperation, Merge, MergePreviewDto, OperationOutcomeDto,
    Rebase, RebasePlanStepDto, RebasePreviewDto, Reset, Revert, SkipOperation, ValidationDto,
    VcMergePreview, VcRebasePreview, VcValidateRebasePlan,
};
use async_trait::async_trait;

use super::ports::{
    BranchGateway, IntegrationGateway, OperationOutcome, WorkingTreeGateway, progress_of,
};
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    MergeStrategy, RebaseAction, RebasePlan, RebaseStep, ResetKind, WorkingTreeStatus,
};

/// Una referencia segura (no vacía y que no pueda interpretarse como una opción). Se comprueba
/// el valor ya recortado: `" -f"` llegaría a git como `-f` (#322).
pub(super) fn reference<'a>(raw: &'a str, code: &str, message: &str) -> AppResult<&'a str> {
    let value = raw.trim();
    if value.is_empty() || value.starts_with('-') {
        fail(code, message)
    } else {
        Ok(value)
    }
}

fn outcome(dto: OperationOutcome) -> OperationOutcomeDto {
    OperationOutcomeDto {
        operation: dto.operation,
        in_progress: dto.in_progress,
        conflicted_files: dto.conflicted_files,
        message: dto.message,
    }
}

fn no_operation(operation: Option<arka_contract::RepoOperation>) -> AppResult<()> {
    if operation.is_some() {
        fail(
            "integration.busy",
            "Hay una operación en curso. Contínuala o abórtala antes de empezar otra.",
        )
    } else {
        Ok(())
    }
}

fn require_clean(status: &super::ports::RepoStatus, action: &str) -> AppResult<()> {
    let tree = WorkingTreeStatus::new(status.files.clone());
    if !tree.is_clean() {
        return fail(
            "integration.dirty",
            format!(
                "Tienes cambios sin commit. Guárdalos o descártalos antes de {action} para no perderlos."
            ),
        );
    }
    Ok(())
}

/// F-06: previsualización del merge con commits entrantes y conflictos previstos.
pub struct MergePreviewHandler {
    integration: Arc<dyn IntegrationGateway>,
}

impl MergePreviewHandler {
    pub fn new(integration: Arc<dyn IntegrationGateway>) -> Self {
        Self { integration }
    }
}

#[async_trait]
impl Handler<VcMergePreview> for MergePreviewHandler {
    async fn handle(&self, p: VcMergePreview, _ctx: &Ctx) -> AppResult<MergePreviewDto> {
        let source = reference(
            &p.source,
            "merge.invalid-source",
            "Rama de origen no válida",
        )?;
        let target = reference(
            &p.target,
            "merge.invalid-target",
            "Rama de destino no válida",
        )?;
        if source == target {
            return fail(
                "merge.same-branch",
                "El origen y el destino no pueden ser la misma rama.",
            );
        }
        let preview = self
            .integration
            .merge_preview(&p.repo, source, target)
            .await?;
        Ok(MergePreviewDto {
            source: p.source,
            target: p.target,
            commits: preview.commits,
            conflicted_files: preview.conflicted_files,
            fast_forward: preview.fast_forward,
            already_up_to_date: preview.already_up_to_date,
        })
    }
}

/// F-06: ejecuta el merge. Si el destino no es la rama actual, comprueba el árbol y cambia a él.
pub struct MergeHandler {
    integration: Arc<dyn IntegrationGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
    branches: Arc<dyn BranchGateway>,
}

impl MergeHandler {
    pub fn new(
        integration: Arc<dyn IntegrationGateway>,
        working_tree: Arc<dyn WorkingTreeGateway>,
        branches: Arc<dyn BranchGateway>,
    ) -> Self {
        Self {
            integration,
            working_tree,
            branches,
        }
    }
}

#[async_trait]
impl Handler<Merge> for MergeHandler {
    async fn handle(&self, p: Merge, ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let source = reference(
            &p.source,
            "merge.invalid-source",
            "Rama de origen no válida",
        )?;
        let target = reference(
            &p.target,
            "merge.invalid-target",
            "Rama de destino no válida",
        )?;
        if source == target {
            return fail(
                "merge.same-branch",
                "El origen y el destino no pueden ser la misma rama.",
            );
        }
        let status = self.working_tree.status(&p.repo).await?;
        no_operation(status.operation)?;
        if status.branch.as_deref() != Some(target) {
            let Some(current) = status.branch.as_deref() else {
                return fail(
                    "merge.detached",
                    "No estás en ninguna rama. Cambia a la rama destino antes de integrar.",
                );
            };
            require_clean(&status, "cambiar de rama")?;
            ctx.emit(format!("Cambiando de {current} a {target}…"));
            self.branches.checkout(&p.repo, target).await?;
        }
        let strategy = MergeStrategy::from_dto(p.strategy);
        ctx.emit(format!("git merge {} {source}", strategy.flag()));
        let result = self
            .integration
            .merge(
                &p.repo,
                source,
                target,
                strategy,
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await?;
        Ok(outcome(result))
    }
}

/// F-06: commits `upstream..HEAD` para el rebase interactivo.
pub struct RebasePreviewHandler {
    integration: Arc<dyn IntegrationGateway>,
}

impl RebasePreviewHandler {
    pub fn new(integration: Arc<dyn IntegrationGateway>) -> Self {
        Self { integration }
    }
}

#[async_trait]
impl Handler<VcRebasePreview> for RebasePreviewHandler {
    async fn handle(&self, p: VcRebasePreview, _ctx: &Ctx) -> AppResult<RebasePreviewDto> {
        let upstream = reference(
            &p.upstream,
            "rebase.invalid-upstream",
            "Punto de partida no válido",
        )?;
        let commits = self.integration.rebase_preview(&p.repo, upstream).await?;
        Ok(RebasePreviewDto {
            upstream: p.upstream,
            commits,
        })
    }
}

/// F-06: aplica el plan de rebase sin abrir el editor interactivo de git.
pub struct RebaseHandler {
    integration: Arc<dyn IntegrationGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
}

impl RebaseHandler {
    pub fn new(
        integration: Arc<dyn IntegrationGateway>,
        working_tree: Arc<dyn WorkingTreeGateway>,
    ) -> Self {
        Self {
            integration,
            working_tree,
        }
    }
}

fn plan_from_dto(steps: &[RebasePlanStepDto]) -> AppResult<RebasePlan> {
    let steps = steps
        .iter()
        .map(|s| RebaseStep {
            hash: s.hash.clone(),
            action: RebaseAction::from_dto(s.action),
            message: s.message.clone(),
        })
        .collect();
    RebasePlan::new(steps)
}

#[async_trait]
impl Handler<Rebase> for RebaseHandler {
    async fn handle(&self, p: Rebase, ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let upstream = reference(
            &p.upstream,
            "rebase.invalid-upstream",
            "Punto de partida no válido",
        )?;
        let plan = plan_from_dto(&p.plan)?;
        let status = self.working_tree.status(&p.repo).await?;
        no_operation(status.operation)?;
        if status.branch.is_none() {
            return fail(
                "rebase.detached",
                "El rebase necesita una rama. Cambia a una rama antes de continuar.",
            );
        }
        require_clean(&status, "rehacer el historial")?;
        ctx.emit(format!(
            "Reescribiendo {} commits sobre {upstream}…",
            plan.effective_len()
        ));
        let result = self
            .integration
            .rebase(
                &p.repo,
                upstream,
                &plan,
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await?;
        Ok(outcome(result))
    }
}

/// Valida una lista de commits para cherry-pick o revert.
fn validate_hashes(hashes: &[String], action: &str) -> AppResult<Vec<String>> {
    if hashes.is_empty() {
        return fail(
            "integration.no-commits",
            format!("Selecciona al menos un commit para {action}."),
        );
    }
    hashes
        .iter()
        .map(|h| {
            reference(
                h,
                "integration.invalid-hash",
                &format!("Commit no válido para {action}: {h}"),
            )
            .map(str::to_string)
        })
        .collect()
}

/// F-06: cherry-pick de uno o varios commits.
pub struct CherryPickHandler {
    integration: Arc<dyn IntegrationGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
}

impl CherryPickHandler {
    pub fn new(
        integration: Arc<dyn IntegrationGateway>,
        working_tree: Arc<dyn WorkingTreeGateway>,
    ) -> Self {
        Self {
            integration,
            working_tree,
        }
    }
}

#[async_trait]
impl Handler<CherryPick> for CherryPickHandler {
    async fn handle(&self, p: CherryPick, ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let hashes = validate_hashes(&p.hashes, "cherry-pick")?;
        let status = self.working_tree.status(&p.repo).await?;
        no_operation(status.operation)?;
        require_clean(&status, "cherry-pick")?;
        ctx.emit(format!("Aplicando {} commits…", hashes.len()));
        let result = self
            .integration
            .cherry_pick(
                &p.repo,
                &hashes,
                p.no_commit,
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await?;
        Ok(outcome(result))
    }
}

/// F-06: revert de uno o varios commits, con mensaje opcional.
pub struct RevertHandler {
    integration: Arc<dyn IntegrationGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
}

impl RevertHandler {
    pub fn new(
        integration: Arc<dyn IntegrationGateway>,
        working_tree: Arc<dyn WorkingTreeGateway>,
    ) -> Self {
        Self {
            integration,
            working_tree,
        }
    }
}

#[async_trait]
impl Handler<Revert> for RevertHandler {
    async fn handle(&self, p: Revert, ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let hashes = validate_hashes(&p.hashes, "revert")?;
        let status = self.working_tree.status(&p.repo).await?;
        no_operation(status.operation)?;
        require_clean(&status, "revert")?;
        let message = p
            .message
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        ctx.emit(format!("Revirtiendo {} commits…", hashes.len()));
        let result = self
            .integration
            .revert(
                &p.repo,
                &hashes,
                p.no_commit,
                message,
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await?;
        Ok(outcome(result))
    }
}

/// F-06: reset soft/mixed/hard (la confirmación reforzada de hard vive en la UI).
pub struct ResetHandler {
    integration: Arc<dyn IntegrationGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
}

impl ResetHandler {
    pub fn new(
        integration: Arc<dyn IntegrationGateway>,
        working_tree: Arc<dyn WorkingTreeGateway>,
    ) -> Self {
        Self {
            integration,
            working_tree,
        }
    }
}

#[async_trait]
impl Handler<Reset> for ResetHandler {
    async fn handle(&self, p: Reset, ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let target = reference(&p.target, "reset.invalid-target", "Destino no válido")?;
        let status = self.working_tree.status(&p.repo).await?;
        no_operation(status.operation)?;
        let kind = ResetKind::from_dto(p.kind);
        if kind.is_destructive() {
            ctx.emit("Aplicando reset --hard (se descartarán los cambios)…");
        } else {
            ctx.emit(format!("Moviendo HEAD a {target} ({})…", kind.flag()));
        }
        let result = self
            .integration
            .reset(
                &p.repo,
                target,
                kind,
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await?;
        Ok(outcome(result))
    }
}

/// F-06/F-07.1: continuar una operación en curso.
pub struct ContinueOperationHandler {
    integration: Arc<dyn IntegrationGateway>,
}

impl ContinueOperationHandler {
    pub fn new(integration: Arc<dyn IntegrationGateway>) -> Self {
        Self { integration }
    }
}

#[async_trait]
impl Handler<ContinueOperation> for ContinueOperationHandler {
    async fn handle(&self, p: ContinueOperation, _ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        Ok(outcome(self.integration.continue_operation(&p.repo).await?))
    }
}

/// F-06/F-07.1: abortar y volver al estado anterior.
pub struct AbortOperationHandler {
    integration: Arc<dyn IntegrationGateway>,
}

impl AbortOperationHandler {
    pub fn new(integration: Arc<dyn IntegrationGateway>) -> Self {
        Self { integration }
    }
}

#[async_trait]
impl Handler<AbortOperation> for AbortOperationHandler {
    async fn handle(&self, p: AbortOperation, _ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        Ok(outcome(self.integration.abort_operation(&p.repo).await?))
    }
}

/// F-06/F-07.1: saltar el commit actual (solo rebase/cherry-pick/revert).
pub struct SkipOperationHandler {
    integration: Arc<dyn IntegrationGateway>,
}

impl SkipOperationHandler {
    pub fn new(integration: Arc<dyn IntegrationGateway>) -> Self {
        Self { integration }
    }
}

#[async_trait]
impl Handler<SkipOperation> for SkipOperationHandler {
    async fn handle(&self, p: SkipOperation, _ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        Ok(outcome(self.integration.skip_operation(&p.repo).await?))
    }
}

/// F-06: validación del plan de rebase para la UI (misma regla que la ejecución).
pub struct ValidateRebasePlanHandler;

#[async_trait]
impl Handler<VcValidateRebasePlan> for ValidateRebasePlanHandler {
    async fn handle(&self, p: VcValidateRebasePlan, _ctx: &Ctx) -> AppResult<ValidationDto> {
        Ok(match plan_from_dto(&p.plan) {
            Ok(_) => ValidationDto {
                valid: true,
                error: None,
                warnings: Vec::new(),
            },
            Err(e) => ValidationDto {
                valid: false,
                error: Some(e.message),
                warnings: Vec::new(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::*;
    use futures::executor::block_on;

    use super::*;
    use crate::shared::testing::{capturing_ctx, run};
    use crate::version_control::application::fakes::{
        FakeBranches, FakeIntegration, FakeWorkingTree,
    };
    use crate::version_control::application::ports::RepoStatus;

    fn status(branch: &str, files: Vec<arka_contract::FileChangeDto>) -> RepoStatus {
        RepoStatus {
            branch: Some(branch.into()),
            head: Some("abc".into()),
            files,
            ..Default::default()
        }
    }

    fn dirty() -> arka_contract::FileChangeDto {
        arka_contract::FileChangeDto {
            path: "a.txt".into(),
            original_path: None,
            index: FileState::Unmodified,
            worktree: FileState::Modified,
        }
    }

    fn base_integration() -> Arc<FakeIntegration> {
        Arc::new(FakeIntegration::default())
    }

    #[test]
    fn f_06_el_merge_preview_valida_ramas_y_proyecta_el_dto() {
        let mut fake = FakeIntegration::default();
        fake.preview.commits = vec![MergeCommitDto {
            hash: "a".into(),
            short_hash: "a".into(),
            summary: "uno".into(),
            author_name: "Ana".into(),
        }];
        let integration = Arc::new(fake);
        let handler = MergePreviewHandler::new(integration);
        let dto = run(
            &handler,
            VcMergePreview {
                repo: "/r".into(),
                source: "feature".into(),
                target: "main".into(),
            },
        )
        .unwrap();
        assert_eq!(dto.source, "feature");
        assert_eq!(dto.commits.len(), 1);
        let e = block_on(handler.handle(
            VcMergePreview {
                repo: "/r".into(),
                source: "-x".into(),
                target: "main".into(),
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "merge.invalid-source");
        let e = block_on(handler.handle(
            VcMergePreview {
                repo: "/r".into(),
                source: "a".into(),
                target: "a".into(),
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "merge.same-branch");
    }

    #[test]
    fn f_06_el_merge_cambia_al_destino_solo_si_el_arbol_esta_limpio() {
        let integration = base_integration();
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().branch = Some("main".into());
        let branches = Arc::new(FakeBranches::default());
        let handler = MergeHandler::new(integration.clone(), wt.clone(), branches.clone());
        let out = run(
            &handler,
            Merge {
                repo: "/r".into(),
                source: "feature".into(),
                target: "develop".into(),
                strategy: MergeStrategyDto::NoFf,
            },
        )
        .unwrap();
        assert!(!out.in_progress);
        assert_eq!(branches.calls(), ["checkout:develop"]);
        assert_eq!(integration.merges.lock().unwrap().len(), 1);

        // Árbol sucio: no se cambia de rama ni se mergea.
        *wt.current.lock().unwrap() = status("main", vec![dirty()]);
        let e = block_on(handler.handle(
            Merge {
                repo: "/r".into(),
                source: "feature".into(),
                target: "develop".into(),
                strategy: MergeStrategyDto::NoFf,
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "integration.dirty");
        assert_eq!(branches.calls(), ["checkout:develop"]);
    }

    #[test]
    fn f_06_el_merge_se_niega_con_otra_operacion_en_curso() {
        let integration = base_integration();
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().operation = Some(RepoOperation::Merge);
        let handler = MergeHandler::new(integration, wt, Arc::new(FakeBranches::default()));
        let e = block_on(handler.handle(
            Merge {
                repo: "/r".into(),
                source: "a".into(),
                target: "main".into(),
                strategy: MergeStrategyDto::FfOnly,
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "integration.busy");
    }

    #[test]
    fn f_06_el_rebase_valida_el_plan_antes_de_ejecutar() {
        let integration = base_integration();
        let wt = Arc::new(FakeWorkingTree::new());
        let handler = RebaseHandler::new(integration.clone(), wt.clone());
        let e = block_on(handler.handle(
            Rebase {
                repo: "/r".into(),
                upstream: "origin/main".into(),
                plan: vec![RebasePlanStepDto {
                    hash: "a".into(),
                    action: RebaseActionDto::Squash,
                    message: None,
                }],
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "rebase.no-previous");
        assert!(integration.rebases.lock().unwrap().is_empty());

        *wt.current.lock().unwrap() = status("main", vec![dirty()]);
        let e = block_on(handler.handle(
            Rebase {
                repo: "/r".into(),
                upstream: "origin/main".into(),
                plan: vec![RebasePlanStepDto {
                    hash: "a".into(),
                    action: RebaseActionDto::Pick,
                    message: None,
                }],
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "integration.dirty");
    }

    #[test]
    fn f_06_rebase_detached_y_preview() {
        let integration = Arc::new(FakeIntegration {
            rebase_commits: vec![RebaseCommitDto {
                hash: "a".into(),
                short_hash: "a".into(),
                summary: "uno".into(),
                author_name: "Ana".into(),
                author_email: "a@x".into(),
                date: "2026-01-01".into(),
                message: "uno".into(),
            }],
            ..Default::default()
        });
        let preview = run(
            &RebasePreviewHandler::new(integration.clone()),
            VcRebasePreview {
                repo: "/r".into(),
                upstream: "main".into(),
            },
        )
        .unwrap();
        assert_eq!(preview.commits.len(), 1);

        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().branch = None;
        let handler = RebaseHandler::new(integration, wt);
        let e = block_on(handler.handle(
            Rebase {
                repo: "/r".into(),
                upstream: "main".into(),
                plan: vec![RebasePlanStepDto {
                    hash: "a".into(),
                    action: RebaseActionDto::Pick,
                    message: None,
                }],
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "rebase.detached");
    }

    #[test]
    fn f_06_cherry_pick_exige_commits_y_arbol_limpio() {
        let integration = base_integration();
        let wt = Arc::new(FakeWorkingTree::new());
        let handler = CherryPickHandler::new(integration.clone(), wt.clone());
        let e = block_on(handler.handle(
            CherryPick {
                repo: "/r".into(),
                hashes: vec![],
                no_commit: false,
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "integration.no-commits");

        *wt.current.lock().unwrap() = status("main", vec![dirty()]);
        let e = block_on(handler.handle(
            CherryPick {
                repo: "/r".into(),
                hashes: vec!["abc".into()],
                no_commit: false,
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "integration.dirty");

        *wt.current.lock().unwrap() = status("main", vec![]);
        let out = run(
            &handler,
            CherryPick {
                repo: "/r".into(),
                hashes: vec!["abc".into()],
                no_commit: true,
            },
        )
        .unwrap();
        assert!(!out.in_progress);
        assert_eq!(integration.cherry_picks.lock().unwrap()[0], "abc:true");
    }

    #[test]
    fn f_06_revert_y_reset_delegan_el_tipo_y_el_mensaje() {
        let integration = base_integration();
        let wt = Arc::new(FakeWorkingTree::new());
        let revert = RevertHandler::new(integration.clone(), wt.clone());
        run(
            &revert,
            Revert {
                repo: "/r".into(),
                hashes: vec!["abc".into()],
                no_commit: false,
                message: Some("  Revertir abc  ".into()),
            },
        )
        .unwrap();
        assert_eq!(
            integration.reverts.lock().unwrap()[0],
            "abc:false:Revertir abc"
        );

        let reset = ResetHandler::new(integration.clone(), wt.clone());
        let out = run(
            &reset,
            Reset {
                repo: "/r".into(),
                target: "HEAD~2".into(),
                kind: ResetKindDto::Hard,
            },
        )
        .unwrap();
        assert!(!out.in_progress);
        assert_eq!(integration.resets.lock().unwrap()[0], "HEAD~2:hard");

        let e = block_on(reset.handle(
            Reset {
                repo: "/r".into(),
                target: String::new(),
                kind: ResetKindDto::Soft,
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "reset.invalid-target");
    }

    #[test]
    fn f_06_322_las_refs_con_espacios_delante_no_cuelan_opciones_de_git() {
        let integration = base_integration();
        let wt = Arc::new(FakeWorkingTree::new());
        let branches = Arc::new(FakeBranches::default());
        let code = |r: AppResult<OperationOutcomeDto>| r.unwrap_err().code;
        for bad in [" -f", "\t--force", "\n--hard"] {
            let e = block_on(MergePreviewHandler::new(integration.clone()).handle(
                VcMergePreview {
                    repo: "/r".into(),
                    source: "feature".into(),
                    target: bad.into(),
                },
                &Ctx::default(),
            ))
            .unwrap_err();
            assert_eq!(e.code, "merge.invalid-target", "{bad:?}");
            let merge = MergeHandler::new(integration.clone(), wt.clone(), branches.clone());
            let merge = |source: &str, target: &str| {
                block_on(merge.handle(
                    Merge {
                        repo: "/r".into(),
                        source: source.into(),
                        target: target.into(),
                        strategy: MergeStrategyDto::NoFf,
                    },
                    &Ctx::default(),
                ))
            };
            assert_eq!(code(merge(bad, "main")), "merge.invalid-source", "{bad:?}");
            assert_eq!(
                code(merge("feature", bad)),
                "merge.invalid-target",
                "{bad:?}"
            );
            let e = block_on(RebasePreviewHandler::new(integration.clone()).handle(
                VcRebasePreview {
                    repo: "/r".into(),
                    upstream: bad.into(),
                },
                &Ctx::default(),
            ))
            .unwrap_err();
            assert_eq!(e.code, "rebase.invalid-upstream", "{bad:?}");
            let rebase = block_on(RebaseHandler::new(integration.clone(), wt.clone()).handle(
                Rebase {
                    repo: "/r".into(),
                    upstream: bad.into(),
                    plan: vec![],
                },
                &Ctx::default(),
            ));
            assert_eq!(code(rebase), "rebase.invalid-upstream", "{bad:?}");
            let pick = block_on(
                CherryPickHandler::new(integration.clone(), wt.clone()).handle(
                    CherryPick {
                        repo: "/r".into(),
                        hashes: vec![bad.into()],
                        no_commit: false,
                    },
                    &Ctx::default(),
                ),
            );
            assert_eq!(code(pick), "integration.invalid-hash", "{bad:?}");
            let revert = block_on(RevertHandler::new(integration.clone(), wt.clone()).handle(
                Revert {
                    repo: "/r".into(),
                    hashes: vec![bad.into()],
                    no_commit: false,
                    message: None,
                },
                &Ctx::default(),
            ));
            assert_eq!(code(revert), "integration.invalid-hash", "{bad:?}");
            let reset = block_on(ResetHandler::new(integration.clone(), wt.clone()).handle(
                Reset {
                    repo: "/r".into(),
                    target: bad.into(),
                    kind: ResetKindDto::Hard,
                },
                &Ctx::default(),
            ));
            assert_eq!(code(reset), "reset.invalid-target", "{bad:?}");
        }
        assert!(branches.calls().is_empty());
        assert!(integration.merges.lock().unwrap().is_empty());
        assert!(integration.rebases.lock().unwrap().is_empty());
        assert!(integration.cherry_picks.lock().unwrap().is_empty());
        assert!(integration.reverts.lock().unwrap().is_empty());
        assert!(integration.resets.lock().unwrap().is_empty());
    }

    #[test]
    fn f_06_la_validacion_del_plan_usa_la_misma_regla_que_el_dominio() {
        let handler = ValidateRebasePlanHandler;
        let ctx = Ctx::default();
        let ok = block_on(handler.handle(
            VcValidateRebasePlan {
                plan: vec![RebasePlanStepDto {
                    hash: "a".into(),
                    action: RebaseActionDto::Pick,
                    message: None,
                }],
            },
            &ctx,
        ))
        .unwrap();
        assert!(ok.valid);
        let bad = block_on(handler.handle(
            VcValidateRebasePlan {
                plan: vec![RebasePlanStepDto {
                    hash: "a".into(),
                    action: RebaseActionDto::Drop,
                    message: None,
                }],
            },
            &ctx,
        ))
        .unwrap();
        assert!(!bad.valid);
        assert!(bad.error.unwrap().contains("descartar todos"));
    }

    #[test]
    fn f_06_continuar_abortar_y_saltar_delegan_en_el_puerto() {
        let integration = base_integration();
        let ctx = Ctx::default();
        block_on(
            ContinueOperationHandler::new(integration.clone())
                .handle(ContinueOperation { repo: "/r".into() }, &ctx),
        )
        .unwrap();
        block_on(
            AbortOperationHandler::new(integration.clone())
                .handle(AbortOperation { repo: "/r".into() }, &ctx),
        )
        .unwrap();
        block_on(
            SkipOperationHandler::new(integration.clone())
                .handle(SkipOperation { repo: "/r".into() }, &ctx),
        )
        .unwrap();
        assert_eq!(
            integration.operation_calls.lock().unwrap().as_slice(),
            ["continue", "abort", "skip"]
        );
    }

    #[test]
    fn f_06_el_progreso_del_contexto_llega_al_puerto() {
        let integration = base_integration();
        let wt = Arc::new(FakeWorkingTree::new());
        let handler = CherryPickHandler::new(integration.clone(), wt);
        let (ctx, lines) = capturing_ctx();
        block_on(handler.handle(
            CherryPick {
                repo: "/r".into(),
                hashes: vec!["abc".into()],
                no_commit: false,
            },
            &ctx,
        ))
        .unwrap();
        assert!(
            lines
                .lock()
                .unwrap()
                .iter()
                .any(|l| l.contains("1 commits"))
        );
    }
}
