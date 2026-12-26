//! F-05 (#407): resumen y borrado en lote de ramas locales.
//!
//! Un handler por mensaje. El borrado intenta cada rama aunque falle otra y devuelve un
//! resultado por rama; la rama actual y las extraídas en un worktree se omiten con aviso.

use std::sync::Arc;

use arka_contract::{
    BranchDeletePreviewDto, BranchDeletePreviewEntryDto, BranchDeleteResultDto,
    BranchDeleteSkipDto, BranchDeleteStatusDto, DeleteBranches, OperationOutcomeDto,
    VcBranchDeletePreview,
};
use async_trait::async_trait;

use super::ports::{BranchReader, BranchWriter, WorktreeReader};
use crate::shared::{AppResult, Ctx, DomainError, Handler, fail};
use crate::version_control::domain::{
    BranchDeleteSkip, BranchDeleteState, BranchName, dedupe_branch_names, plan_branch_delete,
};

fn skip_dto(skip: BranchDeleteSkip) -> BranchDeleteSkipDto {
    match skip {
        BranchDeleteSkip::Current => BranchDeleteSkipDto::Current,
        BranchDeleteSkip::Worktree => BranchDeleteSkipDto::Worktree,
        BranchDeleteSkip::NotFound => BranchDeleteSkipDto::NotFound,
    }
}

async fn load_states(
    branches: &Arc<dyn BranchReader>,
    worktrees: &Arc<dyn WorktreeReader>,
    repo: &str,
    names: &[String],
) -> AppResult<(Vec<BranchDeleteState>, Vec<Option<DomainError>>)> {
    let list = branches.list(repo).await?;
    let worktree_list = worktrees.list(repo).await.unwrap_or_default();
    // Si no se puede saber, ninguna consta como mergeada: borrar pedirá confirmación.
    let merged_branches = worktrees.merged_branches(repo).await.unwrap_or_default();
    let mut states = Vec::with_capacity(names.len());
    let mut invalid = Vec::with_capacity(names.len());
    for raw in names {
        let valid = BranchName::new(raw);
        let found = valid
            .as_ref()
            .ok()
            .and_then(|name| list.local.iter().find(|b| b.short_name == name.value()));
        let worktree_paths = worktree_list
            .iter()
            .filter(|w| w.branch.as_deref() == Some(raw.as_str()))
            .map(|w| w.path.clone())
            .collect::<Vec<_>>();
        let merged = found.is_some_and(|b| merged_branches.contains(&b.short_name));
        invalid.push(valid.err());
        states.push(BranchDeleteState {
            name: raw.clone(),
            exists: found.is_some(),
            is_current: found.is_some_and(|b| b.is_current),
            merged,
            head: found.map(|b| b.head.clone()).unwrap_or_default(),
            ahead: found.map_or(0, |b| b.ahead),
            upstream: found.and_then(|b| b.upstream.clone()),
            worktree_paths,
        });
    }
    Ok((states, invalid))
}

/// F-05 (#407): resumen de las ramas seleccionadas antes de borrarlas en lote.
pub struct BranchDeletePreviewHandler {
    branches: Arc<dyn BranchReader>,
    worktrees: Arc<dyn WorktreeReader>,
}

impl BranchDeletePreviewHandler {
    pub fn new(branches: Arc<dyn BranchReader>, worktrees: Arc<dyn WorktreeReader>) -> Self {
        Self {
            branches,
            worktrees,
        }
    }
}

#[async_trait]
impl Handler<VcBranchDeletePreview> for BranchDeletePreviewHandler {
    async fn handle(
        &self,
        p: VcBranchDeletePreview,
        _ctx: &Ctx,
    ) -> AppResult<BranchDeletePreviewDto> {
        let names = dedupe_branch_names(&p.names);
        let (states, _) = load_states(&self.branches, &self.worktrees, &p.repo, &names).await?;
        Ok(BranchDeletePreviewDto {
            entries: plan_branch_delete(states)
                .into_iter()
                .map(|entry| {
                    let needs_force = entry.needs_force();
                    BranchDeletePreviewEntryDto {
                        name: entry.state.name,
                        exists: entry.state.exists,
                        is_current: entry.state.is_current,
                        merged: entry.state.merged,
                        head: entry.state.head,
                        ahead: entry.state.ahead,
                        upstream: entry.state.upstream,
                        worktree_paths: entry.state.worktree_paths,
                        skip: entry.skip.map(skip_dto),
                        needs_force,
                    }
                })
                .collect(),
        })
    }
}

/// F-05 (#407): borra varias ramas locales y devuelve un resultado por rama.
pub struct DeleteBranchesHandler {
    branches: Arc<dyn BranchReader>,
    writer: Arc<dyn BranchWriter>,
    worktrees: Arc<dyn WorktreeReader>,
}

