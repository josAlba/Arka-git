//! F-40: «Rutas del worktree» — sparse checkout en cono (consultas y acciones; un handler por
//! mensaje).
//!
//! Quitar rutas o activar sparse nunca deja fuera cambios sin commit sin confirmación explícita.

use std::sync::Arc;

use arka_contract::{
    AddSparsePaths, SetSparseEnabled, SetSparsePaths, SparseCheckoutDto, SparsePreviewDto,
    VcSparseCheckout, VcSparsePreview,
};
use async_trait::async_trait;

use super::ports::SparseGateway;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    build_sparse_dto, check_sparse_confirmation, current_dirs, ensure_cone, plan_sparse_change,
    validate_cone_dirs,
};

/// Vista previa de pasar del conjunto actual a `next` (`None` = desactivar).
async fn preview(
    gateway: &dyn SparseGateway,
    repo: &str,
    next: Option<&[String]>,
) -> AppResult<SparsePreviewDto> {
    let state = gateway.state(repo).await?;
    ensure_cone(&state)?;
    let top = gateway.top_level_dirs(repo).await?;
    let dirty = gateway.dirty_paths(repo).await?;
    Ok(plan_sparse_change(current_dirs(&state), next, &top, &dirty))
}

/// F-40.2: modo del worktree, filtro parcial y carpetas incluidas.
pub struct SparseCheckoutQueryHandler {
    sparse: Arc<dyn SparseGateway>,
}

impl SparseCheckoutQueryHandler {
    pub fn new(sparse: Arc<dyn SparseGateway>) -> Self {
        Self { sparse }
    }
}

#[async_trait]
impl Handler<VcSparseCheckout> for SparseCheckoutQueryHandler {
    async fn handle(&self, p: VcSparseCheckout, _ctx: &Ctx) -> AppResult<SparseCheckoutDto> {
        let state = self.sparse.state(&p.repo).await?;
        let top = self.sparse.top_level_dirs(&p.repo).await?;
        Ok(build_sparse_dto(state, top))
    }
}

/// F-40.3: qué carpetas aparecen o desaparecen y qué cambios quedarían fuera.
pub struct SparsePreviewQueryHandler {
    sparse: Arc<dyn SparseGateway>,
}

impl SparsePreviewQueryHandler {
    pub fn new(sparse: Arc<dyn SparseGateway>) -> Self {
        Self { sparse }
    }
}

#[async_trait]
impl Handler<VcSparsePreview> for SparsePreviewQueryHandler {
    async fn handle(&self, p: VcSparsePreview, _ctx: &Ctx) -> AppResult<SparsePreviewDto> {
        let next = p.paths.as_deref().map(validate_cone_dirs).transpose()?;
        preview(self.sparse.as_ref(), &p.repo, next.as_deref()).await
    }
}

/// F-40.3: sustituye el conjunto (`set --cone`); quitar rutas con cambios exige confirmación.
pub struct SetSparsePathsHandler {
    sparse: Arc<dyn SparseGateway>,
}

impl SetSparsePathsHandler {
    pub fn new(sparse: Arc<dyn SparseGateway>) -> Self {
        Self { sparse }
    }
}

#[async_trait]
impl Handler<SetSparsePaths> for SetSparsePathsHandler {
    async fn handle(&self, p: SetSparsePaths, _ctx: &Ctx) -> AppResult<()> {
        let dirs = validate_cone_dirs(&p.paths)?;
        let plan = preview(self.sparse.as_ref(), &p.repo, Some(&dirs)).await?;
        check_sparse_confirmation(&plan, p.confirmed)?;
        self.sparse.set(&p.repo, &dirs).await
    }
}

/// F-40.3: añade carpetas (`sparse-checkout add`); no quita nada, no necesita confirmación.
pub struct AddSparsePathsHandler {
    sparse: Arc<dyn SparseGateway>,
}

impl AddSparsePathsHandler {
    pub fn new(sparse: Arc<dyn SparseGateway>) -> Self {
        Self { sparse }
    }
}

#[async_trait]
impl Handler<AddSparsePaths> for AddSparsePathsHandler {
    async fn handle(&self, p: AddSparsePaths, _ctx: &Ctx) -> AppResult<()> {
        let dirs = validate_cone_dirs(&p.paths)?;
        if dirs.is_empty() {
            return fail("sparse.invalid-path", "Indica al menos una carpeta");
        }
        let state = self.sparse.state(&p.repo).await?;
        if !state.sparse {
            return fail(
                "sparse.not-enabled",
                "Activa sparse checkout antes de añadir rutas",
            );
        }
        ensure_cone(&state)?;
        self.sparse.add(&p.repo, &dirs).await
    }
}

/// F-40.4: activa (`set --cone` vacío: como `init --cone` pero sin recuperar patrones antiguos,
/// deja solo la raíz) o desactiva (`disable`, todo vuelve).
pub struct SetSparseEnabledHandler {
    sparse: Arc<dyn SparseGateway>,
}

impl SetSparseEnabledHandler {
    pub fn new(sparse: Arc<dyn SparseGateway>) -> Self {
        Self { sparse }
    }
}

