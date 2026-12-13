//! F-25: reflog, restauración de referencias, diario de operaciones y «Deshacer».
//!
//! El diario lo alimenta [`JournaledHandler`], un decorador que envuelve los handlers de las
//! operaciones de historia (commit, reset, rebase, merge, checkout, borrado de rama y
//! restauración): toma una foto de las referencias antes y después y la guarda con el
//! `DocumentStore`. Decidir cómo deshacer es puro ([`plan_undo`]).

use std::sync::Arc;

use arka_contract::{
    Checkout, Commit, DeleteBranch, Merge, Message, OperationOutcomeDto, Rebase, ReflogEntryDto,
    Reset, RestoreRef, UndoLastOperation, UndoPlanDto, VcReflog, VcUndoPreview,
};
use async_trait::async_trait;
use chrono::SecondsFormat;

use super::ports::{BranchGateway, RefGateway, RestoreMode, WorkingTreeGateway};
use crate::shared::{AppResult, Clock, Ctx, DocumentStore, DocumentStoreExt, Handler, fail};
use crate::version_control::domain::{
    BranchName, JournalEntry, JournalOperation, OperationJournal, RefSnapshot, UndoAction,
    UndoPlan, WorkState, WorkingTreeStatus, plan_undo,
};

/// Entradas del reflog que se piden si la UI no indica otra cifra.
pub const DEFAULT_REFLOG_LIMIT: u32 = 200;

/// Mensaje cuya ejecución se registra en el diario de operaciones.
pub trait Journaled: Message {
    fn repo(&self) -> &str;
    fn operation(&self) -> JournalOperation;
    fn description(&self) -> String;
    /// Rama que se sigue además de HEAD (su hash antes y después).
    fn tracked_branch(&self) -> Option<String> {
        None
    }
    /// `false` si la operación quedó a medias (conflictos): no se registra.
    fn completed(_output: &Self::Output) -> bool {
        true
    }
}

fn finished(out: &OperationOutcomeDto) -> bool {
    !out.in_progress
}

impl Journaled for Commit {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        if self.amend {
            JournalOperation::Amend
        } else {
            JournalOperation::Commit
        }
    }
    fn description(&self) -> String {
        self.summary.clone()
    }
}

impl Journaled for Reset {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        JournalOperation::Reset
    }
    fn description(&self) -> String {
        self.target.clone()
    }
    fn completed(out: &OperationOutcomeDto) -> bool {
        finished(out)
    }
}

impl Journaled for Rebase {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        JournalOperation::Rebase
    }
    fn description(&self) -> String {
        self.upstream.clone()
    }
    fn completed(out: &OperationOutcomeDto) -> bool {
        finished(out)
    }
}

impl Journaled for Merge {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        JournalOperation::Merge
    }
    fn description(&self) -> String {
        format!("{} → {}", self.source, self.target)
    }
    fn tracked_branch(&self) -> Option<String> {
        Some(self.target.trim().to_string())
    }
    fn completed(out: &OperationOutcomeDto) -> bool {
        finished(out)
    }
}

impl Journaled for Checkout {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        JournalOperation::Checkout
    }
    fn description(&self) -> String {
        self.reference.clone()
    }
}

impl Journaled for DeleteBranch {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        JournalOperation::DeleteBranch
    }
    fn description(&self) -> String {
        self.name.clone()
    }
    fn tracked_branch(&self) -> Option<String> {
        Some(self.name.trim().to_string())
    }
}

impl Journaled for RestoreRef {
    fn repo(&self) -> &str {
        &self.repo
    }
    fn operation(&self) -> JournalOperation {
        JournalOperation::Restore
    }
    fn description(&self) -> String {
        self.target.clone()
    }
    fn tracked_branch(&self) -> Option<String> {
        self.branch
            .as_deref()
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .map(str::to_string)
    }
}

/// Decorador que registra en el diario las operaciones que cambian referencias.
///
/// Si no puede leer las referencias o guardar el diario, la operación sigue adelante: el
/// diario es una ayuda para deshacer, nunca un motivo para fallar.
pub struct JournaledHandler<H> {
    inner: H,
    refs: Arc<dyn RefGateway>,
    journal: Arc<dyn DocumentStore<OperationJournal>>,
    clock: Arc<dyn Clock>,
}

impl<H> JournaledHandler<H> {
    pub fn new(
        inner: H,
        refs: Arc<dyn RefGateway>,
        journal: Arc<dyn DocumentStore<OperationJournal>>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            inner,
            refs,
            journal,
            clock,
        }
    }
}

