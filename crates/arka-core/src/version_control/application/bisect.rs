//! F-35: bisect guiado (un handler por mensaje).

use std::sync::Arc;

use arka_contract::{
    BisectCheckDto, BisectStateDto, FileState, MarkBisect, ResetBisect, StartBisect, VcBisectCheck,
    VcBisectState,
};
use async_trait::async_trait;

use super::ports::{BisectGateway, WorkingTreeGateway};
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{BisectParts, build_bisect_state, estimate_steps};

/// Ref escrita por el usuario: no vacía, sin espacios ni aspecto de opción o rango.
fn safe_ref(raw: &str) -> AppResult<&str> {
    let r = raw.trim();
    if r.is_empty()
        || r.starts_with('-')
        || r.contains("..")
        || r.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return fail("bisect.invalid-ref", format!("Referencia no válida: {raw}"));
    }
    Ok(r)
}

/// Resuelve y valida el par bueno/malo: hashes y si el bueno es ancestro del malo.
async fn resolve_pair(
    git: &dyn BisectGateway,
    repo: &str,
    good: &str,
    bad: &str,
) -> AppResult<(String, String, bool)> {
    let good = git.resolve(repo, safe_ref(good)?).await?;
    let bad = git.resolve(repo, safe_ref(bad)?).await?;
    let ancestor = good != bad && git.is_ancestor(repo, &good, &bad).await?;
    Ok((good, bad, ancestor))
}

async fn require_active(git: &dyn BisectGateway, repo: &str) -> AppResult<()> {
    if git.log(repo).await?.is_none() {
        return fail("bisect.not-active", "No hay ningún bisect en curso.");
    }
    Ok(())
}

/// F-35: estado del bisect en curso (`active: false` si no hay ninguno).
pub struct BisectStateQueryHandler {
    git: Arc<dyn BisectGateway>,
}

