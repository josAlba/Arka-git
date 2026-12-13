//! F-24: handlers de conexiones SSH, explorador, búsqueda, clonado y estado remotos.

use std::sync::Arc;

use arka_contract::{
    AddSshRepositories, DeleteSshConnection, PathDto, RemoteDirectoryDto, RemoteRepoStatusDto,
    RemoveSshRepository, SaveSshConnection, ScanFolderResultDto, ScannedRepositoryDto,
    SshCloneRepository, SshConnectionDto, SshConnections, SshFindRepositories, SshListDirectory,
    SshProbeDto, SshRepositories, SshRepositoryDto, SshRepositoryStatus, TestSshConnection,
};
use async_trait::async_trait;

use super::ports::{
    RemoteCloneRequest, SshConnectionsStore, SshGateway, SshIdGenerator, SshRepositoriesStore,
};
use crate::shared::{AppResult, Ctx, DocumentStoreExt, Handler, fail};
use crate::ssh::domain::{
    self, RemotePath, SCAN_LIMIT, SshConnection, add_repositories, clamp_depth, remote_shell,
    validate_dir_name,
};
use crate::version_control::domain::BranchName;
use crate::workspace::domain::CloneUrl;

/// Conexión guardada por id o `ssh.connection-not-found`.
pub async fn find_connection(store: &SshConnectionsStore, id: &str) -> AppResult<SshConnection> {
    match store.load().await?.into_iter().find(|c| c.id == id) {
        Some(c) => Ok(c),
        None => fail(
            "ssh.connection-not-found",
            "La conexión SSH ya no existe; vuelve a crearla",
        ),
    }
}

/// F-24.1: conexiones guardadas.
pub struct SshConnectionsHandler {
    store: Arc<SshConnectionsStore>,
}

