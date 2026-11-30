//! Casos de uso de `workspace` (F-01, F-19).

use std::sync::Arc;

use arka_contract::{
    CloneRepository, InitRepository, InspectDto, OpenRepository, PathDto, ProjectSnapshotDto,
    RecentRepositoryDto, RemoveRecent, ToggleFavorite, UrlValidationDto, ValidateCloneUrl,
    WorkspaceInspect, WorkspaceRecents, WorkspaceSnapshot,
};
use async_trait::async_trait;
use chrono::SecondsFormat;

use super::ports::{CloneRequest, InitRequest, RepositoryFactory, RepositoryInspector};
use crate::shared::{AppResult, Clock, Ctx, DocumentStore, Handler, fail};
use crate::version_control::domain::BranchName;
use crate::workspace::domain::{CloneUrl, RecentRepositories, RecentRepository};

/// Persistencia de la lista de recientes.
pub type RecentsStore = dyn DocumentStore<Vec<RecentRepository>>;

impl From<RecentRepository> for RecentRepositoryDto {
    fn from(r: RecentRepository) -> Self {
        Self {
            path: r.path,
            name: r.name,
            last_opened_at: r.last_opened_at,
            favorite: r.favorite,
        }
    }
}

/// Último segmento de una ruta (acepta `/` y `\`).
fn base_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rsplit(['/', '\\']).next() {
        Some(last) if !last.is_empty() => last.to_string(),
        _ => path.to_string(),
    }
}

/// Nombre de carpeta válido en los tres sistemas operativos.
fn is_valid_dir_name(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(|c| {
            matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) <= 0x1f
        })
}

fn invalid_dir_name<T>() -> AppResult<T> {
    fail("workspace.invalid-name", "Nombre de carpeta no válido")
}

/// Registra un repo en recientes (abrir, init y clonar).
async fn remember(
    store: &RecentsStore,
    clock: &dyn Clock,
    path: &str,
) -> AppResult<RecentRepositoryDto> {
    let at = clock.now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let recents =
        RecentRepositories::from_snapshot(store.load().await?).touch(path, &base_name(path), &at);
    store.save(&recents.to_snapshot()).await?;
    let entry = recents.find(path).cloned().unwrap_or(RecentRepository {
        path: path.to_string(),
        name: base_name(path),
        last_opened_at: at,
        favorite: false,
    });
    Ok(entry.into())
}

// ─────────────── Queries ───────────────

/// F-01.5: recientes y favoritos.
pub struct RecentsQueryHandler {
    store: Arc<RecentsStore>,
}

