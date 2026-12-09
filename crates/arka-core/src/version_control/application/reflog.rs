//! F-25.3–F-25.5: diff de una entrada, commits perdidos y limpieza del reflog (un handler por mensaje).

use std::sync::Arc;

use arka_contract::{ExpireReflog, LostCommitDto, RefDiffDto, VcLostCommits, VcRefDiff};
use async_trait::async_trait;

use super::ports::RefGateway;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    REF_DIFF_MAX_BYTES, check_expire_confirmation, lost_commits, reflog_expire_arg, truncate_patch,
};

/// Hash o selector seguro para pasarlo a git como argumento.
fn safe_target(raw: &str) -> AppResult<&str> {
    let t = raw.trim();
    if t.is_empty() || t.starts_with('-') || t.chars().any(char::is_whitespace) || t.contains("..")
    {
        fail("reflog.invalid-target", "Destino no válido")
    } else {
        Ok(t)
    }
}

/// F-25.3: diff entre HEAD y una entrada del reflog (o los cambios de un commit perdido).
pub struct RefDiffQueryHandler {
    refs: Arc<dyn RefGateway>,
}

impl RefDiffQueryHandler {
    pub fn new(refs: Arc<dyn RefGateway>) -> Self {
        Self { refs }
    }
}

#[async_trait]
impl Handler<VcRefDiff> for RefDiffQueryHandler {
    async fn handle(&self, p: VcRefDiff, _ctx: &Ctx) -> AppResult<RefDiffDto> {
        let target = safe_target(&p.target)?;
        let raw = self.refs.diff_to(&p.repo, target, p.own_changes).await?;
        let (patch, truncated) = truncate_patch(&raw, REF_DIFF_MAX_BYTES);
        Ok(RefDiffDto {
            target: target.to_string(),
            patch,
            truncated,
        })
    }
}

/// F-25.4: commits que ya no alcanza ninguna referencia.
pub struct LostCommitsQueryHandler {
    refs: Arc<dyn RefGateway>,
}

impl LostCommitsQueryHandler {
    pub fn new(refs: Arc<dyn RefGateway>) -> Self {
        Self { refs }
    }
}

#[async_trait]
impl Handler<VcLostCommits> for LostCommitsQueryHandler {
    async fn handle(&self, p: VcLostCommits, _ctx: &Ctx) -> AppResult<Vec<LostCommitDto>> {
        Ok(lost_commits(self.refs.lost_commits(&p.repo).await?))
    }
}

/// F-25.5: `git reflog expire` tras la confirmación escrita.
pub struct ExpireReflogHandler {
    refs: Arc<dyn RefGateway>,
}

impl ExpireReflogHandler {
    pub fn new(refs: Arc<dyn RefGateway>) -> Self {
        Self { refs }
    }
}

#[async_trait]
impl Handler<ExpireReflog> for ExpireReflogHandler {
    async fn handle(&self, p: ExpireReflog, _ctx: &Ctx) -> AppResult<()> {
        let expire = reflog_expire_arg(p.days)?;
        check_expire_confirmation(&p.repo, &p.confirm)?;
        self.refs.expire_reflog(&p.repo, &expire).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeRefs;
    use crate::version_control::domain::UnreachableCommit;

    #[test]
    fn f_25_3_diff_de_una_entrada_valida_el_destino_y_recorta() {
        let refs = Arc::new(FakeRefs::default());
        *refs.diff.lock().unwrap() = "diff --git a/x b/x\n".into();
        let h = RefDiffQueryHandler::new(refs.clone());
        let out = run(
            &h,
            VcRefDiff {
                repo: "/r".into(),
                target: " abc123 ".into(),
                own_changes: false,
            },
        )
        .unwrap();
        assert_eq!(out.target, "abc123");
        assert_eq!(out.patch, "diff --git a/x b/x\n");
        assert!(!out.truncated);
        run(
            &h,
            VcRefDiff {
                repo: "/r".into(),
                target: "HEAD@{2}".into(),
                own_changes: true,
            },
        )
        .unwrap();
        assert_eq!(
            refs.calls(),
            vec!["diff:abc123:false", "diff:HEAD@{2}:true"]
        );
        for bad in ["", "--output=x", "a b", "a..b"] {
            let e = run(
                &h,
                VcRefDiff {
                    repo: "/r".into(),
                    target: bad.into(),
                    own_changes: false,
                },
            )
            .unwrap_err();
            assert_eq!(e.code, "reflog.invalid-target", "{bad}");
        }
        *refs.diff.lock().unwrap() = "x\n".repeat(REF_DIFF_MAX_BYTES);
        let big = run(
            &h,
            VcRefDiff {
                repo: "/r".into(),
                target: "abc".into(),
                own_changes: false,
            },
        )
        .unwrap();
        assert!(big.truncated);
        assert!(big.patch.len() <= REF_DIFF_MAX_BYTES);
    }

    #[test]
    fn f_25_4_lista_commits_perdidos_mas_recientes_primero() {
        let refs = Arc::new(FakeRefs::default());
        *refs.lost.lock().unwrap() = vec![
            UnreachableCommit {
                hash: "1111111aaa".into(),
                summary: "viejo".into(),
                author: "Ana".into(),
                date: "2026-12-01T10:00:00+01:00".into(),
            },
            UnreachableCommit {
                hash: "2222222bbb".into(),
                summary: "nuevo".into(),
                author: "Ana".into(),
                date: "2026-12-08T10:00:00+01:00".into(),
            },
        ];
        let out = run(
            &LostCommitsQueryHandler::new(refs),
            VcLostCommits { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(out[0].summary, "nuevo");
        assert_eq!(out[1].short_hash, "1111111");
    }

    #[test]
    fn f_25_5_limpiar_el_reflog_exige_confirmacion_escrita() {
        let refs = Arc::new(FakeRefs::default());
        let h = ExpireReflogHandler::new(refs.clone());
        let e = run(
            &h,
            ExpireReflog {
                repo: "/src/arka".into(),
                days: 30,
                confirm: "si".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "reflog.confirm-mismatch");
        let e = run(
            &h,
            ExpireReflog {
                repo: "/src/arka".into(),
                days: 99_999,
                confirm: "arka".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "reflog.invalid-days");
        assert!(refs.calls().is_empty());
        run(
            &h,
            ExpireReflog {
                repo: "/src/arka".into(),
                days: 0,
                confirm: "arka".into(),
            },
        )
        .unwrap();
        run(
            &h,
            ExpireReflog {
                repo: "/src/arka".into(),
                days: 90,
                confirm: "arka".into(),
            },
        )
        .unwrap();
        assert_eq!(refs.calls(), vec!["expire:now", "expire:90.days.ago"]);
    }
}