#[async_trait]
impl Handler<SetSparseEnabled> for SetSparseEnabledHandler {
    async fn handle(&self, p: SetSparseEnabled, _ctx: &Ctx) -> AppResult<()> {
        let state = self.sparse.state(&p.repo).await?;
        match (p.enabled, state.sparse) {
            (true, true) => fail("sparse.already-enabled", "Sparse checkout ya está activo"),
            (false, false) => fail("sparse.not-enabled", "Sparse checkout no está activo"),
            (true, false) => {
                let plan = preview(self.sparse.as_ref(), &p.repo, Some(&[])).await?;
                check_sparse_confirmation(&plan, p.confirmed)?;
                self.sparse.set(&p.repo, &[]).await
            }
            (false, true) => self.sparse.disable(&p.repo).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeSparse;
    use crate::version_control::domain::SparseState;
    use arka_contract::CheckoutModeDto;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn fake(sparse: bool, paths: &[&str], dirty: &[&str]) -> Arc<FakeSparse> {
        Arc::new(FakeSparse {
            state: std::sync::Mutex::new(SparseState {
                sparse,
                cone: sparse,
                partial: Some(("origin".into(), "blob:none".into())),
                paths: v(paths),
            }),
            top_level: v(&["apps", "docs", "libs"]),
            dirty: v(dirty),
            ..Default::default()
        })
    }

    #[test]
    fn f_40_2_consulta_el_modo_y_las_rutas() {
        let f = fake(true, &["apps/web", "libs"], &[]);
        let dto = run(
            &SparseCheckoutQueryHandler::new(f),
            VcSparseCheckout { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(dto.mode, CheckoutModeDto::PartialSparse);
        assert_eq!(dto.paths, v(&["apps/web", "libs"]));
        assert_eq!(dto.partial_filter.as_deref(), Some("blob:none"));
        assert_eq!(dto.top_level.len(), 3);
    }

    #[test]
    fn f_40_3_quitar_una_ruta_con_cambios_exige_confirmacion() {
        let f = fake(true, &["apps/web", "libs"], &["libs/c"]);
        let h = SetSparsePathsHandler::new(f.clone());
        let preview = run(
            &SparsePreviewQueryHandler::new(f.clone()),
            VcSparsePreview {
                repo: "/r".into(),
                paths: Some(v(&["apps/web"])),
            },
        )
        .unwrap();
        assert_eq!(preview.disappear, v(&["libs"]));
        assert_eq!(preview.at_risk, v(&["libs/c"]));
        let msg = |confirmed| SetSparsePaths {
            repo: "/r".into(),
            paths: v(&["apps/web/"]),
            confirmed,
        };
        let e = run(&h, msg(false)).unwrap_err();
        assert_eq!(e.code, "sparse.dirty-paths");
        assert!(f.calls().is_empty(), "no toca nada sin confirmar");
        run(&h, msg(true)).unwrap();
        assert_eq!(f.calls(), v(&["set:apps/web"]));
    }

    #[test]
    fn f_40_3_quitar_sin_cambios_no_pide_confirmacion_y_valida_rutas() {
        let f = fake(true, &["apps/web", "libs"], &["apps/web/a"]);
        let h = SetSparsePathsHandler::new(f.clone());
        run(
            &h,
            SetSparsePaths {
                repo: "/r".into(),
                paths: v(&["apps/web"]),
                confirmed: false,
            },
        )
        .unwrap();
        let e = run(
            &h,
            SetSparsePaths {
                repo: "/r".into(),
                paths: v(&["apps/*"]),
                confirmed: true,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "sparse.invalid-path");
    }

    #[test]
    fn f_40_3_anadir_exige_sparse_activo_y_cono() {
        let f = fake(false, &[], &[]);
        let h = AddSparsePathsHandler::new(f.clone());
        let msg = || AddSparsePaths {
            repo: "/r".into(),
            paths: v(&["docs"]),
        };
        assert_eq!(run(&h, msg()).unwrap_err().code, "sparse.not-enabled");
        let f = fake(true, &["apps"], &[]);
        run(&AddSparsePathsHandler::new(f.clone()), msg()).unwrap();
        assert_eq!(f.calls(), v(&["add:docs"]));
        f.state.lock().unwrap().cone = false;
        assert_eq!(
            run(&AddSparsePathsHandler::new(f), msg()).unwrap_err().code,
            "sparse.non-cone"
        );
    }

    #[test]
    fn f_40_4_activar_y_desactivar() {
        let f = fake(false, &[], &["libs/c"]);
        let h = SetSparseEnabledHandler::new(f.clone());
        let msg = |enabled, confirmed| SetSparseEnabled {
            repo: "/r".into(),
            enabled,
            confirmed,
        };
        assert_eq!(
            run(&h, msg(false, true)).unwrap_err().code,
            "sparse.not-enabled"
        );
        assert_eq!(
            run(&h, msg(true, false)).unwrap_err().code,
            "sparse.dirty-paths"
        );
        run(&h, msg(true, true)).unwrap();
        assert_eq!(
            run(&h, msg(true, true)).unwrap_err().code,
            "sparse.already-enabled"
        );
        // Desactivar nunca deja nada fuera: no necesita confirmación.
        run(&h, msg(false, false)).unwrap();
        assert_eq!(f.calls(), v(&["set:", "disable"]));
    }
}
