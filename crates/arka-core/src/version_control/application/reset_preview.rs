//! F-06 (#279): vista previa del wizard de reset («ver antes de hacer»).

use std::sync::Arc;

use arka_contract::{ResetPreviewDto, VcResetPreview};
use async_trait::async_trait;

use super::integration::reference;
use super::ports::{CommitHistoryReader, RefCompareGateway, WorkingTreeGateway};
use crate::shared::{AppResult, Ctx, Handler};
use crate::version_control::domain::{
    RECOVER_COMMITS_LIMIT, ResetParts, build_reset_preview, parse_compare_log, uncommitted_paths,
};

/// F-06 (#279): resuelve el destino del reset y calcula qué commits salen y qué cambios hay.
pub struct ResetPreviewQueryHandler {
    compare: Arc<dyn RefCompareGateway>,
    history: Arc<dyn CommitHistoryReader>,
    working_tree: Arc<dyn WorkingTreeGateway>,
}

impl ResetPreviewQueryHandler {
    pub fn new(
        compare: Arc<dyn RefCompareGateway>,
        history: Arc<dyn CommitHistoryReader>,
        working_tree: Arc<dyn WorkingTreeGateway>,
    ) -> Self {
        Self {
            compare,
            history,
            working_tree,
        }
    }
}

#[async_trait]
impl Handler<VcResetPreview> for ResetPreviewQueryHandler {
    async fn handle(&self, p: VcResetPreview, _ctx: &Ctx) -> AppResult<ResetPreviewDto> {
        let target = reference(&p.target, "reset.invalid-target", "Destino no válido")?;
        let target_hash = self.compare.resolve(&p.repo, target).await?;
        let head_hash = self.compare.resolve(&p.repo, "HEAD").await?;
        let target_summary = self
            .history
            .commit_detail(&p.repo, &target_hash)
            .await?
            .summary;
        let status = self.working_tree.status(&p.repo).await?;
        let log = if target_hash == head_hash {
            Default::default()
        } else {
            let raw = self
                .compare
                .exclusive_log(&p.repo, &target_hash, &head_hash, RECOVER_COMMITS_LIMIT + 1)
                .await?;
            parse_compare_log(&raw)
        };
        Ok(build_reset_preview(ResetParts {
            target_hash,
            target_summary,
            head_hash,
            branch: status.branch,
            log,
            uncommitted: uncommitted_paths(&status.files),
            in_progress: status.operation.is_some(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arka_contract::*;

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::{FakeCompare, FakeHistory, FakeWorkingTree};

    fn detail(hash: &str, summary: &str) -> CommitDetailDto {
        CommitDetailDto {
            hash: hash.into(),
            parents: Vec::new(),
            summary: summary.into(),
            body: String::new(),
            author_name: "Ana".into(),
            author_email: "a@x".into(),
            author_date: "2026-12-08T10:00:00+01:00".into(),
            committer_name: "Ana".into(),
            committer_date: "2026-12-08T10:00:00+01:00".into(),
            files: Vec::new(),
        }
    }

    fn handler(
        refs: &[(&str, &str)],
        log: &str,
    ) -> (
        ResetPreviewQueryHandler,
        Arc<FakeCompare>,
        Arc<FakeWorkingTree>,
    ) {
        let compare = Arc::new(FakeCompare {
            refs: refs
                .iter()
                .map(|(r, h)| (r.to_string(), h.to_string()))
                .collect(),
            log: log.into(),
            ..Default::default()
        });
        let mut details = HashMap::new();
        for (_, hash) in refs {
            details.insert(hash.to_string(), detail(hash, &format!("asunto {hash}")));
        }
        let history = Arc::new(FakeHistory {
            details,
            ..FakeHistory::new()
        });
        let wt = Arc::new(FakeWorkingTree::new());
        (
            ResetPreviewQueryHandler::new(compare.clone(), history, wt.clone()),
            compare,
            wt,
        )
    }

    #[test]
    fn f_06_279_la_vista_previa_del_reset_resuelve_head_1_y_lista_commits_y_cambios() {
        let (h, compare, wt) = handler(
            &[("HEAD", "2222222bbbb"), ("HEAD~1", "1111111aaaa")],
            "\x1e>\x1f2222222bbbb\x1f2222222\x1fAna\x1fa@x\x1f2026-12-08T10:00:00+01:00\x1ffeat: nuevo\n",
        );
        wt.current.lock().unwrap().files = vec![FileChangeDto {
            path: "sucio.rs".into(),
            original_path: None,
            index: FileState::Unmodified,
            worktree: FileState::Modified,
        }];
        let out = run(
            &h,
            VcResetPreview {
                repo: "/r".into(),
                target: " HEAD~1 ".into(),
            },
        )
        .unwrap();
        assert_eq!(out.target, "1111111aaaa");
        assert_eq!(out.short_target, "1111111");
        assert_eq!(out.target_summary, "asunto 1111111aaaa");
        assert_eq!(out.head, "2222222bbbb");
        assert_eq!(out.branch.as_deref(), Some("main"));
        assert_eq!(out.leaving.len(), 1);
        assert_eq!(out.leaving[0].summary, "feat: nuevo");
        assert!(out.entering.is_empty());
        assert_eq!(out.uncommitted, vec!["sucio.rs"]);
        assert!(!out.in_progress);
        assert_eq!(
            compare.calls(),
            vec![format!(
                "log:1111111aaaa...2222222bbbb:{}",
                RECOVER_COMMITS_LIMIT + 1
            )]
        );
    }

    #[test]
    fn f_06_279_el_reset_a_head_no_consulta_el_log_y_avisa_de_operacion_en_curso() {
        let (h, compare, wt) = handler(&[("HEAD", "2222222bbbb")], "");
        wt.current.lock().unwrap().operation = Some(RepoOperation::Merge);
        let out = run(
            &h,
            VcResetPreview {
                repo: "/r".into(),
                target: "HEAD".into(),
            },
        )
        .unwrap();
        assert!(out.same_as_head);
        assert!(out.in_progress);
        assert!(compare.calls().is_empty());
    }

    #[test]
    fn f_06_279_rechaza_destinos_no_validos_o_desconocidos() {
        let (h, _, _) = handler(&[("HEAD", "2222222bbbb")], "");
        for bad in ["", "  ", "--hard"] {
            let e = run(
                &h,
                VcResetPreview {
                    repo: "/r".into(),
                    target: bad.into(),
                },
            )
            .unwrap_err();
            assert_eq!(e.code, "reset.invalid-target");
        }
        let e = run(
            &h,
            VcResetPreview {
                repo: "/r".into(),
                target: "nope".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "compare.unknown-ref");
    }
}