impl SshConnectionsHandler {
    pub fn new(store: Arc<SshConnectionsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<SshConnections> for SshConnectionsHandler {
    async fn handle(&self, _: SshConnections, _ctx: &Ctx) -> AppResult<Vec<SshConnectionDto>> {
        Ok(self
            .store
            .load()
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

/// F-24.1: alta o edición de una conexión (valida antes de guardar).
pub struct SaveSshConnectionHandler {
    store: Arc<SshConnectionsStore>,
    ids: Arc<dyn SshIdGenerator>,
}

impl SaveSshConnectionHandler {
    pub fn new(store: Arc<SshConnectionsStore>, ids: Arc<dyn SshIdGenerator>) -> Self {
        Self { store, ids }
    }
}

#[async_trait]
impl Handler<SaveSshConnection> for SaveSshConnectionHandler {
    async fn handle(&self, msg: SaveSshConnection, _ctx: &Ctx) -> AppResult<SshConnectionDto> {
        let new_id = msg.id.is_none().then(|| self.ids.next_id());
        let connection = self
            .store
            .modify(|list| match (&msg.id, new_id) {
                (Some(id), _) => {
                    let Some(slot) = list.iter_mut().find(|c| &c.id == id) else {
                        return fail("ssh.connection-not-found", "La conexión SSH ya no existe");
                    };
                    let updated = SshConnection::from_input(id.clone(), &msg.connection)?;
                    *slot = updated.clone();
                    Ok(updated)
                }
                (None, id) => {
                    let created =
                        SshConnection::from_input(id.unwrap_or_default(), &msg.connection)?;
                    list.push(created.clone());
                    Ok(created)
                }
            })
            .await?;
        Ok(connection.into())
    }
}

/// F-24.1: borra la conexión y olvida sus repositorios remotos.
pub struct DeleteSshConnectionHandler {
    store: Arc<SshConnectionsStore>,
    repos: Arc<SshRepositoriesStore>,
}

impl DeleteSshConnectionHandler {
    pub fn new(store: Arc<SshConnectionsStore>, repos: Arc<SshRepositoriesStore>) -> Self {
        Self { store, repos }
    }
}

#[async_trait]
impl Handler<DeleteSshConnection> for DeleteSshConnectionHandler {
    async fn handle(&self, msg: DeleteSshConnection, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|list| {
                let before = list.len();
                list.retain(|c| c.id != msg.id);
                if list.len() == before {
                    return fail("ssh.connection-not-found", "La conexión SSH ya no existe");
                }
                Ok(())
            })
            .await?;
        self.repos
            .modify(|repos| {
                repos.retain(|r| r.connection_id != msg.id);
                Ok(())
            })
            .await
    }
}

/// F-24.1: prueba la conexión (sin guardarla).
pub struct TestSshConnectionHandler {
    gateway: Arc<dyn SshGateway>,
}

impl TestSshConnectionHandler {
    pub fn new(gateway: Arc<dyn SshGateway>) -> Self {
        Self { gateway }
    }
}

#[async_trait]
impl Handler<TestSshConnection> for TestSshConnectionHandler {
    async fn handle(&self, msg: TestSshConnection, _ctx: &Ctx) -> AppResult<SshProbeDto> {
        let connection = SshConnection::from_input("draft", &msg.connection)?;
        self.gateway.probe(&connection).await
    }
}

/// Casos de uso que necesitan una conexión guardada y el gateway.
#[derive(Clone)]
struct Remote {
    store: Arc<SshConnectionsStore>,
    gateway: Arc<dyn SshGateway>,
}

/// F-24.2: subcarpetas de una ruta remota.
pub struct SshListDirectoryHandler(Remote);

impl SshListDirectoryHandler {
    pub fn new(store: Arc<SshConnectionsStore>, gateway: Arc<dyn SshGateway>) -> Self {
        Self(Remote { store, gateway })
    }
}

#[async_trait]
impl Handler<SshListDirectory> for SshListDirectoryHandler {
    async fn handle(&self, msg: SshListDirectory, _ctx: &Ctx) -> AppResult<RemoteDirectoryDto> {
        let path = RemotePath::parse(&msg.path)?;
        let connection = find_connection(self.0.store.as_ref(), &msg.connection_id).await?;
        self.0.gateway.list_directory(&connection, &path).await
    }
}

/// F-24.3: busca repositorios bajo una ruta remota.
pub struct SshFindRepositoriesHandler(Remote);

impl SshFindRepositoriesHandler {
    pub fn new(store: Arc<SshConnectionsStore>, gateway: Arc<dyn SshGateway>) -> Self {
        Self(Remote { store, gateway })
    }
}

#[async_trait]
impl Handler<SshFindRepositories> for SshFindRepositoriesHandler {
    async fn handle(&self, msg: SshFindRepositories, _ctx: &Ctx) -> AppResult<ScanFolderResultDto> {
        let root = RemotePath::parse(&msg.root)?;
        let depth = clamp_depth(msg.depth);
        let connection = find_connection(self.0.store.as_ref(), &msg.connection_id).await?;
        let scan = self
            .0
            .gateway
            .find_repositories(&connection, &root, depth, SCAN_LIMIT)
            .await?;
        let mut repositories: Vec<ScannedRepositoryDto> = scan
            .repositories
            .into_iter()
            .map(|path| ScannedRepositoryDto {
                name: remote_shell::basename(&path).to_string(),
                path,
            })
            .collect();
        repositories.sort_by(|a, b| a.path.cmp(&b.path));
        repositories.dedup();
        let truncated = scan.truncated || repositories.len() > SCAN_LIMIT;
        repositories.truncate(SCAN_LIMIT);
        Ok(ScanFolderResultDto {
            root: root.as_str().to_string(),
            depth,
            repositories,
            truncated,
        })
    }
}

/// F-24.3: repositorios remotos con los datos de su conexión.
pub struct SshRepositoriesHandler {
    store: Arc<SshConnectionsStore>,
    repos: Arc<SshRepositoriesStore>,
}

impl SshRepositoriesHandler {
    pub fn new(store: Arc<SshConnectionsStore>, repos: Arc<SshRepositoriesStore>) -> Self {
        Self { store, repos }
    }
}

#[async_trait]
impl Handler<SshRepositories> for SshRepositoriesHandler {
    async fn handle(&self, _: SshRepositories, _ctx: &Ctx) -> AppResult<Vec<SshRepositoryDto>> {
        let connections = self.store.load().await?;
        Ok(self
            .repos
            .load()
            .await?
            .iter()
            .filter_map(|r| {
                connections
                    .iter()
                    .find(|c| c.id == r.connection_id)
                    .map(|c| r.to_dto(c))
            })
            .collect())
    }
}

/// F-24.3: añade repositorios de una conexión.
pub struct AddSshRepositoriesHandler {
    store: Arc<SshConnectionsStore>,
    repos: Arc<SshRepositoriesStore>,
}

impl AddSshRepositoriesHandler {
    pub fn new(store: Arc<SshConnectionsStore>, repos: Arc<SshRepositoriesStore>) -> Self {
        Self { store, repos }
    }
}

#[async_trait]
impl Handler<AddSshRepositories> for AddSshRepositoriesHandler {
    async fn handle(&self, msg: AddSshRepositories, _ctx: &Ctx) -> AppResult<()> {
        find_connection(self.store.as_ref(), &msg.connection_id).await?;
        let paths = msg
            .paths
            .iter()
            .map(|p| RemotePath::parse(p))
            .collect::<AppResult<Vec<_>>>()?;
        self.repos
            .modify(|repos| {
                *repos = add_repositories(std::mem::take(repos), &msg.connection_id, &paths);
                Ok(())
            })
            .await
    }
}

/// F-24.3: olvida un repositorio remoto.
pub struct RemoveSshRepositoryHandler {
    repos: Arc<SshRepositoriesStore>,
}

impl RemoveSshRepositoryHandler {
    pub fn new(repos: Arc<SshRepositoriesStore>) -> Self {
        Self { repos }
    }
}

#[async_trait]
impl Handler<RemoveSshRepository> for RemoveSshRepositoryHandler {
    async fn handle(&self, msg: RemoveSshRepository, _ctx: &Ctx) -> AppResult<()> {
        self.repos
            .modify(|list| {
                list.retain(|r| !(r.connection_id == msg.connection_id && r.path == msg.path));
                Ok(())
            })
            .await
    }
}

/// F-24.4: clona en el servidor y recuerda el repositorio.
pub struct SshCloneRepositoryHandler {
    remote: Remote,
    repos: Arc<SshRepositoriesStore>,
}

impl SshCloneRepositoryHandler {
    pub fn new(
        store: Arc<SshConnectionsStore>,
        gateway: Arc<dyn SshGateway>,
        repos: Arc<SshRepositoriesStore>,
    ) -> Self {
        Self {
            remote: Remote { store, gateway },
            repos,
        }
    }
}

#[async_trait]
impl Handler<SshCloneRepository> for SshCloneRepositoryHandler {
    async fn handle(&self, msg: SshCloneRepository, ctx: &Ctx) -> AppResult<PathDto> {
        let url = CloneUrl::new(&msg.url)?;
        let name = match msg.directory_name.trim() {
            "" => url.suggested_directory_name(),
            d => d.to_string(),
        };
        let name = validate_dir_name(&name)?;
        let branch = match msg
            .branch
            .as_deref()
            .map(str::trim)
            .filter(|b| !b.is_empty())
        {
            Some(b) => Some(BranchName::new(b)?.value().to_string()),
            None => None,
        };
        if msg.depth == Some(0) {
            return fail(
                "clone.invalid-depth",
                "La profundidad debe ser un entero positivo",
            );
        }
        let destination = RemotePath::parse(&msg.parent_dir)?.join(&name)?;
        let connection = find_connection(self.remote.store.as_ref(), &msg.connection_id).await?;
        let request = RemoteCloneRequest {
            url: url.value().to_string(),
            destination: destination.clone(),
            branch,
            depth: msg.depth,
        };
        self.remote
            .gateway
            .clone_repository(&connection, &request, ctx)
            .await?;
        self.repos
            .modify(|repos| {
                *repos = add_repositories(
                    std::mem::take(repos),
                    &connection.id,
                    std::slice::from_ref(&destination),
                );
                Ok(())
            })
            .await?;
        Ok(PathDto {
            path: destination.as_str().to_string(),
        })
    }
}

/// F-24.5: rama y cambios de un repositorio remoto.
pub struct SshRepositoryStatusHandler(Remote);

impl SshRepositoryStatusHandler {
    pub fn new(store: Arc<SshConnectionsStore>, gateway: Arc<dyn SshGateway>) -> Self {
        Self(Remote { store, gateway })
    }
}

#[async_trait]
impl Handler<SshRepositoryStatus> for SshRepositoryStatusHandler {
    async fn handle(&self, msg: SshRepositoryStatus, _ctx: &Ctx) -> AppResult<RemoteRepoStatusDto> {
        let path = RemotePath::parse(&msg.path)?;
        let connection = find_connection(self.0.store.as_ref(), &msg.connection_id).await?;
        self.0.gateway.repository_status(&connection, &path).await
    }
}

// Reexporta el dominio que necesitan los adaptadores (terminal remota).
pub use domain::SshAuth;

#[cfg(test)]
mod tests {
    use arka_contract::{SshAuthDto, SshConnectionInputDto};
    use futures::executor::block_on;

    use super::*;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::shared::{DocumentStore, InMemoryDocumentStore};
    use crate::ssh::application::fakes::{FakeSshGateway, SeqSshIds};
    use crate::ssh::application::ports::RemoteScan;
    use crate::ssh::domain::SshRepository;

    struct Setup {
        store: Arc<InMemoryDocumentStore<Vec<SshConnection>>>,
        repos: Arc<InMemoryDocumentStore<Vec<SshRepository>>>,
        gateway: Arc<FakeSshGateway>,
    }

    fn setup() -> Setup {
        Setup {
            store: Arc::new(InMemoryDocumentStore::new(Vec::new())),
            repos: Arc::new(InMemoryDocumentStore::new(Vec::new())),
            gateway: Arc::new(FakeSshGateway::default()),
        }
    }

    fn input(host: &str) -> SshConnectionInputDto {
        SshConnectionInputDto {
            name: "Dev".into(),
            host: host.into(),
            port: None,
            user: Some("ana".into()),
            auth: SshAuthDto::Agent,
        }
    }

    fn save(s: &Setup, id: Option<&str>, host: &str) -> AppResult<SshConnectionDto> {
        run(
            &SaveSshConnectionHandler::new(s.store.clone(), Arc::new(SeqSshIds::default())),
            SaveSshConnection {
                id: id.map(str::to_string),
                connection: input(host),
            },
        )
    }

    #[test]
    fn f_24_1_guardar_crea_y_edita_sin_duplicar() {
        let s = setup();
        let dto = save(&s, None, "dev.example.com").unwrap();
        assert_eq!(dto.id, "ssh1");
        assert_eq!(dto.label, "ana@dev.example.com");
        let edited = save(&s, Some("ssh1"), "otro.example.com").unwrap();
        assert_eq!(edited.id, "ssh1");
        let listed = run(&SshConnectionsHandler::new(s.store.clone()), SshConnections).unwrap();
        assert_eq!(listed, vec![edited]);
        assert_eq!(
            save(&s, Some("nope"), "h").unwrap_err().code,
            "ssh.connection-not-found"
        );
    }

    #[test]
    fn f_24_1_datos_no_validos_no_se_guardan() {
        let s = setup();
        let e = save(&s, None, "-oProxyCommand=evil").unwrap_err();
        assert_eq!(e.code, "ssh.invalid-host");
        assert!(block_on(s.store.load()).unwrap().is_empty());
    }

    #[test]
    fn f_24_1_probar_valida_antes_de_lanzar_ssh() {
        let s = setup();
        let h = TestSshConnectionHandler::new(s.gateway.clone());
        let probe = run(
            &h,
            TestSshConnection {
                connection: input("dev"),
            },
        )
        .unwrap();
        assert_eq!(probe.home, "/home/ana");
        let e = run(
            &h,
            TestSshConnection {
                connection: input("bad host"),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "ssh.invalid-host");
        assert_eq!(s.gateway.calls(), ["probe ana@dev "]);
    }

    #[test]
    fn f_24_1_borrar_conexion_olvida_sus_repositorios() {
        let s = setup();
        save(&s, None, "a").unwrap();
        run(
            &AddSshRepositoriesHandler::new(s.store.clone(), s.repos.clone()),
            AddSshRepositories {
                connection_id: "ssh1".into(),
                paths: vec!["~/api".into()],
            },
        )
        .unwrap();
        let h = DeleteSshConnectionHandler::new(s.store.clone(), s.repos.clone());
        run(&h, DeleteSshConnection { id: "ssh1".into() }).unwrap();
        assert!(block_on(s.store.load()).unwrap().is_empty());
        assert!(block_on(s.repos.load()).unwrap().is_empty());
        assert_eq!(
            run(&h, DeleteSshConnection { id: "ssh1".into() })
                .unwrap_err()
                .code,
            "ssh.connection-not-found"
        );
    }

    #[test]
    fn f_24_2_listar_valida_la_ruta_y_la_conexion() {
        let s = setup();
        save(&s, None, "dev").unwrap();
        let h = SshListDirectoryHandler::new(s.store.clone(), s.gateway.clone());
        let dir = run(
            &h,
            SshListDirectory {
                connection_id: "ssh1".into(),
                path: String::new(),
            },
        )
        .unwrap();
        assert_eq!(dir.entries[0].name, "src");
        let bad = run(
            &h,
            SshListDirectory {
                connection_id: "ssh1".into(),
                path: "relativa".into(),
            },
        )
        .unwrap_err();
        assert_eq!(bad.code, "ssh.invalid-path");
        let missing = run(
            &h,
            SshListDirectory {
                connection_id: "x".into(),
                path: "/".into(),
            },
        )
        .unwrap_err();
        assert_eq!(missing.code, "ssh.connection-not-found");
        assert_eq!(s.gateway.calls(), ["ls ana@dev ~"]);
    }

    #[test]
    fn f_24_3_buscar_acota_profundidad_ordena_y_nombra() {
        let mut s = setup();
        s.gateway = Arc::new(FakeSshGateway {
            scan: RemoteScan {
                repositories: vec!["/home/ana/src/web".into(), "/home/ana/src/api".into()],
                truncated: false,
            },
            ..FakeSshGateway::default()
        });
        save(&s, None, "dev").unwrap();
        let r = run(
            &SshFindRepositoriesHandler::new(s.store.clone(), s.gateway.clone()),
            SshFindRepositories {
                connection_id: "ssh1".into(),
                root: "~/src".into(),
                depth: 42,
            },
        )
        .unwrap();
        assert_eq!(r.depth, 6);
        assert_eq!(r.root, "~/src");
        let names: Vec<_> = r.repositories.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["api", "web"]);
        assert_eq!(s.gateway.calls(), ["find ana@dev ~/src 6 500"]);
    }

    #[test]
    fn f_24_3_anadir_listar_y_quitar_repositorios_remotos() {
        let s = setup();
        save(&s, None, "dev").unwrap();
        let add = AddSshRepositoriesHandler::new(s.store.clone(), s.repos.clone());
        run(
            &add,
            AddSshRepositories {
                connection_id: "ssh1".into(),
                paths: vec!["/srv/api".into(), "/srv/api/".into()],
            },
        )
        .unwrap();
        let bad = run(
            &add,
            AddSshRepositories {
                connection_id: "nope".into(),
                paths: vec!["/x".into()],
            },
        )
        .unwrap_err();
        assert_eq!(bad.code, "ssh.connection-not-found");
        let list = run(
            &SshRepositoriesHandler::new(s.store.clone(), s.repos.clone()),
            SshRepositories,
        )
        .unwrap();
        assert_eq!(
            list,
            vec![SshRepositoryDto {
                connection_id: "ssh1".into(),
                connection_name: "Dev".into(),
                connection_label: "ana@dev".into(),
                path: "/srv/api".into(),
                name: "api".into(),
            }]
        );
        run(
            &RemoveSshRepositoryHandler::new(s.repos.clone()),
            RemoveSshRepository {
                connection_id: "ssh1".into(),
                path: "/srv/api".into(),
            },
        )
        .unwrap();
        assert!(block_on(s.repos.load()).unwrap().is_empty());
    }

    fn clone_msg(url: &str, parent: &str, name: &str) -> SshCloneRepository {
        SshCloneRepository {
            connection_id: "ssh1".into(),
            url: url.into(),
            parent_dir: parent.into(),
            directory_name: name.into(),
            branch: Some("develop".into()),
            depth: Some(1),
        }
    }

    #[test]
    fn f_24_4_clonar_en_remoto_emite_progreso_y_anade_el_repositorio() {
        let s = setup();
        save(&s, None, "dev").unwrap();
        let h = SshCloneRepositoryHandler::new(s.store.clone(), s.gateway.clone(), s.repos.clone());
        let (ctx, chunks) = capturing_ctx();
        let out = run_with(
            &h,
            clone_msg("git@github.com:ana/api.git", "~/src", ""),
            &ctx,
        )
        .unwrap();
        assert_eq!(out.path, "~/src/api");
        assert_eq!(chunks.lock().unwrap().len(), 1);
        let clones = s.gateway.clones.lock().unwrap().clone();
        assert_eq!(clones[0].branch.as_deref(), Some("develop"));
        assert_eq!(clones[0].depth, Some(1));
        assert_eq!(block_on(s.repos.load()).unwrap()[0].path, "~/src/api");
    }

    #[test]
    fn f_24_4_clonar_valida_todo_antes_de_conectar() {
        let s = setup();
        save(&s, None, "dev").unwrap();
        let h = SshCloneRepositoryHandler::new(s.store.clone(), s.gateway.clone(), s.repos.clone());
        let cases = [
            (clone_msg("nope", "~", "x"), "clone.invalid-url"),
            (
                clone_msg("https://github.com/a/b.git", "~", "-x"),
                "workspace.invalid-name",
            ),
            (
                clone_msg("https://github.com/a/b.git", "src", "b"),
                "ssh.invalid-path",
            ),
            (
                SshCloneRepository {
                    depth: Some(0),
                    ..clone_msg("https://github.com/a/b.git", "~", "b")
                },
                "clone.invalid-depth",
            ),
            (
                SshCloneRepository {
                    branch: Some("bad..branch".into()),
                    ..clone_msg("https://github.com/a/b.git", "~", "b")
                },
                "",
            ),
        ];
        for (msg, code) in cases {
            let e = run(&h, msg).unwrap_err();
            if !code.is_empty() {
                assert_eq!(e.code, code);
            }
        }
        assert!(s.gateway.calls().is_empty());
    }

    #[test]
    fn f_24_4_un_clonado_fallido_no_anade_nada() {
        let mut s = setup();
        s.gateway = Arc::new(FakeSshGateway::failing("ssh.auth-failed"));
        save(&s, None, "dev").unwrap();
        let h = SshCloneRepositoryHandler::new(s.store.clone(), s.gateway.clone(), s.repos.clone());
        let e = run(&h, clone_msg("https://github.com/a/b.git", "~", "")).unwrap_err();
        assert_eq!(e.code, "ssh.auth-failed");
        assert!(block_on(s.repos.load()).unwrap().is_empty());
    }

    #[test]
    fn f_24_5_estado_del_repositorio_remoto() {
        let s = setup();
        save(&s, None, "dev").unwrap();
        let st = run(
            &SshRepositoryStatusHandler::new(s.store.clone(), s.gateway.clone()),
            SshRepositoryStatus {
                connection_id: "ssh1".into(),
                path: "~/api".into(),
            },
        )
        .unwrap();
        assert_eq!(st.branch.as_deref(), Some("main"));
        assert_eq!(st.dirty_count, 2);
    }
}