impl DeleteBranchesHandler {
    pub fn new<T: BranchReader + BranchWriter + 'static>(
        branches: Arc<T>,
        worktrees: Arc<dyn WorktreeReader>,
    ) -> Self {
        let reader: Arc<dyn BranchReader> = branches.clone();
        let writer: Arc<dyn BranchWriter> = branches;
        Self {
            branches: reader,
            writer,
            worktrees,
        }
    }
}

fn failed(name: &str, e: &DomainError) -> BranchDeleteResultDto {
    BranchDeleteResultDto {
        name: name.to_string(),
        status: BranchDeleteStatusDto::Failed,
        code: Some(e.code.clone()),
        message: Some(e.message.clone()),
        worktree_paths: Vec::new(),
    }
}

fn skipped(
    name: &str,
    skip: BranchDeleteSkip,
    worktree_paths: Vec<String>,
) -> BranchDeleteResultDto {
    let (code, message) = match skip {
        BranchDeleteSkip::Current => (
            "branch.delete-current",
            "No puedes borrar la rama en la que estás. Cambia a otra primero.".to_string(),
        ),
        BranchDeleteSkip::Worktree => (
            "branch.delete-worktree",
            format!(
                "La rama {name} está extraída en un worktree; ciérralo o cambia de rama allí antes de borrarla."
            ),
        ),
        BranchDeleteSkip::NotFound => ("branch.not-found", format!("La rama {name} ya no existe.")),
    };
    BranchDeleteResultDto {
        name: name.to_string(),
        status: BranchDeleteStatusDto::Skipped,
        code: Some(code.to_string()),
        message: Some(message),
        worktree_paths,
    }
}

