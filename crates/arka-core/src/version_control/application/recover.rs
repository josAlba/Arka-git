//! F-25.7 y F-25.8: caducidad del reflog y «Recuperar estado» (un handler por mensaje).

use crate::shared::GitRevision;
use std::sync::Arc;

use arka_contract::{
    OperationOutcomeDto, RecoverPreviewDto, RecoverState, ReflogExpiryDto, VcRecoverPreview,
    VcReflogExpiry,
};
use async_trait::async_trait;

use super::ports::{
    BranchReader, BranchWriter, IntegrationWriter, RefCompareGateway, RefGateway,
    WorkingTreeReader, progress_of,
};
use super::undo::Journaled;
use crate::shared::{AppResult, Clock, Ctx, Handler, fail};
use crate::version_control::domain::{
    BranchName, JournalOperation, RECOVER_COMMITS_LIMIT, RecoverParts, ResetKind,
    build_recover_preview, parse_compare_log, reflog_expiry, suggest_backup_branch,
    uncommitted_paths,
};

/// Hash o selector del reflog seguro para pasarlo a git.
fn safe_target(raw: &str) -> AppResult<&str> {
    GitRevision::parse(raw, "recover.invalid-target", "Estado no válido")?;
    Ok(raw.trim())
}

/// F-25.7: política de caducidad del reflog.
pub struct ReflogExpiryQueryHandler {
    refs: Arc<dyn RefGateway>,
}

impl ReflogExpiryQueryHandler {
    pub fn new(refs: Arc<dyn RefGateway>) -> Self {
        Self { refs }
    }
}

#[async_trait]
impl Handler<VcReflogExpiry> for ReflogExpiryQueryHandler {
    async fn handle(&self, p: VcReflogExpiry, _ctx: &Ctx) -> AppResult<ReflogExpiryDto> {
        let (reachable, unreachable) = self.refs.expiry_config(&p.repo).await?;
        Ok(reflog_expiry(reachable.as_deref(), unreachable.as_deref()))
    }
}

/// F-25.8: qué archivos y commits cambiarían al recuperar un estado.
pub struct RecoverPreviewQueryHandler {
    compare: Arc<dyn RefCompareGateway>,
    working_tree: Arc<dyn WorkingTreeReader>,
    branches: Arc<dyn BranchReader>,
    clock: Arc<dyn Clock>,
}

impl RecoverPreviewQueryHandler {
    pub fn new(
        compare: Arc<dyn RefCompareGateway>,
        working_tree: Arc<dyn WorkingTreeReader>,
        branches: Arc<dyn BranchReader>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            compare,
            working_tree,
            branches,
            clock,
        }
    }
}

#[async_trait]
impl Handler<VcRecoverPreview> for RecoverPreviewQueryHandler {
    async fn handle(&self, p: VcRecoverPreview, _ctx: &Ctx) -> AppResult<RecoverPreviewDto> {
        let target = safe_target(&p.target)?;
        let git = &self.compare;
        let target_hash = git.resolve(&p.repo, target).await?;
        let head_hash = git.resolve(&p.repo, "HEAD").await?;
        let status = self.working_tree.status(&p.repo).await?;
        let mut parts = RecoverParts {
            target_hash: target_hash.clone(),
            head_hash: head_hash.clone(),
            branch: status.branch.clone(),
            dirty: uncommitted_paths(&status.files),
            in_progress: status.operation.is_some(),
            ..Default::default()
        };
        if target_hash != head_hash {
            parts.files = git.changed_files(&p.repo, &head_hash, &target_hash).await?;
            let log = git
                .exclusive_log(&p.repo, &target_hash, &head_hash, RECOVER_COMMITS_LIMIT + 1)
                .await?;
            parts.log = parse_compare_log(&log);
        }
        let existing: Vec<String> = self
            .branches
            .list(&p.repo)
            .await
            .map(|b| b.local.into_iter().map(|x| x.short_name).collect())
            .unwrap_or_default();
        let stamp = self.clock.now().format("%Y%m%d-%H%M").to_string();
        parts.suggested_backup = suggest_backup_branch(status.branch.as_deref(), &stamp, &existing);
        Ok(build_recover_preview(parts))
    }
}