#[async_trait]
impl<M, H> Handler<M> for JournaledHandler<H>
where
    M: Journaled,
    H: Handler<M>,
{
    async fn handle(&self, msg: M, ctx: &Ctx) -> AppResult<M::Output> {
        let repo = msg.repo().to_string();
        let operation = msg.operation();
        let description = msg.description();
        let tracked = msg.tracked_branch();
        let before = self.refs.snapshot(&repo, tracked.as_deref()).await.ok();
        let out = self.inner.handle(msg, ctx).await?;
        if let Some(before) = before
            && M::completed(&out)
            && let Ok(after) = self.refs.snapshot(&repo, tracked.as_deref()).await
        {
            let entry = JournalEntry {
                id: 0,
                repo,
                operation,
                at: self
                    .clock
                    .now()
                    .to_rfc3339_opts(SecondsFormat::Millis, true),
                description,
                tracked_branch: tracked,
                before,
                after,
                undone: false,
            };
            if entry.changed_refs() {
                // El diario es best-effort: si falla, la operación ya se hizo.
                let _ = self
                    .journal
                    .modify(|journal| {
                        journal.record(entry);
                        Ok(())
                    })
                    .await;
            }
        }
        Ok(out)
    }
}

/// F-25.1: reflog de HEAD o de una rama.
pub struct ReflogQueryHandler {
    refs: Arc<dyn RefGateway>,
}

impl ReflogQueryHandler {
    pub fn new(refs: Arc<dyn RefGateway>) -> Self {
        Self { refs }
    }
}

#[async_trait]
impl Handler<VcReflog> for ReflogQueryHandler {
    async fn handle(&self, p: VcReflog, _ctx: &Ctx) -> AppResult<Vec<ReflogEntryDto>> {
        let reference = p.reference.as_deref().map(str::trim).unwrap_or("HEAD");
        let reference = if reference.is_empty() {
            "HEAD"
        } else {
            reference
        };
        if reference.starts_with('-') {
            return fail("vc.invalid-ref", "Referencia no válida");
        }
        let limit = p.limit.unwrap_or(DEFAULT_REFLOG_LIMIT).clamp(1, 2000);
        Ok(self
            .refs
            .reflog(&p.repo, reference, limit)
            .await?
            .iter()
            .map(|e| e.to_dto())
            .collect())
    }
}

fn safe_target(raw: &str) -> AppResult<&str> {
    let t = raw.trim();
    if t.is_empty() || t.starts_with('-') || t.chars().any(char::is_whitespace) {
        fail("restore.invalid-target", "Destino no válido")
    } else {
        Ok(t)
    }
}

/// F-25.1: restaura HEAD (`reset --keep`) o una rama que no es la actual (`branch -f`).
pub struct RestoreRefHandler {
    refs: Arc<dyn RefGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
}

impl RestoreRefHandler {
    pub fn new(refs: Arc<dyn RefGateway>, working_tree: Arc<dyn WorkingTreeGateway>) -> Self {
        Self { refs, working_tree }
    }
}

#[async_trait]
impl Handler<RestoreRef> for RestoreRefHandler {
    async fn handle(&self, p: RestoreRef, _ctx: &Ctx) -> AppResult<()> {
        let target = safe_target(&p.target)?;
        let status = self.working_tree.status(&p.repo).await?;
        if status.operation.is_some() {
            return fail(
                "integration.busy",
                "Hay una operación en curso. Contínuala o abórtala antes de restaurar.",
            );
        }
        let branch = p.branch.as_deref().map(str::trim).filter(|b| !b.is_empty());
        match branch {
            Some(b) if status.branch.as_deref() != Some(b) => {
                let name = BranchName::new(b)?;
                let snap = self.refs.snapshot(&p.repo, Some(name.value())).await?;
                if snap.tracked.is_none() {
                    return fail("branch.not-found", format!("No existe la rama {b}"));
                }
                self.refs.move_branch(&p.repo, name.value(), target).await
            }
            _ => self.refs.reset_to(&p.repo, target, RestoreMode::Keep).await,
        }
    }
}

/// Lee el diario, el estado actual y calcula el plan (compartido por preview y ejecución).
async fn current_plan(
    refs: &Arc<dyn RefGateway>,
    working_tree: &Arc<dyn WorkingTreeGateway>,
    journal: &Arc<dyn DocumentStore<OperationJournal>>,
    repo: &str,
) -> AppResult<(Option<JournalEntry>, UndoPlan)> {
    let journal = journal.load().await?;
    let entry = journal.last_for(repo).cloned();
    let Some(e) = &entry else {
        return Ok((
            None,
            plan_undo(None, &RefSnapshot::default(), WorkState::default()),
        ));
    };
    let current = refs.snapshot(repo, e.tracked_branch.as_deref()).await?;
    let status = working_tree.status(repo).await?;
    let tree = WorkingTreeStatus::new(status.files);
    let work = WorkState {
        dirty: !tree.is_clean(),
        in_progress: status.operation.is_some(),
        conflicts: tree.has_conflicts(),
    };
    let plan = plan_undo(Some(e), &current, work);
    Ok((entry, plan))
}

