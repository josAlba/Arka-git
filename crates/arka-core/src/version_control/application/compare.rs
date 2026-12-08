//! F-30: comparar dos ramas, tags o commits (un handler por mensaje).

use std::sync::Arc;

use arka_contract::{RefsComparisonDto, VcCompareFileDiff, VcCompareRefs};
use async_trait::async_trait;

use super::ports::RefCompareGateway;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    COMPARE_COMMIT_LIMIT, ComparisonParts, build_comparison, parse_merge_base,
};

/// Ref escrita por el usuario: no vacía, sin espacios, sin aspecto de opción ni de rango.
fn safe_ref(raw: &str) -> AppResult<&str> {
    let r = raw.trim();
    if r.is_empty()
        || r.starts_with('-')
        || r.contains("..")
        || r.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return fail(
            "compare.invalid-ref",
            format!("Referencia no válida: {raw}"),
        );
    }
    Ok(r)
}

/// Ruta relativa del diff: no vacía, sin `..`, absoluta ni con aspecto de opción.
fn safe_path(raw: &str) -> AppResult<&str> {
    let p = raw.trim();
    if p.is_empty()
        || p.starts_with('-')
        || p.starts_with('/')
        || p.contains('\0')
        || p.split('/').any(|seg| seg == "..")
    {
        return fail("compare.invalid-path", format!("Ruta no válida: {raw}"));
    }
    Ok(p)
}

/// F-30: resumen y diff agregado de `base...comparada`.
pub struct CompareRefsQueryHandler {
    compare: Arc<dyn RefCompareGateway>,
}

impl CompareRefsQueryHandler {
    pub fn new(compare: Arc<dyn RefCompareGateway>) -> Self {
        Self { compare }
    }
}

#[async_trait]
impl Handler<VcCompareRefs> for CompareRefsQueryHandler {
    async fn handle(&self, p: VcCompareRefs, _ctx: &Ctx) -> AppResult<RefsComparisonDto> {
        let base = safe_ref(&p.base)?;
        let compared = safe_ref(&p.compared)?;
        let git = &self.compare;
        let base_hash = git.resolve(&p.repo, base).await?;
        let compared_hash = git.resolve(&p.repo, compared).await?;
        let mut parts = ComparisonParts {
            base: base.to_string(),
            compared: compared.to_string(),
            base_hash: base_hash.clone(),
            compared_hash: compared_hash.clone(),
            ..Default::default()
        };
        if base_hash != compared_hash {
            parts.counts = git
                .left_right_count(&p.repo, &base_hash, &compared_hash)
                .await?;
            parts.merge_base = git.merge_base(&p.repo, &base_hash, &compared_hash).await?;
            parts.log = git
                .exclusive_log(
                    &p.repo,
                    &base_hash,
                    &compared_hash,
                    COMPARE_COMMIT_LIMIT + 1,
                )
                .await?;
            let merge_base = parse_merge_base(&parts.merge_base);
            // Sin ancestro común el diff agregado es directo entre las dos puntas.
            let from = merge_base.as_deref().unwrap_or(&base_hash);
            parts.files = git.changed_files(&p.repo, from, &compared_hash).await?;
            if let Some(mb) = merge_base.as_deref() {
                parts.base_paths = git.changed_paths(&p.repo, mb, &base_hash).await?;
            }
        }
        build_comparison(parts)
    }
}

/// F-30: diff de un archivo en la comparación (desde el merge base hasta la comparada).
pub struct CompareFileDiffQueryHandler {
    compare: Arc<dyn RefCompareGateway>,
}

impl CompareFileDiffQueryHandler {
    pub fn new(compare: Arc<dyn RefCompareGateway>) -> Self {
        Self { compare }
    }
}