impl RecentsQueryHandler {
    pub fn new(store: Arc<RecentsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<WorkspaceRecents> for RecentsQueryHandler {
    async fn handle(
        &self,
        _p: WorkspaceRecents,
        _ctx: &Ctx,
    ) -> AppResult<Vec<RecentRepositoryDto>> {
        let recents = RecentRepositories::from_snapshot(self.store.load().await?);
        Ok(recents.to_snapshot().into_iter().map(Into::into).collect())
    }
}

/// F-19.1: estado resumido para la tarjeta de proyecto.
pub struct SnapshotQueryHandler {
    inspector: Arc<dyn RepositoryInspector>,
}

impl SnapshotQueryHandler {
    pub fn new(inspector: Arc<dyn RepositoryInspector>) -> Self {
        Self { inspector }
    }
}

#[async_trait]
impl Handler<WorkspaceSnapshot> for SnapshotQueryHandler {
    async fn handle(&self, p: WorkspaceSnapshot, _ctx: &Ctx) -> AppResult<ProjectSnapshotDto> {
        self.inspector.snapshot(&p.path).await
    }
}

/// F-01.1: ¿es un repositorio git?
pub struct InspectQueryHandler {
    inspector: Arc<dyn RepositoryInspector>,
}

impl InspectQueryHandler {
    pub fn new(inspector: Arc<dyn RepositoryInspector>) -> Self {
        Self { inspector }
    }
}

#[async_trait]
impl Handler<WorkspaceInspect> for InspectQueryHandler {
    async fn handle(&self, p: WorkspaceInspect, _ctx: &Ctx) -> AppResult<InspectDto> {
        self.inspector.inspect(&p.path).await
    }
}

/// F-01.4: validación inline de la URL del wizard de clonado.
pub struct ValidateCloneUrlHandler;

#[async_trait]
impl Handler<ValidateCloneUrl> for ValidateCloneUrlHandler {
    async fn handle(&self, p: ValidateCloneUrl, _ctx: &Ctx) -> AppResult<UrlValidationDto> {
        Ok(match CloneUrl::new(&p.url) {
            Ok(u) => UrlValidationDto {
                valid: true,
                error: None,
                suggested_name: Some(u.suggested_directory_name()),
            },
            Err(e) => UrlValidationDto {
                valid: false,
                error: Some(e.message),
                suggested_name: None,
            },
        })
    }
}

// ─────────────── Commands ───────────────

/// F-01.1: abrir un repositorio local.
pub struct OpenRepositoryHandler {
    inspector: Arc<dyn RepositoryInspector>,
    store: Arc<RecentsStore>,
    clock: Arc<dyn Clock>,
}

impl OpenRepositoryHandler {
    pub fn new(
        inspector: Arc<dyn RepositoryInspector>,
        store: Arc<RecentsStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            inspector,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<OpenRepository> for OpenRepositoryHandler {
    async fn handle(&self, p: OpenRepository, _ctx: &Ctx) -> AppResult<RecentRepositoryDto> {
        let info = self.inspector.inspect(&p.path).await?;
        match info.root.filter(|r| info.is_repository && !r.is_empty()) {
            Some(root) => remember(self.store.as_ref(), self.clock.as_ref(), &root).await,
            None => fail(
                "workspace.not-a-repository",
                "Esta carpeta no es un repositorio git",
            ),
        }
    }
}

/// F-01.2: inicializar un repositorio nuevo.
pub struct InitRepositoryHandler {
    factory: Arc<dyn RepositoryFactory>,
    store: Arc<RecentsStore>,
    clock: Arc<dyn Clock>,
}

impl InitRepositoryHandler {
    pub fn new(
        factory: Arc<dyn RepositoryFactory>,
        store: Arc<RecentsStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            factory,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<InitRepository> for InitRepositoryHandler {
    async fn handle(&self, p: InitRepository, _ctx: &Ctx) -> AppResult<PathDto> {
        let name = p.name.trim();
        if !is_valid_dir_name(name) || name == "." || name == ".." {
            return invalid_dir_name();
        }
        let branch = BranchName::new(&p.initial_branch)?;
        let path = self.factory.join_path(&p.parent_dir, name);
        if self
            .factory
            .path_exists(&self.factory.join_path(&path, ".git"))
            .await
        {
            return fail(
                "workspace.already-repository",
                "Ya existe un repositorio en esa carpeta",
            );
        }
        let req = InitRequest {
            path: path.clone(),
            name: name.to_string(),
            initial_branch: branch.value().to_string(),
            gitignore_template: p.gitignore_template,
            license: p.license,
            with_readme: p.with_readme,
            author_name: p.author_name,
        };
        self.factory.init(req).await?;
        remember(self.store.as_ref(), self.clock.as_ref(), &path).await?;
        Ok(PathDto { path })
    }
}

/// F-01.4: clonar con progreso en streaming y cancelación.
pub struct CloneRepositoryHandler {
    factory: Arc<dyn RepositoryFactory>,
    store: Arc<RecentsStore>,
    clock: Arc<dyn Clock>,
}

impl CloneRepositoryHandler {
    pub fn new(
        factory: Arc<dyn RepositoryFactory>,
        store: Arc<RecentsStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            factory,
            store,
            clock,
        }
    }
}

#[async_trait]
impl Handler<CloneRepository> for CloneRepositoryHandler {
    async fn handle(&self, p: CloneRepository, ctx: &Ctx) -> AppResult<PathDto> {
        let url = CloneUrl::new(&p.url)?;
        let dir = match p.directory_name.trim() {
            "" => url.suggested_directory_name(),
            d => d.to_string(),
        };
        if !is_valid_dir_name(&dir) {
            return invalid_dir_name();
        }
        let branch = match p.branch.as_deref().filter(|b| !b.is_empty()) {
            Some(b) => Some(BranchName::new(b)?.value().to_string()),
            None => None,
        };
        if p.depth == Some(0) {
            return fail(
                "clone.invalid-depth",
                "La profundidad debe ser un entero positivo",
            );
        }
        let path = self.factory.join_path(&p.parent_dir, &dir);
        if self.factory.path_exists(&path).await {
            return fail(
                "clone.destination-exists",
                format!("Ya existe la carpeta {dir}. Elige otro nombre."),
            );
        }
        let req = CloneRequest {
            url: url.value().to_string(),
            path: path.clone(),
            branch,
            depth: p.depth,
        };
        self.factory.clone_repo(req, ctx).await?;
        remember(self.store.as_ref(), self.clock.as_ref(), &path).await?;
        Ok(PathDto { path })
    }
}

/// F-01.5: marcar o desmarcar favorito.
pub struct ToggleFavoriteHandler {
    store: Arc<RecentsStore>,
}

impl ToggleFavoriteHandler {
    pub fn new(store: Arc<RecentsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ToggleFavorite> for ToggleFavoriteHandler {
    async fn handle(&self, p: ToggleFavorite, _ctx: &Ctx) -> AppResult<()> {
        let next =
            RecentRepositories::from_snapshot(self.store.load().await?).toggle_favorite(&p.path);
        self.store.save(&next.to_snapshot()).await
    }
}

/// F-01.5: quitar de recientes (no borra nada del disco).
pub struct RemoveRecentHandler {
    store: Arc<RecentsStore>,
}

impl RemoveRecentHandler {
    pub fn new(store: Arc<RecentsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<RemoveRecent> for RemoveRecentHandler {
    async fn handle(&self, p: RemoveRecent, _ctx: &Ctx) -> AppResult<()> {
        let next = RecentRepositories::from_snapshot(self.store.load().await?).remove(&p.path);
        self.store.save(&next.to_snapshot()).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::shared::{DocumentStore, FixedClock, InMemoryDocumentStore};
    use crate::workspace::application::fakes::{FakeFactory, FakeInspector};
    use crate::workspace::domain::RecentRepository;
    use futures::executor::block_on;

    fn clock() -> Arc<FixedClock> {
        Arc::new(FixedClock::at("2026-11-29T10:00:00Z"))
    }

    fn store() -> Arc<InMemoryDocumentStore<Vec<RecentRepository>>> {
        Arc::new(InMemoryDocumentStore::new(vec![]))
    }

    fn init_msg(name: &str, branch: &str) -> InitRepository {
        InitRepository {
            parent_dir: "/p".into(),
            name: name.into(),
            initial_branch: branch.into(),
            gitignore_template: None,
            license: None,
            with_readme: true,
            author_name: None,
        }
    }

    fn clone_msg(url: &str, dir: &str) -> CloneRepository {
        CloneRepository {
            url: url.into(),
            parent_dir: "/p".into(),
            directory_name: dir.into(),
            branch: None,
            depth: None,
        }
    }

    fn snapshot() -> ProjectSnapshotDto {
        ProjectSnapshotDto {
            path: "/a".into(),
            name: "a".into(),
            exists: true,
            branch: Some("main".into()),
            dirty_count: 0,
            ahead: 0,
            behind: 0,
            upstream: None,
            last_commit: None,
            recent_activity: vec![],
        }
    }

    #[test]
    fn f_01_1_abrir_un_repo_lo_anade_a_recientes() {
        let mut inspector = FakeInspector::default();
        inspector.repos.insert("/r/app".into());
        let s = store();
        let out = run(
            &OpenRepositoryHandler::new(Arc::new(inspector), s.clone(), clock()),
            OpenRepository {
                path: "/r/app".into(),
            },
        )
        .unwrap();
        assert_eq!(
            out,
            RecentRepositoryDto {
                path: "/r/app".into(),
                name: "app".into(),
                last_opened_at: "2026-11-29T10:00:00.000Z".into(),
                favorite: false
            }
        );
        assert_eq!(
            run(&RecentsQueryHandler::new(s), WorkspaceRecents)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn f_01_1_abrir_una_carpeta_que_no_es_repo_devuelve_error_con_codigo() {
        let h = OpenRepositoryHandler::new(Arc::new(FakeInspector::default()), store(), clock());
        let e = run(&h, OpenRepository { path: "/x".into() }).unwrap_err();
        assert_eq!(e.code, "workspace.not-a-repository");
        assert_eq!(e.message, "Esta carpeta no es un repositorio git");
    }

    #[test]
    fn f_01_1_el_nombre_sale_del_ultimo_segmento_de_la_raiz() {
        let mut inspector = FakeInspector::default();
        inspector.repos.insert("C:\\repos\\win-app\\".into());
        let h = OpenRepositoryHandler::new(Arc::new(inspector), store(), clock());
        assert_eq!(
            run(
                &h,
                OpenRepository {
                    path: "C:\\repos\\win-app\\".into()
                }
            )
            .unwrap()
            .name,
            "win-app"
        );
    }

    #[test]
    fn f_01_2_init_valida_nombre_y_rama_y_registra_en_recientes() {
        let f = Arc::new(FakeFactory::default());
        let s = store();
        let h = InitRepositoryHandler::new(f.clone(), s.clone(), clock());
        assert_eq!(
            run(&h, init_msg("a/b", "main")).unwrap_err().code,
            "workspace.invalid-name"
        );
        assert_eq!(
            run(&h, init_msg("..", "main")).unwrap_err().code,
            "workspace.invalid-name"
        );
        assert_eq!(
            run(&h, init_msg("app", "mal rama")).unwrap_err().code,
            "branch.invalid-name"
        );
        assert_eq!(
            run(&h, init_msg(" app ", "main")).unwrap(),
            PathDto {
                path: "/p/app".into()
            }
        );
        assert_eq!(f.calls(), ["init:/p/app:main"]);
        let req = f.inits.lock().unwrap()[0].clone();
        assert_eq!((req.name.as_str(), req.with_readme), ("app", true));
        assert_eq!(block_on(s.load()).unwrap()[0].path, "/p/app");
    }

    #[test]
    fn f_01_2_init_repositorio_ya_existente_y_error_de_git() {
        let mut exists = FakeFactory::default();
        exists.existing.insert("/p/x/.git".into());
        let e = run(
            &InitRepositoryHandler::new(Arc::new(exists), store(), clock()),
            init_msg("x", "main"),
        )
        .unwrap_err();
        assert_eq!(e.code, "workspace.already-repository");
        let failing = FakeFactory {
            failure: Some(crate::shared::DomainError::new("git.failed", "x")),
            ..Default::default()
        };
        let s = store();
        let e = run(
            &InitRepositoryHandler::new(Arc::new(failing), s.clone(), clock()),
            init_msg("x", "main"),
        )
        .unwrap_err();
        assert_eq!(e.code, "git.failed");
        assert!(block_on(s.load()).unwrap().is_empty());
    }

    #[test]
    fn f_01_4_clonar_valida_url_evita_sobrescribir_y_emite_progreso() {
        let mut fake = FakeFactory::default();
        fake.existing.insert("/p/taken".into());
        let f = Arc::new(fake);
        let s = store();
        let h = CloneRepositoryHandler::new(f.clone(), s.clone(), clock());
        assert_eq!(
            run(&h, clone_msg("nope", "x")).unwrap_err().code,
            "clone.invalid-url"
        );
        let taken = run(&h, clone_msg("https://github.com/a/taken.git", "taken")).unwrap_err();
        assert_eq!(taken.code, "clone.destination-exists");
        assert_eq!(
            taken.message,
            "Ya existe la carpeta taken. Elige otro nombre."
        );
        let (ctx, chunks) = capturing_ctx();
        let ok = run_with(&h, clone_msg("https://github.com/a/app.git", ""), &ctx).unwrap();
        assert_eq!(ok.path, "/p/app");
        assert_eq!(*chunks.lock().unwrap(), ["Receiving objects: 100%"]);
        assert_eq!(f.calls(), ["clone:https://github.com/a/app.git->/p/app"]);
        assert_eq!(block_on(s.load()).unwrap()[0].path, "/p/app");
    }

    #[test]
    fn f_01_4_clone_rama_profundidad_carpeta_invalidas_y_error_de_git() {
        let f = Arc::new(FakeFactory::default());
        let h = CloneRepositoryHandler::new(f.clone(), store(), clock());
        let url = "https://github.com/a/b.git";
        let bad_branch = CloneRepository {
            branch: Some("mal rama".into()),
            ..clone_msg(url, "b")
        };
        assert_eq!(run(&h, bad_branch).unwrap_err().code, "branch.invalid-name");
        let bad_depth = CloneRepository {
            depth: Some(0),
            ..clone_msg(url, "b")
        };
        assert_eq!(run(&h, bad_depth).unwrap_err().code, "clone.invalid-depth");
        assert_eq!(
            run(&h, clone_msg(url, "a/b")).unwrap_err().code,
            "workspace.invalid-name"
        );
        assert!(f.calls().is_empty());
        let good = CloneRepository {
            branch: Some(" dev ".into()),
            depth: Some(1),
            ..clone_msg(url, "b")
        };
        run(&h, good).unwrap();
        let req = f.clones.lock().unwrap()[0].clone();
        assert_eq!((req.branch.as_deref(), req.depth), (Some("dev"), Some(1)));
        let failing = FakeFactory {
            failure: Some(crate::shared::DomainError::new("git.auth-failed", "x")),
            ..Default::default()
        };
        let e = run(
            &CloneRepositoryHandler::new(Arc::new(failing), store(), clock()),
            clone_msg(url, "b"),
        )
        .unwrap_err();
        assert_eq!(e.code, "git.auth-failed");
    }

    #[test]
    fn f_01_4_valida_urls_para_el_wizard() {
        let ok = run(
            &ValidateCloneUrlHandler,
            ValidateCloneUrl {
                url: "git@github.com:a/b.git".into(),
            },
        )
        .unwrap();
        assert_eq!(
            ok,
            UrlValidationDto {
                valid: true,
                error: None,
                suggested_name: Some("b".into())
            }
        );
        let bad = run(
            &ValidateCloneUrlHandler,
            ValidateCloneUrl { url: "nope".into() },
        )
        .unwrap();
        assert!(!bad.valid && bad.error.is_some() && bad.suggested_name.is_none());
    }

    #[test]
    fn f_19_1_inspect_y_snapshot_delegan() {
        let mut inspector = FakeInspector {
            snapshot: Some(snapshot()),
            ..Default::default()
        };
        inspector.repos.insert("/a".into());
        let i = Arc::new(inspector);
        let inspected = run(
            &InspectQueryHandler::new(i.clone()),
            WorkspaceInspect { path: "/a".into() },
        )
        .unwrap();
        assert_eq!(
            inspected,
            InspectDto {
                is_repository: true,
                root: Some("/a".into())
            }
        );
        assert_eq!(
            run(
                &SnapshotQueryHandler::new(i),
                WorkspaceSnapshot { path: "/a".into() }
            )
            .unwrap(),
            snapshot()
        );
    }

    #[test]
    fn f_01_5_favorito_y_quitar_de_recientes() {
        let s = Arc::new(InMemoryDocumentStore::new(vec![RecentRepository {
            path: "/a".into(),
            name: "a".into(),
            last_opened_at: "2026-01-01".into(),
            favorite: false,
        }]));
        run(
            &ToggleFavoriteHandler::new(s.clone()),
            ToggleFavorite { path: "/a".into() },
        )
        .unwrap();
        assert!(block_on(s.load()).unwrap()[0].favorite);
        assert!(run(&RecentsQueryHandler::new(s.clone()), WorkspaceRecents).unwrap()[0].favorite);
        run(
            &RemoveRecentHandler::new(s.clone()),
            RemoveRecent { path: "/a".into() },
        )
        .unwrap();
        assert!(block_on(s.load()).unwrap().is_empty());
    }
}
