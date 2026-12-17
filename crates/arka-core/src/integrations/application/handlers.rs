//! F-23: handlers de cuentas de forjas y búsqueda de repositorios.

use std::sync::Arc;

use arka_contract::{
    ConnectForge, DisconnectForge, ForgeAccountDto, ForgeAccounts, ForgeKind, ForgeRepositories,
    RemoteRepositoryDto,
};
use async_trait::async_trait;

use super::ports::{ForgeAccountsStore, ForgeApi, ForgeAuth};
use crate::assistant::application::ports::SecretStore;
use crate::integrations::domain::{self, Forge, ForgeAccount, HostCredential, PUBLIC_SEARCH_MIN};
use crate::shared::{AppResult, Ctx, DocumentStoreExt, Handler, fail};

/// Resultados como máximo en el buscador del wizard de clonado.
pub const SEARCH_LIMIT: usize = 60;

impl From<ForgeKind> for Forge {
    fn from(k: ForgeKind) -> Self {
        match k {
            ForgeKind::Github => Self::GitHub,
            ForgeKind::Gitlab => Self::GitLab,
            ForgeKind::Bitbucket => Self::Bitbucket,
        }
    }
}

impl From<Forge> for ForgeKind {
    fn from(f: Forge) -> Self {
        match f {
            Forge::GitHub => Self::Github,
            Forge::GitLab => Self::Gitlab,
            Forge::Bitbucket => Self::Bitbucket,
        }
    }
}

impl From<ForgeAccount> for ForgeAccountDto {
    fn from(a: ForgeAccount) -> Self {
        Self {
            id: a.id,
            kind: a.forge.into(),
            host: a.host,
            login: a.login,
            name: a.name,
            avatar_url: a.avatar_url,
            auth_user: a.auth_user,
        }
    }
}

/// F-23.1: cuentas conectadas (sin secretos).
pub struct ForgeAccountsHandler {
    store: Arc<ForgeAccountsStore>,
}