#[async_trait]
impl Handler<VcCompareFileDiff> for CompareFileDiffQueryHandler {
    async fn handle(&self, p: VcCompareFileDiff, _ctx: &Ctx) -> AppResult<String> {
        let base = safe_ref(&p.base)?;
        let compared = safe_ref(&p.compared)?;
        let path = safe_path(&p.path)?;
        let git = &self.compare;
        let base_hash = git.resolve(&p.repo, base).await?;
        let compared_hash = git.resolve(&p.repo, compared).await?;
        let merge_base =
            parse_merge_base(&git.merge_base(&p.repo, &base_hash, &compared_hash).await?);
        let from = merge_base.as_deref().unwrap_or(&base_hash);
        git.file_diff(&p.repo, from, &compared_hash, path).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arka_contract::*;

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeCompare;

    const MB: &str = "1111111111111111111111111111111111111111";

    fn fake() -> FakeCompare {
        FakeCompare {
            refs: HashMap::from([
                ("main".to_string(), "b".repeat(40)),
                ("feature/x".to_string(), "c".repeat(40)),
                ("v1.0".to_string(), "b".repeat(40)),
            ]),
            counts: "1\t1\n".into(),
            merge_base: format!("{MB}\n"),
            log: "\x1e>\x1faaaaaaaa\x1faaaaaaa\x1fAna\x1fana@x\x1f2026-01-01T00:00:00Z\x1ffeat: x\n\nsrc/a.rs\n\x1e<\x1fdddddddd\x1fddddddd\x1fLuis\x1fluis@x\x1f2026-01-01T00:00:00Z\x1ffix: y\n".into(),
            files: vec![CommitFileDto {
                path: "src/a.rs".into(),
                original_path: None,
                status: "M".into(),
                additions: 2,
                deletions: 0,
            }],
            base_paths: vec!["src/a.rs".into()],
            diff: "diff --git a/src/a.rs b/src/a.rs\n".into(),
            ..Default::default()
        }
    }

    fn compare(base: &str, compared: &str) -> VcCompareRefs {
        VcCompareRefs {
            repo: "/r".into(),
            base: base.into(),
            compared: compared.into(),
        }
    }

    #[test]
    fn f_30_compara_una_rama_divergida_desde_el_merge_base() {
        let git = Arc::new(fake());
        let dto = run(
            &CompareRefsQueryHandler::new(git.clone()),
            compare("main", "feature/x"),
        )
        .unwrap();
        assert_eq!(dto.state, CompareStateDto::Diverged);
        assert_eq!(dto.merge_base.as_deref(), Some(MB));
        assert_eq!(dto.ahead_commits[0].summary, "feat: x");
        assert_eq!(dto.behind_commits[0].author_name, "Luis");
        assert_eq!(dto.base_paths, vec!["src/a.rs"]);
        let b = "b".repeat(40);
        let c = "c".repeat(40);
        assert_eq!(
            git.calls(),
            vec![
                format!("count:{b}...{c}"),
                format!("merge-base:{b} {c}"),
                format!("log:{b}...{c}:{}", COMPARE_COMMIT_LIMIT + 1),
                format!("files:{MB}..{c}"),
                format!("paths:{MB}..{b}"),
            ]
        );
    }

    #[test]
    fn f_30_sin_ancestro_comun_compara_las_puntas_directamente() {
        let git = Arc::new(FakeCompare {
            merge_base: String::new(),
            ..fake()
        });
        let dto = run(
            &CompareRefsQueryHandler::new(git.clone()),
            compare("main", "feature/x"),
        )
        .unwrap();
        assert_eq!(dto.merge_base, None);
        let b = "b".repeat(40);
        let c = "c".repeat(40);
        assert!(git.calls().contains(&format!("files:{b}..{c}")));
        assert!(!git.calls().iter().any(|c| c.starts_with("paths:")));
    }

    #[test]
    fn f_30_dos_refs_al_mismo_commit_son_iguales_sin_llamar_a_git() {
        let git = Arc::new(fake());
        let dto = run(
            &CompareRefsQueryHandler::new(git.clone()),
            compare("main", "v1.0"),
        )
        .unwrap();
        assert_eq!(dto.state, CompareStateDto::Identical);
        assert!(git.calls().is_empty());
    }

    #[test]
    fn f_30_rechaza_refs_peligrosas_o_desconocidas() {
        let git = Arc::new(fake());
        for bad in ["", "-x", "--output=/tmp/x", "a b", "main..feature/x"] {
            let err = run(
                &CompareRefsQueryHandler::new(git.clone()),
                compare(bad, "main"),
            )
            .unwrap_err();
            assert_eq!(err.code, "compare.invalid-ref", "{bad:?}");
        }
        let err = run(
            &CompareRefsQueryHandler::new(git.clone()),
            compare("main", "no-existe"),
        )
        .unwrap_err();
        assert_eq!(err.code, "compare.unknown-ref");
    }

    #[test]
    fn f_30_el_diff_de_un_archivo_va_del_merge_base_a_la_comparada() {
        let git = Arc::new(fake());
        let diff = run(
            &CompareFileDiffQueryHandler::new(git.clone()),
            VcCompareFileDiff {
                repo: "/r".into(),
                base: "main".into(),
                compared: "feature/x".into(),
                path: "src/a.rs".into(),
            },
        )
        .unwrap();
        assert!(diff.starts_with("diff --git"));
        let c = "c".repeat(40);
        assert!(git.calls().contains(&format!("diff:{MB}..{c}:src/a.rs")));
    }

    #[test]
    fn f_30_el_diff_rechaza_rutas_peligrosas() {
        let git = Arc::new(fake());
        for bad in ["", "-p", "/etc/passwd", "../x", "a/../../x"] {
            let err = run(
                &CompareFileDiffQueryHandler::new(git.clone()),
                VcCompareFileDiff {
                    repo: "/r".into(),
                    base: "main".into(),
                    compared: "feature/x".into(),
                    path: bad.into(),
                },
            )
            .unwrap_err();
            assert_eq!(err.code, "compare.invalid-path", "{bad:?}");
        }
    }
}