impl Journaled for RecoverState {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        JournalOperation::Reset
    }
    fn description(&self) -> String {
        self.target.clone()
    }
    fn reset_kind(&self) -> Option<ResetKind> {
        Some(ResetKind::from_dto(self.kind))
    }
    fn completed(out: &OperationOutcomeDto) -> bool {
        !out.in_progress
    }
}

/// F-25.8: crea la rama de seguridad (si se pide) y lleva HEAD al estado elegido.
pub struct RecoverStateHandler {
    integration: Arc<dyn IntegrationWriter>,
    working_tree: Arc<dyn WorkingTreeReader>,
    branches: Arc<dyn BranchReader>,
    branches_writer: Arc<dyn BranchWriter>,
}

impl RecoverStateHandler {
    pub fn new<T: BranchReader + BranchWriter + 'static>(
        integration: Arc<dyn IntegrationWriter>,
        working_tree: Arc<dyn WorkingTreeReader>,
        branches: Arc<T>,
    ) -> Self {
        let reader: Arc<dyn BranchReader> = branches.clone();
        let writer: Arc<dyn BranchWriter> = branches;
        Self {
            integration,
            working_tree,
            branches: reader,
            branches_writer: writer,
        }
    }
}

#[async_trait]
impl Handler<RecoverState> for RecoverStateHandler {
    async fn handle(&self, p: RecoverState, ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let target = safe_target(&p.target)?;
        let backup = match p.backup_branch.as_deref().map(str::trim) {
            Some(b) if !b.is_empty() => Some(BranchName::new(b)?),
            _ => None,
        };
        let status = self.working_tree.status(&p.repo).await?;
        if status.operation.is_some() {
            return fail(
                "integration.busy",
                "Hay una operación en curso. Contínuala o abórtala antes de recuperar un estado.",
            );
        }
        if let Some(name) = &backup {
            let branches = self.branches.list(&p.repo).await?;
            if branches.local.iter().any(|b| b.short_name == name.value()) {
                return fail(
                    "recover.backup-exists",
                    format!("Ya existe la rama {}: elige otro nombre", name.value()),
                );
            }
            ctx.emit(format!("Creando la rama de seguridad {}…", name.value()));
            self.branches_writer
                .create(&p.repo, name.value(), "HEAD", false)
                .await?;
        }
        let kind = ResetKind::from_dto(p.kind);
        ctx.emit(format!("Moviendo HEAD a {target} ({})…", kind.flag()));
        let out = self
            .integration
            .reset(
                &p.repo,
                target,
                kind,
                progress_of(ctx),
                Some(ctx.cancelled.clone()),
            )
            .await?;
        Ok(OperationOutcomeDto {
            operation: out.operation,
            in_progress: out.in_progress,
            conflicted_files: out.conflicted_files,
            message: out.message,
            branch_results: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::*;

    use super::*;
    use crate::shared::FixedClock;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::{
        FakeBranches, FakeCompare, FakeIntegration, FakeRefs, FakeWorkingTree,
    };

    fn branch(name: &str) -> BranchDto {
        BranchDto {
            name: format!("refs/heads/{name}"),
            short_name: name.into(),
            kind: BranchKind::Local,
            remote: None,
            head: "abc".into(),
            is_current: false,
            upstream: None,
            ahead: 0,
            behind: 0,
            counterpart: false,
        }
    }

    fn branches(names: &[&str]) -> Arc<FakeBranches> {
        Arc::new(FakeBranches {
            data: BranchesDto {
                local: names.iter().map(|n| branch(n)).collect(),
                remote: Vec::new(),
                tags: Vec::new(),
                remotes: Vec::new(),
            },
            ..Default::default()
        })
    }

    #[test]
    fn f_25_7_lee_la_politica_de_caducidad() {
        let refs = Arc::new(FakeRefs::default());
        *refs.expiry.lock().unwrap() = (None, Some("never".into()));
        let out = run(
            &ReflogExpiryQueryHandler::new(refs),
            VcReflogExpiry { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(out.reachable.days, Some(90));
        assert!(out.reachable.is_default);
        assert!(out.unreachable.never);
    }

    #[test]
    fn f_25_8_la_vista_previa_compara_head_con_el_estado() {
        let mut refs = std::collections::HashMap::new();
        refs.insert("HEAD".to_string(), "2222222bbbb".to_string());
        refs.insert("HEAD@{2}".to_string(), "1111111aaaa".to_string());
        let compare = Arc::new(FakeCompare {
            refs,
            log: "\x1e>\x1f2222222bbbb\x1f2222222\x1fAna\x1fa@x\x1f2026-12-08T10:00:00+01:00\x1ffeat: nuevo\n"
                .into(),
            files: vec![CommitFileDto {
                path: "a.rs".into(),
                original_path: None,
                status: "M".into(),
                additions: 1,
                deletions: 3,
            }],
            ..Default::default()
        });
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files = vec![FileChangeDto {
            path: "sucio.rs".into(),
            original_path: None,
            index: FileState::Unmodified,
            worktree: FileState::Modified,
        }];
        let h = RecoverPreviewQueryHandler::new(
            compare.clone(),
            wt,
            branches(&["main", "backup/main-20261209-1530"]),
            Arc::new(FixedClock::at("2026-12-09T15:30:00Z")),
        );
        let out = run(
            &h,
            VcRecoverPreview {
                repo: "/r".into(),
                target: " HEAD@{2} ".into(),
            },
        )
        .unwrap();
        assert_eq!(out.target, "1111111aaaa");
        assert_eq!(out.head, "2222222bbbb");
        assert_eq!(out.leaving.len(), 1);
        assert_eq!(out.leaving[0].summary, "feat: nuevo");
        assert!(out.returning.is_empty());
        assert_eq!(out.files[0].deletions, 3);
        assert_eq!(out.dirty, vec!["sucio.rs"]);
        assert_eq!(out.branch.as_deref(), Some("main"));
        assert_eq!(out.suggested_backup, "backup/main-20261209-1530-2");
        assert_eq!(
            compare.calls(),
            vec![
                "files:2222222bbbb..1111111aaaa",
                format!(
                    "log:1111111aaaa...2222222bbbb:{}",
                    RECOVER_COMMITS_LIMIT + 1
                )
                .as_str()
            ]
        );
        let e = run(
            &h,
            VcRecoverPreview {
                repo: "/r".into(),
                target: "--hard".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "recover.invalid-target");
    }

    #[test]
    fn f_25_8_recuperar_crea_la_rama_de_seguridad_y_hace_el_reset() {
        let integration = Arc::new(FakeIntegration::default());
        let b = branches(&["main"]);
        let h = RecoverStateHandler::new(
            integration.clone(),
            Arc::new(FakeWorkingTree::new()),
            b.clone(),
        );
        run(
            &h,
            RecoverState {
                repo: "/r".into(),
                target: "abc123".into(),
                kind: ResetKindDto::Hard,
                backup_branch: Some(" backup/main-1 ".into()),
            },
        )
        .unwrap();
        assert_eq!(b.calls(), vec!["create:backup/main-1:HEAD:false"]);
        assert_eq!(*integration.resets.lock().unwrap(), vec!["abc123:hard"]);

        run(
            &h,
            RecoverState {
                repo: "/r".into(),
                target: "abc123".into(),
                kind: ResetKindDto::Soft,
                backup_branch: None,
            },
        )
        .unwrap();
        assert_eq!(b.calls().len(), 1, "sin rama de seguridad no se crea nada");
    }

    #[test]
    fn f_25_8_recuperar_valida_rama_destino_y_operacion_en_curso() {
        let integration = Arc::new(FakeIntegration::default());
        let wt = Arc::new(FakeWorkingTree::new());
        let h = RecoverStateHandler::new(integration.clone(), wt.clone(), branches(&["main"]));
        let msg = |backup: Option<&str>, target: &str| RecoverState {
            repo: "/r".into(),
            target: target.into(),
            kind: ResetKindDto::Mixed,
            backup_branch: backup.map(str::to_string),
        };
        assert_eq!(
            run(&h, msg(Some("main"), "abc")).unwrap_err().code,
            "recover.backup-exists"
        );
        assert!(run(&h, msg(Some("mal nombre"), "abc")).is_err());
        assert_eq!(
            run(&h, msg(None, "a..b")).unwrap_err().code,
            "recover.invalid-target"
        );
        wt.current.lock().unwrap().operation = Some(RepoOperation::Rebase);
        assert_eq!(
            run(&h, msg(None, "abc")).unwrap_err().code,
            "integration.busy"
        );
        assert!(integration.resets.lock().unwrap().is_empty());
    }
}