#[async_trait]
impl Handler<DeleteBranches> for DeleteBranchesHandler {
    async fn handle(&self, p: DeleteBranches, _ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let names = dedupe_branch_names(&p.names);
        if names.is_empty() {
            return fail("branch.none", "No hay ramas seleccionadas");
        }
        let (states, invalid) =
            load_states(&self.branches, &self.worktrees, &p.repo, &names).await?;
        let mut out = Vec::with_capacity(names.len());
        for (entry, invalid) in plan_branch_delete(states).into_iter().zip(invalid) {
            let name = entry.state.name.clone();
            if let Some(e) = invalid {
                out.push(failed(&name, &e));
                continue;
            }
            if let Some(skip) = entry.skip {
                out.push(skipped(&name, skip, entry.state.worktree_paths));
                continue;
            }
            match self.writer.delete(&p.repo, &name, p.force).await {
                Ok(()) => out.push(BranchDeleteResultDto {
                    name,
                    status: BranchDeleteStatusDto::Deleted,
                    code: None,
                    message: None,
                    worktree_paths: Vec::new(),
                }),
                Err(e) => out.push(failed(&name, &e)),
            }
        }
        let deleted = out
            .iter()
            .filter(|r| r.status == BranchDeleteStatusDto::Deleted)
            .count();
        let skipped = out
            .iter()
            .filter(|r| r.status == BranchDeleteStatusDto::Skipped)
            .count();
        let failed = out
            .iter()
            .filter(|r| r.status == BranchDeleteStatusDto::Failed)
            .count();
        Ok(OperationOutcomeDto {
            operation: None,
            in_progress: false,
            conflicted_files: Vec::new(),
            message: format!(
                "Se borraron {deleted} ramas; {skipped} omitidas y {failed} con error"
            ),
            branch_results: out,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::{BranchDto, BranchKind, BranchesDto};

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::{FakeBranches, FakeWorktrees};
    use crate::version_control::domain::Worktree;

    fn local(name: &str, current: bool, ahead: u32) -> BranchDto {
        BranchDto {
            name: format!("refs/heads/{name}"),
            short_name: name.into(),
            kind: BranchKind::Local,
            remote: None,
            head: "a".repeat(40),
            is_current: current,
            upstream: None,
            ahead,
            behind: 0,
            counterpart: false,
        }
    }

    fn worktree(path: &str, branch: &str) -> Worktree {
        Worktree {
            path: path.into(),
            head: "a".repeat(40),
            branch: Some(branch.into()),
            is_main: false,
            is_locked: false,
            lock_reason: None,
            is_prunable: false,
            prunable_reason: None,
            is_detached: false,
        }
    }

    fn fake_branches() -> Arc<FakeBranches> {
        Arc::new(FakeBranches {
            data: BranchesDto {
                local: vec![
                    local("main", true, 1),
                    local("feature/a", false, 0),
                    local("feature/b", false, 2),
                    local("feature/wt", false, 0),
                ],
                ..Default::default()
            },
            ..Default::default()
        })
    }

    fn fake_worktrees() -> Arc<FakeWorktrees> {
        Arc::new(FakeWorktrees {
            items: vec![worktree("/r.wt", "feature/wt")],
            merged_branches: vec!["main".into(), "feature/a".into()],
            ..Default::default()
        })
    }

    #[test]
    fn f_05_preview_marca_actual_worktree_sin_fusionar_y_sin_subir() {
        let branches = fake_branches();
        let worktrees = fake_worktrees();
        let h = BranchDeletePreviewHandler::new(branches, worktrees);
        let out = run(
            &h,
            VcBranchDeletePreview {
                repo: "/r".into(),
                names: vec![
                    "main".into(),
                    "feature/a".into(),
                    "feature/b".into(),
                    "feature/wt".into(),
                    "feature/no".into(),
                    "feature/a".into(),
                ],
            },
        )
        .unwrap();
        assert_eq!(out.entries.len(), 5);
        assert_eq!(out.entries[0].skip, Some(BranchDeleteSkipDto::Current));
        assert_eq!(out.entries[0].ahead, 1);
        assert!(!out.entries[0].needs_force);
        assert_eq!(out.entries[1].skip, None);
        assert!(out.entries[1].merged);
        assert_eq!(out.entries[2].skip, None);
        assert!(!out.entries[2].merged);
        assert!(out.entries[2].needs_force);
        assert_eq!(out.entries[2].ahead, 2);
        assert_eq!(out.entries[3].skip, Some(BranchDeleteSkipDto::Worktree));
        assert_eq!(out.entries[3].worktree_paths, ["/r.wt"]);
        assert_eq!(out.entries[4].skip, Some(BranchDeleteSkipDto::NotFound));
    }

    #[test]
    fn f_05_borrado_en_lote_omite_actual_y_worktree_y_sigue_si_una_falla() {
        let branches = Arc::new(FakeBranches {
            data: fake_branches().data.clone(),
            delete_failures: vec!["feature/b".into()],
            ..Default::default()
        });
        let worktrees = fake_worktrees();
        let h = DeleteBranchesHandler::new(branches.clone(), worktrees);
        let out = run(
            &h,
            DeleteBranches {
                repo: "/r".into(),
                names: vec![
                    "main".into(),
                    "feature/a".into(),
                    "feature/b".into(),
                    "feature/wt".into(),
                    "feature/a..b".into(),
                ],
                force: false,
            },
        )
        .unwrap();
        let out = out.branch_results;
        let statuses: Vec<_> = out.iter().map(|r| (r.name.as_str(), r.status)).collect();
        assert_eq!(
            statuses,
            vec![
                ("main", BranchDeleteStatusDto::Skipped),
                ("feature/a", BranchDeleteStatusDto::Deleted),
                ("feature/b", BranchDeleteStatusDto::Failed),
                ("feature/wt", BranchDeleteStatusDto::Skipped),
                ("feature/a..b", BranchDeleteStatusDto::Failed),
            ]
        );
        assert_eq!(out[0].code.as_deref(), Some("branch.delete-current"));
        assert_eq!(out[2].code.as_deref(), Some("git.branch-not-merged"));
        assert_eq!(out[3].code.as_deref(), Some("branch.delete-worktree"));
        assert_eq!(out[3].worktree_paths, ["/r.wt"]);
        assert_eq!(out[4].code.as_deref(), Some("branch.invalid-name"));
        assert_eq!(
            branches.calls(),
            ["delete:feature/a:false", "delete:feature/b:false"]
        );
    }

    #[test]
    fn f_05_forzar_llega_al_writer_y_lista_vacia_es_error() {
        let branches = fake_branches();
        let h = DeleteBranchesHandler::new(branches.clone(), fake_worktrees());
        let out = run(
            &h,
            DeleteBranches {
                repo: "/r".into(),
                names: vec!["feature/b".into()],
                force: true,
            },
        )
        .unwrap();
        assert_eq!(out.branch_results[0].status, BranchDeleteStatusDto::Deleted);
        assert_eq!(branches.calls(), ["delete:feature/b:true"]);

        let e = run(
            &h,
            DeleteBranches {
                repo: "/r".into(),
                names: vec!["  ".into()],
                force: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "branch.none");
    }

    #[test]
    fn f_05_la_vista_previa_del_lote_consulta_las_ramas_mergeadas_una_sola_vez() {
        let worktrees = fake_worktrees();
        let preview = run(
            &BranchDeletePreviewHandler::new(fake_branches(), worktrees.clone()),
            VcBranchDeletePreview {
                repo: "/r".into(),
                names: vec!["feature/a".into(), "feature/b".into(), "feature/wt".into()],
            },
        )
        .unwrap();
        let merged: Vec<bool> = preview.entries.iter().map(|e| e.merged).collect();
        assert_eq!(merged, [true, false, false]);
        assert_eq!(*worktrees.merged_queries.lock().unwrap(), 1);
    }
}