/// F-25.2: qué haría «Deshacer» ahora mismo.
pub struct UndoPreviewHandler {
    refs: Arc<dyn RefGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
    journal: Arc<dyn DocumentStore<OperationJournal>>,
}

impl UndoPreviewHandler {
    pub fn new(
        refs: Arc<dyn RefGateway>,
        working_tree: Arc<dyn WorkingTreeGateway>,
        journal: Arc<dyn DocumentStore<OperationJournal>>,
    ) -> Self {
        Self {
            refs,
            working_tree,
            journal,
        }
    }
}

#[async_trait]
impl Handler<VcUndoPreview> for UndoPreviewHandler {
    async fn handle(&self, p: VcUndoPreview, _ctx: &Ctx) -> AppResult<UndoPlanDto> {
        let (entry, plan) =
            current_plan(&self.refs, &self.working_tree, &self.journal, &p.repo).await?;
        Ok(plan.to_dto(entry.as_ref()))
    }
}

/// F-25.2: deshace la última operación confirmada en el wizard.
pub struct UndoLastOperationHandler {
    refs: Arc<dyn RefGateway>,
    working_tree: Arc<dyn WorkingTreeGateway>,
    branches: Arc<dyn BranchGateway>,
    journal: Arc<dyn DocumentStore<OperationJournal>>,
}

impl UndoLastOperationHandler {
    pub fn new(
        refs: Arc<dyn RefGateway>,
        working_tree: Arc<dyn WorkingTreeGateway>,
        branches: Arc<dyn BranchGateway>,
        journal: Arc<dyn DocumentStore<OperationJournal>>,
    ) -> Self {
        Self {
            refs,
            working_tree,
            branches,
            journal,
        }
    }
}