impl ForgeAccountsHandler {
    pub fn new(store: Arc<ForgeAccountsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ForgeAccounts> for ForgeAccountsHandler {
    async fn handle(&self, _msg: ForgeAccounts, _ctx: &Ctx) -> AppResult<Vec<ForgeAccountDto>> {
        Ok(self
            .store
            .load()
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

/// F-23.1: verifica el token, lo guarda en el llavero y recuerda la cuenta.
pub struct ConnectForgeHandler {
    store: Arc<ForgeAccountsStore>,
    secrets: Arc<dyn SecretStore>,
    api: Arc<dyn ForgeApi>,
}

impl ConnectForgeHandler {
    pub fn new(
        store: Arc<ForgeAccountsStore>,
        secrets: Arc<dyn SecretStore>,
        api: Arc<dyn ForgeApi>,
    ) -> Self {
        Self {
            store,
            secrets,
            api,
        }
    }
}

#[async_trait]
impl Handler<ConnectForge> for ConnectForgeHandler {
    async fn handle(&self, msg: ConnectForge, _ctx: &Ctx) -> AppResult<ForgeAccountDto> {
        let forge = Forge::from(msg.kind);
        let token = msg.token.trim();
        if token.is_empty() {
            return fail("forge.token-required", "Pega un token de acceso");
        }
        let host = domain::normalize_host(forge, msg.host.as_deref())?;
        let auth_user = msg
            .auth_user
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(str::to_string);
        if forge.needs_auth_user() && auth_user.is_none() {
            return fail(
                "forge.user-required",
                "Bitbucket necesita el email de tu cuenta de Atlassian",
            );
        }
        let user = self
            .api
            .verify(ForgeAuth {
                forge,
                host: &host,
                auth_user: auth_user.as_deref(),
                token,
            })
            .await?;
        let id = domain::account_id(forge, &host, &user.login);
        let key = domain::secret_key(&id);
        // #415: si la cuenta no llega a guardarse, el llavero vuelve a como estaba (sin un
        // token huérfano nuevo ni perder el de una cuenta que ya existía).
        let previous = self.secrets.get(&key).await?;
        self.secrets.set(&key, token).await?;
        let account = ForgeAccount {
            id: id.clone(),
            forge,
            host,
            login: user.login,
            name: user.name,
            avatar_url: user.avatar_url,
            auth_user,
        };
        let saved = account.clone();
        let stored = self
            .store
            .modify(|accounts| {
                accounts.retain(|a| a.id != id);
                accounts.push(saved);
                Ok(())
            })
            .await;
        if let Err(e) = stored {
            let _ = match previous {
                Some(old) => self.secrets.set(&key, &old).await,
                None => self.secrets.delete(&key).await,
            };
            return Err(e);
        }
        Ok(account.into())
    }
}

/// F-23.1: olvida la cuenta y borra su token del llavero.
pub struct DisconnectForgeHandler {
    store: Arc<ForgeAccountsStore>,
    secrets: Arc<dyn SecretStore>,
}

impl DisconnectForgeHandler {
    pub fn new(store: Arc<ForgeAccountsStore>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { store, secrets }
    }
}

#[async_trait]
impl Handler<DisconnectForge> for DisconnectForgeHandler {
    async fn handle(&self, msg: DisconnectForge, _ctx: &Ctx) -> AppResult<()> {
        if !self.store.load().await?.iter().any(|a| a.id == msg.id) {
            return fail("forge.account-not-found", "La cuenta ya no está conectada");
        }
        self.secrets.delete(&domain::secret_key(&msg.id)).await?;
        self.store
            .modify(|accounts| {
                accounts.retain(|a| a.id != msg.id);
                Ok(())
            })
            .await
    }
}

/// F-23.3: repositorios propios filtrados y, con búsqueda suficiente, públicos.
pub struct ForgeRepositoriesHandler {
    store: Arc<ForgeAccountsStore>,
    secrets: Arc<dyn SecretStore>,
    api: Arc<dyn ForgeApi>,
}

impl ForgeRepositoriesHandler {
    pub fn new(
        store: Arc<ForgeAccountsStore>,
        secrets: Arc<dyn SecretStore>,
        api: Arc<dyn ForgeApi>,
    ) -> Self {
        Self {
            store,
            secrets,
            api,
        }
    }
}

#[async_trait]
impl Handler<ForgeRepositories> for ForgeRepositoriesHandler {
    async fn handle(
        &self,
        msg: ForgeRepositories,
        _ctx: &Ctx,
    ) -> AppResult<Vec<RemoteRepositoryDto>> {
        let accounts = self.store.load().await?;
        let Some(account) = accounts.into_iter().find(|a| a.id == msg.account_id) else {
            return fail("forge.account-not-found", "La cuenta ya no está conectada");
        };
        let Some(token) = self.secrets.get(&domain::secret_key(&account.id)).await? else {
            return fail(
                "forge.token-missing",
                "No hay token guardado para esta cuenta; vuelve a conectarla",
            );
        };
        let query = msg.query.trim();
        let auth = ForgeAuth::for_account(&account, &token);
        let own = domain::filter_repositories(
            self.api.own_repositories(auth.clone(), query).await?,
            query,
        );
        let public = if query.chars().count() >= PUBLIC_SEARCH_MIN {
            // La búsqueda pública es un extra: si falla, se muestran los propios.
            self.api
                .search_public(auth, query)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(domain::merge_unique(own, public, SEARCH_LIMIT)
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

/// F-23.2: credenciales por host para git (cuentas con token disponible en el llavero).
pub async fn host_credentials(
    store: &ForgeAccountsStore,
    secrets: &dyn SecretStore,
) -> Vec<HostCredential> {
    let Ok(accounts) = store.load().await else {
        return Vec::new();
    };
    let mut out: Vec<HostCredential> = Vec::new();
    for account in accounts {
        // Una credencial por host: gana la primera cuenta conectada.
        if out.iter().any(|c| c.host == account.host) {
            continue;
        }
        if let Ok(Some(token)) = secrets.get(&domain::secret_key(&account.id)).await {
            out.push(HostCredential {
                host: account.host,
                username: account.forge.git_username().to_string(),
                token,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::application::fakes::MemorySecrets;
    use crate::integrations::application::fakes::FakeForgeApi;
    use crate::shared::testing::run;
    use crate::shared::{DocumentStore, InMemoryDocumentStore};
    use futures::executor::block_on;

    struct Setup {
        store: Arc<InMemoryDocumentStore<Vec<ForgeAccount>>>,
        secrets: Arc<MemorySecrets>,
        api: Arc<FakeForgeApi>,
    }

    fn setup() -> Setup {
        Setup {
            store: Arc::new(InMemoryDocumentStore::new(Vec::new())),
            secrets: Arc::new(MemorySecrets::default()),
            api: Arc::new(FakeForgeApi::with_user("ana")),
        }
    }

    fn connect(
        s: &Setup,
        kind: ForgeKind,
        host: Option<&str>,
        user: Option<&str>,
    ) -> AppResult<ForgeAccountDto> {
        run(
            &ConnectForgeHandler::new(s.store.clone(), s.secrets.clone(), s.api.clone()),
            ConnectForge {
                kind,
                host: host.map(Into::into),
                auth_user: user.map(Into::into),
                token: " tok-123 ".into(),
            },
        )
    }

    #[test]
    fn f_23_1_conectar_verifica_guarda_token_en_llavero_y_cuenta_sin_secretos() {
        let s = setup();
        let dto = connect(&s, ForgeKind::Gitlab, Some("https://git.x.com/"), None).unwrap();
        assert_eq!(dto.id, "gitlab:git.x.com:ana");
        assert_eq!(dto.host, "git.x.com");
        assert_eq!(
            s.secrets
                .value("forge.gitlab:git.x.com:ana.token")
                .as_deref(),
            Some("tok-123")
        );
        let stored = block_on(s.store.load()).unwrap();
        assert_eq!(stored.len(), 1);
        assert!(!serde_json::to_string(&stored).unwrap().contains("tok-123"));
        let listed = run(&ForgeAccountsHandler::new(s.store.clone()), ForgeAccounts).unwrap();
        assert_eq!(listed, vec![dto]);
    }

    /// Almacén de cuentas que no puede escribir (disco lleno, permisos…).
    struct ReadOnlyAccounts;

    #[async_trait]
    impl DocumentStore<Vec<ForgeAccount>> for ReadOnlyAccounts {
        async fn load(&self) -> AppResult<Vec<ForgeAccount>> {
            Ok(Vec::new())
        }
        async fn save(&self, _value: &Vec<ForgeAccount>) -> AppResult<()> {
            fail("store.write-failed", "disco lleno")
        }
        async fn update<'f>(
            &self,
            _f: Box<dyn for<'a> FnOnce(&'a mut Vec<ForgeAccount>) -> AppResult<()> + Send + 'f>,
        ) -> AppResult<Vec<ForgeAccount>> {
            fail("store.write-failed", "disco lleno")
        }
    }

    /// #415 (auditoría, hallazgo 13): si la cuenta no se guarda, el token no queda huérfano en
    /// el llavero; y si ya había uno (reconexión), se conserva.
    #[test]
    fn audit_415_si_no_se_guarda_la_cuenta_el_llavero_vuelve_a_como_estaba() {
        let secrets = Arc::new(MemorySecrets::default());
        let handler = ConnectForgeHandler::new(
            Arc::new(ReadOnlyAccounts),
            secrets.clone(),
            Arc::new(FakeForgeApi::with_user("ana")),
        );
        let msg = || ConnectForge {
            kind: ForgeKind::Gitlab,
            host: None,
            auth_user: None,
            token: "tok-nuevo".into(),
        };
        let err = run(&handler, msg()).unwrap_err();
        assert_eq!(err.code, "store.write-failed");
        assert!(
            secrets.data.lock().unwrap().is_empty(),
            "sin token huérfano"
        );

        let key = "forge.gitlab:gitlab.com:ana.token";
        block_on(secrets.set(key, "tok-viejo")).unwrap();
        assert!(run(&handler, msg()).is_err());
        assert_eq!(secrets.value(key).as_deref(), Some("tok-viejo"));
    }

    #[test]
    fn f_23_1_reconectar_no_duplica_la_cuenta() {
        let s = setup();
        connect(&s, ForgeKind::Github, None, None).unwrap();
        connect(&s, ForgeKind::Github, None, None).unwrap();
        assert_eq!(block_on(s.store.load()).unwrap().len(), 1);
    }

    #[test]
    fn f_23_1_validaciones_antes_de_llamar_a_la_api() {
        let s = setup();
        let empty = run(
            &ConnectForgeHandler::new(s.store.clone(), s.secrets.clone(), s.api.clone()),
            ConnectForge {
                kind: ForgeKind::Github,
                host: None,
                auth_user: None,
                token: "  ".into(),
            },
        )
        .unwrap_err();
        assert_eq!(empty.code, "forge.token-required");
        let bb = connect(&s, ForgeKind::Bitbucket, None, None).unwrap_err();
        assert_eq!(bb.code, "forge.user-required");
        assert_eq!(s.api.verify_calls(), 0);
    }

    #[test]
    fn f_23_1_token_rechazado_no_guarda_nada() {
        let mut s = setup();
        s.api = Arc::new(FakeForgeApi::rejecting());
        let e = connect(&s, ForgeKind::Github, None, None).unwrap_err();
        assert_eq!(e.code, "forge.unauthorized");
        assert!(s.secrets.data.lock().unwrap().is_empty());
        assert!(block_on(s.store.load()).unwrap().is_empty());
    }

    #[test]
    fn f_23_1_desconectar_borra_cuenta_y_token() {
        let s = setup();
        let dto = connect(&s, ForgeKind::Github, None, None).unwrap();
        let handler = DisconnectForgeHandler::new(s.store.clone(), s.secrets.clone());
        run(&handler, DisconnectForge { id: dto.id.clone() }).unwrap();
        assert!(s.secrets.data.lock().unwrap().is_empty());
        assert!(block_on(s.store.load()).unwrap().is_empty());
        assert_eq!(
            run(&handler, DisconnectForge { id: dto.id })
                .unwrap_err()
                .code,
            "forge.account-not-found"
        );
    }

    #[test]
    fn f_23_3_busca_propios_y_publicos_sin_duplicados() {
        let s = setup();
        let dto = connect(&s, ForgeKind::Github, None, None).unwrap();
        let handler =
            ForgeRepositoriesHandler::new(s.store.clone(), s.secrets.clone(), s.api.clone());
        let short = run(
            &handler,
            ForgeRepositories {
                account_id: dto.id.clone(),
                query: "ap".into(),
            },
        )
        .unwrap();
        assert_eq!(
            short
                .iter()
                .map(|r| r.name_with_owner.as_str())
                .collect::<Vec<_>>(),
            ["ana/api"]
        );
        let long = run(
            &handler,
            ForgeRepositories {
                account_id: dto.id,
                query: "api".into(),
            },
        )
        .unwrap();
        assert_eq!(
            long.iter()
                .map(|r| r.name_with_owner.as_str())
                .collect::<Vec<_>>(),
            ["ana/api", "rust-lang/api-guidelines"]
        );
        assert_eq!(s.api.last_token().as_deref(), Some("tok-123"));
    }

    #[test]
    fn f_23_3_sin_token_pide_reconectar() {
        let s = setup();
        let dto = connect(&s, ForgeKind::Github, None, None).unwrap();
        s.secrets.data.lock().unwrap().clear();
        let e = run(
            &ForgeRepositoriesHandler::new(s.store.clone(), s.secrets.clone(), s.api.clone()),
            ForgeRepositories {
                account_id: dto.id,
                query: String::new(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "forge.token-missing");
    }

    #[test]
    fn f_23_2_credenciales_por_host_una_por_host() {
        let s = setup();
        connect(&s, ForgeKind::Gitlab, None, None).unwrap();
        connect(&s, ForgeKind::Bitbucket, None, Some("eva@x.com")).unwrap();
        let creds = block_on(host_credentials(s.store.as_ref(), s.secrets.as_ref()));
        let hosts: Vec<_> = creds
            .iter()
            .map(|c| (c.host.as_str(), c.username.as_str()))
            .collect();
        assert_eq!(
            hosts,
            [
                ("gitlab.com", "oauth2"),
                ("bitbucket.org", "x-bitbucket-api-token-auth")
            ]
        );
        assert_eq!(creds[0].token, "tok-123");
    }
}