impl BisectStateQueryHandler {
    pub fn new(git: Arc<dyn BisectGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<VcBisectState> for BisectStateQueryHandler {
    async fn handle(&self, p: VcBisectState, _ctx: &Ctx) -> AppResult<BisectStateDto> {
        let git = &self.git;
        let Some(log) = git.log(&p.repo).await? else {
            return Ok(BisectStateDto::default());
        };
        let parsed = crate::version_control::domain::parse_bisect_log(&log);
        let mut parts = BisectParts {
            original_head: git.original_head(&p.repo).await?,
            head: git.describe(&p.repo, "HEAD").await?,
            ..Default::default()
        };
        if let Some(first) = &parsed.first_bad {
            parts.first_bad = git.describe(&p.repo, first).await?;
        } else if let Some(bad) = parsed.bad.as_deref().filter(|_| !parsed.good.is_empty()) {
            parts.range = git.range(&p.repo, bad, &parsed.good).await?;
        }
        parts.log = log;
        Ok(build_bisect_state(parts))
    }
}

/// F-35: valida el par del wizard (resuelve refs, ancestro y estimación).
pub struct BisectCheckQueryHandler {
    git: Arc<dyn BisectGateway>,
}

impl BisectCheckQueryHandler {
    pub fn new(git: Arc<dyn BisectGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<VcBisectCheck> for BisectCheckQueryHandler {
    async fn handle(&self, p: VcBisectCheck, _ctx: &Ctx) -> AppResult<BisectCheckDto> {
        let (good_hash, bad_hash, good_is_ancestor) =
            resolve_pair(self.git.as_ref(), &p.repo, &p.good, &p.bad).await?;
        let candidates = if good_is_ancestor {
            self.git
                .count_range(&p.repo, &good_hash, &bad_hash)
                .await?
                .saturating_sub(1)
        } else {
            0
        };
        Ok(BisectCheckDto {
            good_hash,
            bad_hash,
            good_is_ancestor,
            candidates,
            steps: estimate_steps(candidates),
        })
    }
}

/// F-35: empieza el bisect (árbol limpio, sin otra operación ni otro bisect en curso).
pub struct StartBisectHandler {
    git: Arc<dyn BisectGateway>,
    wt: Arc<dyn WorkingTreeGateway>,
}

impl StartBisectHandler {
    pub fn new(git: Arc<dyn BisectGateway>, wt: Arc<dyn WorkingTreeGateway>) -> Self {
        Self { git, wt }
    }
}

#[async_trait]
impl Handler<StartBisect> for StartBisectHandler {
    async fn handle(&self, p: StartBisect, _ctx: &Ctx) -> AppResult<()> {
        if self.git.log(&p.repo).await?.is_some() {
            return fail(
                "bisect.active",
                "Ya hay un bisect en curso. Termínalo o abórtalo antes de empezar otro.",
            );
        }
        let status = self.wt.status(&p.repo).await?;
        if status.operation.is_some() {
            return fail(
                "integration.busy",
                "Hay una operación en curso. Contínuala o abórtala antes de empezar el bisect.",
            );
        }
        if status
            .files
            .iter()
            .any(|f| !matches!(f.worktree, FileState::Untracked | FileState::Ignored))
        {
            return fail(
                "integration.dirty",
                "Tienes cambios sin commit. Guárdalos o descártalos antes de empezar el bisect.",
            );
        }
        let (good, bad, ancestor) =
            resolve_pair(self.git.as_ref(), &p.repo, &p.good, &p.bad).await?;
        if !ancestor {
            return fail(
                "bisect.not-ancestor",
                "El commit bueno debe ser un ancestro del commit malo.",
            );
        }
        self.git.start(&p.repo, &bad, &good).await
    }
}

/// F-35: marca el candidato actual como bueno, malo o saltado.
pub struct MarkBisectHandler {
    git: Arc<dyn BisectGateway>,
}

impl MarkBisectHandler {
    pub fn new(git: Arc<dyn BisectGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<MarkBisect> for MarkBisectHandler {
    async fn handle(&self, p: MarkBisect, _ctx: &Ctx) -> AppResult<()> {
        require_active(self.git.as_ref(), &p.repo).await?;
        self.git.mark(&p.repo, p.verdict).await
    }
}

/// F-35: termina o aborta el bisect y vuelve al HEAD previo.
pub struct ResetBisectHandler {
    git: Arc<dyn BisectGateway>,
}

impl ResetBisectHandler {
    pub fn new(git: Arc<dyn BisectGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<ResetBisect> for ResetBisectHandler {
    async fn handle(&self, p: ResetBisect, _ctx: &Ctx) -> AppResult<()> {
        require_active(self.git.as_ref(), &p.repo).await?;
        self.git.reset(&p.repo).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arka_contract::*;

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::{FakeBisect, FakeWorkingTree};

    fn good() -> String {
        "1".repeat(40)
    }
    fn bad() -> String {
        "8".repeat(40)
    }

    fn commit(hash: &str, summary: &str) -> String {
        format!(
            "{hash}\x1f{}\x1fAna\x1f2026-01-01T00:00:00+00:00\x1f{summary}\n",
            &hash[..7]
        )
    }

    fn fake() -> FakeBisect {
        FakeBisect {
            refs: HashMap::from([
                ("v1".to_string(), good()),
                ("HEAD".to_string(), bad()),
                ("main".to_string(), bad()),
            ]),
            ancestry: vec![(good(), bad())],
            count: 7,
            original_head: Some("main".into()),
            ..Default::default()
        }
    }

    fn start(
        repo_git: Arc<FakeBisect>,
        wt: Arc<FakeWorkingTree>,
        g: &str,
        b: &str,
    ) -> AppResult<()> {
        let h = StartBisectHandler::new(repo_git, wt);
        run(
            &h,
            StartBisect {
                repo: "/r".into(),
                good: g.into(),
                bad: b.into(),
            },
        )
    }

    #[test]
    fn f_35_check_resuelve_valida_ancestro_y_estima() {
        let git = Arc::new(fake());
        let h = BisectCheckQueryHandler::new(git.clone());
        let out = run(
            &h,
            VcBisectCheck {
                repo: "/r".into(),
                good: "v1".into(),
                bad: "HEAD".into(),
            },
        )
        .unwrap();
        assert!(out.good_is_ancestor);
        assert_eq!(out.candidates, 6);
        assert_eq!(out.steps, estimate_steps(6));
        let reversed = run(
            &h,
            VcBisectCheck {
                repo: "/r".into(),
                good: "HEAD".into(),
                bad: "v1".into(),
            },
        )
        .unwrap();
        assert!(!reversed.good_is_ancestor);
        assert_eq!(reversed.candidates, 0);
        let err = run(
            &h,
            VcBisectCheck {
                repo: "/r".into(),
                good: "--evil".into(),
                bad: "HEAD".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "bisect.invalid-ref");
    }

    #[test]
    fn f_35_start_ejecuta_bisect_start_malo_bueno() {
        let git = Arc::new(fake());
        start(git.clone(), Arc::new(FakeWorkingTree::new()), "v1", "HEAD").unwrap();
        assert_eq!(git.calls(), vec![format!("start:{} {}", bad(), good())]);
    }

    #[test]
    fn f_35_start_rechaza_si_el_bueno_no_es_ancestro() {
        let git = Arc::new(fake());
        let err = start(git.clone(), Arc::new(FakeWorkingTree::new()), "HEAD", "v1").unwrap_err();
        assert_eq!(err.code, "bisect.not-ancestor");
        let err = start(
            git.clone(),
            Arc::new(FakeWorkingTree::new()),
            "main",
            "HEAD",
        )
        .unwrap_err();
        assert_eq!(err.code, "bisect.not-ancestor");
        assert!(git.calls().is_empty());
    }

    #[test]
    fn f_35_start_exige_arbol_limpio_y_sin_otro_bisect() {
        let wt = Arc::new(FakeWorkingTree::new());
        wt.current.lock().unwrap().files = vec![FileChangeDto {
            path: "a".into(),
            original_path: None,
            index: FileState::Unmodified,
            worktree: FileState::Modified,
        }];
        let err = start(Arc::new(fake()), wt.clone(), "v1", "HEAD").unwrap_err();
        assert_eq!(err.code, "integration.dirty");
        // Los archivos sin seguimiento no bloquean.
        wt.current.lock().unwrap().files = vec![FileChangeDto {
            path: "nuevo".into(),
            original_path: None,
            index: FileState::Untracked,
            worktree: FileState::Untracked,
        }];
        start(Arc::new(fake()), wt.clone(), "v1", "HEAD").unwrap();
        wt.current.lock().unwrap().files.clear();
        wt.current.lock().unwrap().operation = Some(RepoOperation::Merge);
        let err = start(Arc::new(fake()), wt.clone(), "v1", "HEAD").unwrap_err();
        assert_eq!(err.code, "integration.busy");
        wt.current.lock().unwrap().operation = None;
        let git = Arc::new(fake());
        *git.log.lock().unwrap() = Some(String::new());
        let err = start(git, wt, "v1", "HEAD").unwrap_err();
        assert_eq!(err.code, "bisect.active");
    }

    #[test]
    fn f_35_estado_inactivo_sin_bisect() {
        let h = BisectStateQueryHandler::new(Arc::new(fake()));
        let out = run(&h, VcBisectState { repo: "/r".into() }).unwrap();
        assert!(!out.active);
    }

    #[test]
    fn f_35_estado_en_curso_con_candidato_rango_y_log() {
        let mut git = fake();
        *git.log.lock().unwrap() =
            Some(format!("# bad: [{}] c8\n# good: [{}] c1\n", bad(), good()));
        let current = "4".repeat(40);
        git.commits.insert("HEAD".into(), commit(&current, "c4"));
        git.range = [
            commit(&bad(), "c8"),
            commit(&"5".repeat(40), "c5"),
            commit(&current, "c4"),
        ]
        .concat();
        let git = Arc::new(git);
        let h = BisectStateQueryHandler::new(git.clone());
        let out = run(&h, VcBisectState { repo: "/r".into() }).unwrap();
        assert!(out.active);
        assert_eq!(out.original_head.as_deref(), Some("main"));
        assert_eq!(out.current.unwrap().summary, "c4");
        assert_eq!(out.remaining, 2);
        assert_eq!(out.log.len(), 2);
        assert_eq!(git.calls(), vec![format!("range:{}^{}", bad(), good())]);
    }

    #[test]
    fn f_35_estado_terminado_describe_el_culpable() {
        let mut git = fake();
        let culprit = "5".repeat(40);
        *git.log.lock().unwrap() = Some(format!(
            "# bad: [{}] c8\n# good: [{}] c1\n# first bad commit: [{culprit}] c5\n",
            bad(),
            good()
        ));
        git.commits.insert(culprit.clone(), commit(&culprit, "c5"));
        let git = Arc::new(git);
        let out = run(
            &BisectStateQueryHandler::new(git.clone()),
            VcBisectState { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(out.first_bad.unwrap().summary, "c5");
        assert!(out.current.is_none());
        assert!(git.calls().is_empty(), "sin rango cuando ya terminó");
    }

    #[test]
    fn f_35_marcar_y_resetear_exigen_bisect_en_curso() {
        let git = Arc::new(fake());
        let mark = MarkBisectHandler::new(git.clone());
        let reset = ResetBisectHandler::new(git.clone());
        let msg = || MarkBisect {
            repo: "/r".into(),
            verdict: BisectVerdictDto::Skip,
        };
        assert_eq!(run(&mark, msg()).unwrap_err().code, "bisect.not-active");
        assert_eq!(
            run(&reset, ResetBisect { repo: "/r".into() })
                .unwrap_err()
                .code,
            "bisect.not-active"
        );
        *git.log.lock().unwrap() = Some(String::new());
        run(&mark, msg()).unwrap();
        run(&reset, ResetBisect { repo: "/r".into() }).unwrap();
        assert_eq!(git.calls(), vec!["mark:Skip".to_string(), "reset".into()]);
    }
}