#[async_trait]
impl Handler<UndoLastOperation> for UndoLastOperationHandler {
    async fn handle(&self, p: UndoLastOperation, _ctx: &Ctx) -> AppResult<()> {
        let (entry, plan) =
            current_plan(&self.refs, &self.working_tree, &self.journal, &p.repo).await?;
        let Some(entry) = entry else {
            return fail(
                "undo.nothing",
                "No hay ninguna operación de Arka que deshacer.",
            );
        };
        if entry.id != p.entry_id {
            return fail(
                "undo.stale",
                "La última operación ha cambiado. Vuelve a revisar qué se va a deshacer.",
            );
        }
        if let Some(reason) = plan.blocked {
            let code = serde_json::to_value(reason)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            return fail(
                &format!("undo.{code}"),
                "No es seguro deshacer la operación en el estado actual del repositorio.",
            );
        }
        let repo = p.repo.as_str();
        match plan.action {
            Some(UndoAction::ResetSoft { to }) => {
                self.refs.reset_to(repo, &to, RestoreMode::Soft).await?
            }
            Some(UndoAction::ResetKeep { to }) => {
                self.refs.reset_to(repo, &to, RestoreMode::Keep).await?
            }
            Some(UndoAction::Checkout { reference }) => {
                self.branches.checkout(repo, &reference).await?
            }
            Some(UndoAction::RecreateBranch { name, at }) => {
                self.branches.create(repo, &name, &at, false).await?
            }
            Some(UndoAction::MoveBranch { name, to }) => {
                self.refs.move_branch(repo, &name, &to).await?
            }
            None => return fail("undo.nothing", "No hay nada que deshacer."),
        }
        self.journal
            .modify(|journal| {
                journal.mark_undone(entry.id);
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::*;

    use super::*;
    use crate::shared::testing::run;
    use crate::shared::{FixedClock, InMemoryDocumentStore};
    use crate::version_control::application::fakes::{FakeBranches, FakeRefs, FakeWorkingTree};
    use crate::version_control::application::{CheckoutHandler, CommitHandler};

    fn journal() -> Arc<InMemoryDocumentStore<OperationJournal>> {
        Arc::new(InMemoryDocumentStore::new(OperationJournal::default()))
    }

    fn clock() -> Arc<FixedClock> {
        Arc::new(FixedClock::at("2026-12-08T10:00:00Z"))
    }

    fn staged_file() -> FileChangeDto {
        FileChangeDto {
            path: "a.txt".into(),
            original_path: None,
            index: FileState::Modified,
            worktree: FileState::Unmodified,
        }
    }

    #[test]
    fn f_25_el_decorador_registra_el_estado_previo_de_un_commit() {
        let refs = Arc::new(FakeRefs::at("main", "aaa"));
        refs.after_next_call("main", "bbb");
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files = vec![staged_file()];
        let store = journal();
        let h = JournaledHandler::new(CommitHandler::new(wt), refs.clone(), store.clone(), clock());
        run(
            &h,
            Commit {
                repo: "/r".into(),
                summary: "feat: x".into(),
                body: String::new(),
                amend: false,
                no_verify: false,
            },
        )
        .unwrap();
        let saved = futures::executor::block_on(store.load()).unwrap();
        let e = saved.last_for("/r").expect("registrado");
        assert_eq!(e.operation, JournalOperation::Commit);
        assert_eq!(e.before.head.as_deref(), Some("aaa"));
        assert_eq!(e.after.head.as_deref(), Some("bbb"));
        assert_eq!(e.at, "2026-12-08T10:00:00.000Z");
        assert_eq!(e.description, "feat: x");
    }

    #[test]
    fn f_25_no_se_registra_si_falla_o_no_cambia_nada() {
        let refs = Arc::new(FakeRefs::at("main", "aaa"));
        let store = journal();
        // Sin cambios preparados el commit falla: nada que registrar.
        let h = JournaledHandler::new(
            CommitHandler::new(Arc::new(FakeWorkingTree::new())),
            refs.clone(),
            store.clone(),
            clock(),
        );
        assert!(
            run(
                &h,
                Commit {
                    repo: "/r".into(),
                    summary: "x".into(),
                    body: String::new(),
                    amend: false,
                    no_verify: false,
                },
            )
            .is_err()
        );
        // Checkout a la misma rama: HEAD no cambia.
        let h = JournaledHandler::new(
            CheckoutHandler::new(Arc::new(FakeBranches::default())),
            refs,
            store.clone(),
            clock(),
        );
        run(
            &h,
            Checkout {
                repo: "/r".into(),
                reference: "main".into(),
            },
        )
        .unwrap();
        assert!(
            futures::executor::block_on(store.load())
                .unwrap()
                .entries
                .is_empty()
        );
    }

    fn recorded(store: &InMemoryDocumentStore<OperationJournal>, entry: JournalEntry) -> u64 {
        let mut j = futures::executor::block_on(store.load()).unwrap();
        let id = j.record(entry);
        futures::executor::block_on(store.save(&j)).unwrap();
        id
    }

    fn reset_entry() -> JournalEntry {
        JournalEntry {
            id: 0,
            repo: "/r".into(),
            operation: JournalOperation::Reset,
            at: "2026-12-08T09:00:00.000Z".into(),
            description: "HEAD~2".into(),
            tracked_branch: None,
            before: RefSnapshot {
                branch: Some("main".into()),
                head: Some("aaa1111".into()),
                tracked: None,
            },
            after: RefSnapshot {
                branch: Some("main".into()),
                head: Some("bbb2222".into()),
                tracked: None,
            },
            undone: false,
        }
    }

    #[test]
    fn f_25_la_vista_previa_propone_reset_keep_y_avisa_de_cambios_sin_commit() {
        let refs = Arc::new(FakeRefs::at("main", "bbb2222"));
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files = vec![staged_file()];
        let store = journal();
        let id = recorded(&store, reset_entry());
        let plan = run(
            &UndoPreviewHandler::new(refs, wt, store),
            VcUndoPreview { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(plan.entry.as_ref().map(|e| e.id), Some(id));
        assert_eq!(plan.action, Some(UndoActionDto::ResetKeep));
        assert_eq!(plan.command.as_deref(), Some("git reset --keep aaa1111"));
        assert_eq!(plan.warnings, vec![UndoWarningDto::DirtyTree]);
        assert_eq!(plan.blocked, None);
    }

    #[test]
    fn f_25_deshacer_ejecuta_el_plan_y_marca_la_entrada() {
        let refs = Arc::new(FakeRefs::at("main", "bbb2222"));
        let store = journal();
        let id = recorded(&store, reset_entry());
        let h = UndoLastOperationHandler::new(
            refs.clone(),
            Arc::new(FakeWorkingTree::new()),
            Arc::new(FakeBranches::default()),
            store.clone(),
        );
        run(
            &h,
            UndoLastOperation {
                repo: "/r".into(),
                entry_id: id,
            },
        )
        .unwrap();
        assert_eq!(refs.calls(), vec!["reset:keep:aaa1111"]);
        let j = futures::executor::block_on(store.load()).unwrap();
        assert!(j.last_for("/r").is_none());
        // Repetir ya no encuentra nada.
        let e = run(
            &h,
            UndoLastOperation {
                repo: "/r".into(),
                entry_id: id,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "undo.nothing");
    }

    #[test]
    fn f_25_deshacer_rechaza_un_id_obsoleto_o_un_estado_inseguro() {
        let refs = Arc::new(FakeRefs::at("main", "ccc"));
        let store = journal();
        let id = recorded(&store, reset_entry());
        let h = UndoLastOperationHandler::new(
            refs.clone(),
            Arc::new(FakeWorkingTree::new()),
            Arc::new(FakeBranches::default()),
            store,
        );
        let stale = run(
            &h,
            UndoLastOperation {
                repo: "/r".into(),
                entry_id: id + 1,
            },
        )
        .unwrap_err();
        assert_eq!(stale.code, "undo.stale");
        let moved = run(
            &h,
            UndoLastOperation {
                repo: "/r".into(),
                entry_id: id,
            },
        )
        .unwrap_err();
        assert_eq!(moved.code, "undo.head-moved");
        assert!(refs.calls().is_empty());
    }

    #[test]
    fn f_25_deshacer_un_borrado_recrea_la_rama() {
        let refs = Arc::new(FakeRefs::at("main", "aaa"));
        let store = journal();
        let mut e = reset_entry();
        e.operation = JournalOperation::DeleteBranch;
        e.tracked_branch = Some("feature/x".into());
        e.before = RefSnapshot {
            branch: Some("main".into()),
            head: Some("aaa".into()),
            tracked: Some("fff".into()),
        };
        e.after = RefSnapshot {
            branch: Some("main".into()),
            head: Some("aaa".into()),
            tracked: None,
        };
        let id = recorded(&store, e);
        let branches = Arc::new(FakeBranches::default());
        run(
            &UndoLastOperationHandler::new(
                refs,
                Arc::new(FakeWorkingTree::new()),
                branches.clone(),
                store,
            ),
            UndoLastOperation {
                repo: "/r".into(),
                entry_id: id,
            },
        )
        .unwrap();
        assert!(
            branches
                .calls()
                .iter()
                .any(|c| c.contains("feature/x") && c.contains("fff"))
        );
    }

    #[test]
    fn f_25_restaurar_head_usa_keep_y_otra_rama_usa_branch_f() {
        let refs = Arc::new(FakeRefs::at("main", "aaa"));
        refs.set_branch("dev", "ddd");
        let h = RestoreRefHandler::new(refs.clone(), Arc::new(FakeWorkingTree::new()));
        run(
            &h,
            RestoreRef {
                repo: "/r".into(),
                target: "abc1234".into(),
                branch: None,
            },
        )
        .unwrap();
        run(
            &h,
            RestoreRef {
                repo: "/r".into(),
                target: "abc1234".into(),
                branch: Some("dev".into()),
            },
        )
        .unwrap();
        run(
            &h,
            RestoreRef {
                repo: "/r".into(),
                target: "abc1234".into(),
                branch: Some("main".into()),
            },
        )
        .unwrap();
        assert_eq!(
            refs.calls(),
            vec![
                "reset:keep:abc1234",
                "branch-f:dev:abc1234",
                "reset:keep:abc1234"
            ]
        );
        let missing = run(
            &h,
            RestoreRef {
                repo: "/r".into(),
                target: "abc1234".into(),
                branch: Some("nope".into()),
            },
        )
        .unwrap_err();
        assert_eq!(missing.code, "branch.not-found");
        let invalid = run(
            &h,
            RestoreRef {
                repo: "/r".into(),
                target: "--hard".into(),
                branch: None,
            },
        )
        .unwrap_err();
        assert_eq!(invalid.code, "restore.invalid-target");
    }

    #[test]
    fn f_25_el_reflog_usa_head_por_defecto_y_limita() {
        let refs = Arc::new(FakeRefs::at("main", "aaa"));
        let h = ReflogQueryHandler::new(refs.clone());
        let out = run(
            &h,
            VcReflog {
                repo: "/r".into(),
                reference: None,
                limit: None,
            },
        )
        .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(refs.calls(), vec!["reflog:HEAD:200"]);
        let e = run(
            &h,
            VcReflog {
                repo: "/r".into(),
                reference: Some("--all".into()),
                limit: None,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "vc.invalid-ref");
    }
}
