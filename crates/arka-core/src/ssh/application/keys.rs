//! F-32: handlers de claves SSH (listar, generar, copiar, agente, probar y subir a GitHub).

use std::sync::Arc;

use arka_contract::{
    AddSshKeyToAgent, DeleteSshKey, GenerateSshKey, ImportSshKey, SshAgentDto, SshKeyDto,
    SshKeyTestDto, SshKeyTypeDto, SshKeys, SshKeysDto, SshPublicKey, TestSshKey,
    UploadSshKeyToGitHub,
};
use async_trait::async_trait;

use super::ports::{AgentKeys, SshKeyFile, SshKeyGateway};
use crate::github::application::ports::GitHubGateway;
use crate::identity::application::ports::IdentityConfigGateway;
use crate::shared::{AppResult, Ctx, DomainError, Handler, fail};
use crate::ssh::domain::keys::{
    ImportPlan, KeyName, NewSshKey, Passphrase, confirm_deletion, describe_public_key,
    forge_ssh_host, interpret_ssh_test, mark_loaded, suggest_key_name, validate_title,
};

/// Clave pública listada con ese nombre o `ssh-key.not-found`.
async fn find_key(keys: &dyn SshKeyGateway, name: &KeyName) -> AppResult<SshKeyFile> {
    match keys
        .key_files()
        .await?
        .into_iter()
        .find(|f| f.name == name.as_str())
    {
        Some(file) => Ok(file),
        None => fail(
            "ssh-key.not-found",
            format!("No existe la clave {} en ~/.ssh", name.as_str()),
        ),
    }
}

/// Describe la clave con `ssh-keygen -lf`; si no se puede, con la línea de la `.pub`.
async fn describe(keys: &dyn SshKeyGateway, file: SshKeyFile) -> SshKeyDto {
    let (fallback_type, fallback_comment) =
        describe_public_key(&file.public_key).unwrap_or_else(|| ("?".into(), String::new()));
    let (key_type, bits, comment, fingerprint) = match keys.fingerprint(&file).await {
        Ok(fp) => (
            fp.key_type,
            fp.bits,
            fp.comment,
            Some(fp.fingerprint).filter(|f| !f.is_empty()),
        ),
        Err(_) => (fallback_type, None, fallback_comment, None),
    };
    SshKeyDto {
        name: file.name,
        public_path: file.public_path,
        private_path: file.private_path,
        key_type,
        bits,
        comment,
        fingerprint,
        loaded: false,
    }
}

/// F-32.1: claves de `~/.ssh`, estado del agente y sugerencias para una clave nueva.
pub struct SshKeysHandler {
    keys: Arc<dyn SshKeyGateway>,
    identity: Arc<dyn IdentityConfigGateway>,
}

impl SshKeysHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>, identity: Arc<dyn IdentityConfigGateway>) -> Self {
        Self { keys, identity }
    }
}

#[async_trait]
impl Handler<SshKeys> for SshKeysHandler {
    async fn handle(&self, _: SshKeys, _ctx: &Ctx) -> AppResult<SshKeysDto> {
        let files = self.keys.key_files().await?;
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        let mut keys = Vec::with_capacity(files.len());
        for file in files {
            keys.push(describe(self.keys.as_ref(), file).await);
        }
        let agent = match self.keys.agent_keys().await {
            AgentKeys::Loaded(fingerprints) => {
                mark_loaded(&mut keys, &fingerprints);
                SshAgentDto {
                    available: true,
                    detail: None,
                }
            }
            AgentKeys::Unavailable(detail) => SshAgentDto {
                available: false,
                detail: Some(detail),
            },
        };
        // Sin identidad global no hay comentario sugerido; no es un error.
        let suggested_comment = self
            .identity
            .read_global()
            .await
            .ok()
            .and_then(|g| g.email)
            .filter(|e| !e.trim().is_empty());
        Ok(SshKeysDto {
            directory: self.keys.directory(),
            keys,
            agent,
            suggested_comment,
            suggested_name: suggest_key_name(SshKeyTypeDto::Ed25519, &names),
        })
    }
}

/// F-32.2: genera una clave sin sobrescribir nada.
pub struct GenerateSshKeyHandler {
    keys: Arc<dyn SshKeyGateway>,
}

impl GenerateSshKeyHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>) -> Self {
        Self { keys }
    }
}

#[async_trait]
impl Handler<GenerateSshKey> for GenerateSshKeyHandler {
    async fn handle(&self, msg: GenerateSshKey, _ctx: &Ctx) -> AppResult<SshKeyDto> {
        let key = NewSshKey::from_message(&msg)?;
        if self.keys.exists(&key.name).await? {
            return fail(
                "ssh-key.exists",
                format!(
                    "Ya existe una clave con el nombre {}; elige otro",
                    key.name.as_str()
                ),
            );
        }
        // Ningún mensaje de error de terceros puede devolver la passphrase a la UI.
        self.keys.generate(&key).await.map_err(|e| DomainError {
            message: key.passphrase.redact(&e.message),
            ..e
        })?;
        let file = find_key(self.keys.as_ref(), &key.name).await?;
        Ok(describe(self.keys.as_ref(), file).await)
    }
}

/// F-32.3: contenido de la clave pública.
pub struct SshPublicKeyHandler {
    keys: Arc<dyn SshKeyGateway>,
}

impl SshPublicKeyHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>) -> Self {
        Self { keys }
    }
}

#[async_trait]
impl Handler<SshPublicKey> for SshPublicKeyHandler {
    async fn handle(&self, msg: SshPublicKey, _ctx: &Ctx) -> AppResult<String> {
        let name = KeyName::parse(&msg.name)?;
        let file = find_key(self.keys.as_ref(), &name).await?;
        Ok(file.public_key.trim().to_string())
    }
}

/// F-32.3: `ssh-add`.
pub struct AddSshKeyToAgentHandler {
    keys: Arc<dyn SshKeyGateway>,
}

impl AddSshKeyToAgentHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>) -> Self {
        Self { keys }
    }
}

#[async_trait]
impl Handler<AddSshKeyToAgent> for AddSshKeyToAgentHandler {
    async fn handle(&self, msg: AddSshKeyToAgent, _ctx: &Ctx) -> AppResult<()> {
        let name = KeyName::parse(&msg.name)?;
        let passphrase = Passphrase::existing(&msg.passphrase)?;
        if !self.keys.exists(&name).await? {
            return fail(
                "ssh-key.not-found",
                format!("No existe la clave {} en ~/.ssh", name.as_str()),
            );
        }
        self.keys
            .add_to_agent(&name, &passphrase)
            .await
            .map_err(|e| DomainError {
                message: passphrase.redact(&e.message),
                ..e
            })
    }
}

/// F-32.7: importa una clave a `~/.ssh` sin sobrescribir nada.
pub struct ImportSshKeyHandler {
    keys: Arc<dyn SshKeyGateway>,
}

impl ImportSshKeyHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>) -> Self {
        Self { keys }
    }
}

#[async_trait]
impl Handler<ImportSshKey> for ImportSshKeyHandler {
    async fn handle(&self, msg: ImportSshKey, _ctx: &Ctx) -> AppResult<SshKeyDto> {
        let plan = ImportPlan::parse(&msg.path, &msg.name)?;
        if self.keys.exists(&plan.name).await? {
            return fail(
                "ssh-key.exists",
                format!(
                    "Ya existe una clave con el nombre {}; elige otro",
                    plan.name.as_str()
                ),
            );
        }
        self.keys.import(&plan).await?;
        let file = find_key(self.keys.as_ref(), &plan.name).await?;
        Ok(describe(self.keys.as_ref(), file).await)
    }
}

/// F-32.8: borra una clave tras escribir su nombre.
pub struct DeleteSshKeyHandler {
    keys: Arc<dyn SshKeyGateway>,
}

impl DeleteSshKeyHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>) -> Self {
        Self { keys }
    }
}

#[async_trait]
impl Handler<DeleteSshKey> for DeleteSshKeyHandler {
    async fn handle(&self, msg: DeleteSshKey, _ctx: &Ctx) -> AppResult<()> {
        let name = KeyName::parse(&msg.name)?;
        confirm_deletion(&name, &msg.confirmation)?;
        if !self.keys.exists(&name).await? {
            return fail(
                "ssh-key.not-found",
                format!("No existe la clave {} en ~/.ssh", name.as_str()),
            );
        }
        self.keys.delete(&name).await
    }
}

/// F-32.3: `ssh -T git@<forja>` interpretado.
pub struct TestSshKeyHandler {
    keys: Arc<dyn SshKeyGateway>,
}

impl TestSshKeyHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>) -> Self {
        Self { keys }
    }
}

#[async_trait]
impl Handler<TestSshKey> for TestSshKeyHandler {
    async fn handle(&self, msg: TestSshKey, _ctx: &Ctx) -> AppResult<SshKeyTestDto> {
        let key = msg.name.as_deref().map(KeyName::parse).transpose()?;
        let host = forge_ssh_host(msg.forge);
        let out = self.keys.test_connection(host, key.as_ref()).await?;
        Ok(interpret_ssh_test(host, &out))
    }
}

/// F-32.3: `gh ssh-key add` si `gh` está autenticado.
pub struct UploadSshKeyToGitHubHandler {
    keys: Arc<dyn SshKeyGateway>,
    github: Arc<dyn GitHubGateway>,
}

impl UploadSshKeyToGitHubHandler {
    pub fn new(keys: Arc<dyn SshKeyGateway>, github: Arc<dyn GitHubGateway>) -> Self {
        Self { keys, github }
    }
}

#[async_trait]
impl Handler<UploadSshKeyToGitHub> for UploadSshKeyToGitHubHandler {
    async fn handle(&self, msg: UploadSshKeyToGitHub, _ctx: &Ctx) -> AppResult<()> {
        let name = KeyName::parse(&msg.name)?;
        let title = validate_title(&msg.title)?;
        let file = find_key(self.keys.as_ref(), &name).await?;
        if !self.github.status().await?.authenticated {
            return fail(
                "gh.not-authenticated",
                "No hay sesión de GitHub. Ejecuta `gh auth login` en una terminal.",
            );
        }
        self.github.add_ssh_key(&file.public_path, &title).await
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::{ForgeKind, SshKeyTestStatus, SshKeyTypeDto};
    use futures::executor::block_on;

    use super::*;
    use crate::github::application::fakes::FakeGitHub;
    use crate::identity::application::fakes::FakeGitIdentity;
    use crate::shared::DomainError;
    use crate::ssh::application::fakes::FakeSshKeys;
    use crate::ssh::application::ports::AgentKeys;
    use crate::ssh::domain::keys::SshTestOutput;

    fn run<M: arka_contract::Message, H: Handler<M>>(h: &H, msg: M) -> AppResult<M::Output> {
        block_on(h.handle(msg, &Ctx::default()))
    }

    fn list(keys: &Arc<FakeSshKeys>) -> SshKeysDto {
        run(
            &SshKeysHandler::new(keys.clone(), Arc::new(FakeGitIdentity::new())),
            SshKeys,
        )
        .unwrap()
    }

    fn generate(name: &str, passphrase: &str) -> GenerateSshKey {
        GenerateSshKey {
            key_type: SshKeyTypeDto::Ed25519,
            name: name.into(),
            comment: "ana@personal.com".into(),
            passphrase: passphrase.into(),
        }
    }

    #[test]
    fn f_32_1_lista_claves_con_huella_tipo_comentario_y_agente() {
        let keys = Arc::new(FakeSshKeys::with_keys(vec![
            FakeSshKeys::key("id_ed25519", "ana@personal.com"),
            FakeSshKeys::key("trabajo", "ana@empresa.com"),
        ]));
        *keys.agent.lock().unwrap() = AgentKeys::Loaded(vec!["SHA256:trabajo".into()]);
        let dto = list(&keys);
        assert_eq!(dto.directory, "/home/ana/.ssh");
        assert!(dto.agent.available);
        assert_eq!(dto.keys.len(), 2);
        let first = &dto.keys[0];
        assert_eq!(first.name, "id_ed25519");
        assert_eq!(first.key_type, "ED25519");
        assert_eq!(first.bits, Some(256));
        assert_eq!(first.comment, "ana@personal.com");
        assert_eq!(first.fingerprint.as_deref(), Some("SHA256:id_ed25519"));
        assert_eq!(
            first.private_path.as_deref(),
            Some("/home/ana/.ssh/id_ed25519")
        );
        assert!(!first.loaded);
        assert!(dto.keys[1].loaded);
        assert_eq!(dto.suggested_comment.as_deref(), Some("ana@personal.com"));
        assert_eq!(dto.suggested_name, "id_ed25519_2");
    }

    #[test]
    fn f_32_1_una_clave_ilegible_o_sin_agente_no_rompen_la_lista() {
        let mut fake = FakeSshKeys::with_keys(vec![FakeSshKeys::key("rota", "x@y")]);
        fake.unreadable = vec!["rota".into()];
        fake.agent = std::sync::Mutex::new(AgentKeys::Unavailable("sin agente".into()));
        let dto = list(&Arc::new(fake));
        assert!(!dto.agent.available);
        assert_eq!(dto.agent.detail.as_deref(), Some("sin agente"));
        let key = &dto.keys[0];
        assert_eq!(key.fingerprint, None);
        assert_eq!(key.key_type, "ED25519");
        assert_eq!(key.comment, "x@y");
        assert!(!key.loaded);
        assert_eq!(dto.suggested_name, "id_ed25519");
    }

    #[test]
    fn f_32_2_genera_la_clave_y_devuelve_su_huella() {
        let keys = Arc::new(FakeSshKeys::default());
        let dto = run(
            &GenerateSshKeyHandler::new(keys.clone()),
            generate("id_ed25519", "frase-secreta"),
        )
        .unwrap();
        assert_eq!(dto.name, "id_ed25519");
        assert_eq!(dto.fingerprint.as_deref(), Some("SHA256:id_ed25519"));
        assert_eq!(dto.comment, "ana@personal.com");
        assert_eq!(keys.calls(), ["generate id_ed25519"]);
        // La passphrase llega al proceso, pero no a la respuesta.
        assert_eq!(
            keys.generated.lock().unwrap()[0].passphrase.expose(),
            "frase-secreta"
        );
        assert!(!format!("{dto:?}").contains("frase-secreta"));
    }

    #[test]
    fn f_32_2_nunca_sobrescribe_una_clave_existente() {
        let mut fake = FakeSshKeys::with_keys(vec![FakeSshKeys::key("id_ed25519", "a")]);
        fake.private_only = vec!["solo_privada".into()];
        let keys = Arc::new(fake);
        let h = GenerateSshKeyHandler::new(keys.clone());
        for name in ["id_ed25519", "solo_privada"] {
            let e = run(&h, generate(name, "")).unwrap_err();
            assert_eq!(e.code, "ssh-key.exists", "{name}");
        }
        assert!(keys.calls().is_empty(), "no se lanza ssh-keygen");
    }

    #[test]
    fn f_32_2_valida_antes_de_lanzar_ssh_keygen() {
        let keys = Arc::new(FakeSshKeys::default());
        let h = GenerateSshKeyHandler::new(keys.clone());
        assert_eq!(
            run(&h, generate("../fuera", "")).unwrap_err().code,
            "ssh-key.invalid-name"
        );
        assert_eq!(
            run(&h, generate("id", "1234")).unwrap_err().code,
            "ssh-key.invalid-passphrase"
        );
        assert!(keys.calls().is_empty());
    }

    #[test]
    fn f_32_2_un_error_de_ssh_keygen_nunca_contiene_la_passphrase() {
        let fake = FakeSshKeys {
            failure: Some(DomainError::new(
                "ssh-key.generate-failed",
                "ssh-keygen: frase-secreta inválida",
            )),
            ..FakeSshKeys::default()
        };
        let e = run(
            &GenerateSshKeyHandler::new(Arc::new(fake)),
            generate("id", "frase-secreta"),
        )
        .unwrap_err();
        assert_eq!(e.code, "ssh-key.generate-failed");
        assert_eq!(e.message, "ssh-keygen: *** inválida");
    }

    #[test]
    fn f_32_3_copiar_devuelve_solo_la_clave_publica() {
        let keys = Arc::new(FakeSshKeys::with_keys(vec![FakeSshKeys::key(
            "id_ed25519",
            "ana@personal.com",
        )]));
        let h = SshPublicKeyHandler::new(keys);
        let public = run(
            &h,
            SshPublicKey {
                name: "id_ed25519".into(),
            },
        )
        .unwrap();
        assert!(public.starts_with("ssh-ed25519 "));
        assert!(public.ends_with("ana@personal.com"));
        let missing = run(
            &h,
            SshPublicKey {
                name: "otra".into(),
            },
        )
        .unwrap_err();
        assert_eq!(missing.code, "ssh-key.not-found");
        let invalid = run(
            &h,
            SshPublicKey {
                name: "../../etc/passwd".into(),
            },
        )
        .unwrap_err();
        assert_eq!(invalid.code, "ssh-key.invalid-name");
    }

    #[test]
    fn f_32_3_anade_la_clave_al_agente() {
        let keys = Arc::new(FakeSshKeys::with_keys(vec![FakeSshKeys::key("id", "a")]));
        let h = AddSshKeyToAgentHandler::new(keys.clone());
        run(&h, agent("id", "")).unwrap();
        assert_eq!(keys.calls(), ["add id"]);
        let e = run(&h, agent("-t", "")).unwrap_err();
        assert_eq!(e.code, "ssh-key.invalid-name");
        let missing = run(&h, agent("otra", "")).unwrap_err();
        assert_eq!(missing.code, "ssh-key.not-found");
    }

    fn agent(name: &str, passphrase: &str) -> AddSshKeyToAgent {
        AddSshKeyToAgent {
            name: name.into(),
            passphrase: passphrase.into(),
        }
    }

    #[test]
    fn f_32_6_carga_una_clave_protegida_con_su_passphrase() {
        let mut fake = FakeSshKeys::with_keys(vec![FakeSshKeys::key("trabajo", "a")]);
        fake.protected = vec![("trabajo".into(), "frase-buena".into())];
        let keys = Arc::new(fake);
        let h = AddSshKeyToAgentHandler::new(keys.clone());
        assert_eq!(
            run(&h, agent("trabajo", "")).unwrap_err().code,
            "ssh-key.passphrase-required"
        );
        let wrong = run(&h, agent("trabajo", "frase-mala")).unwrap_err();
        assert_eq!(wrong.code, "ssh-key.wrong-passphrase");
        assert!(!wrong.message.contains("frase-mala"), "{}", wrong.message);
        run(&h, agent("trabajo", "frase-buena")).unwrap();
        assert_eq!(
            *keys.agent_passphrases.lock().unwrap(),
            ["", "frase-mala", "frase-buena"]
        );
        assert_eq!(
            run(&h, agent("trabajo", "con\nsalto")).unwrap_err().code,
            "ssh-key.invalid-passphrase"
        );
    }

    fn import(path: &str, name: &str) -> ImportSshKey {
        ImportSshKey {
            path: path.into(),
            name: name.into(),
        }
    }

    #[test]
    fn f_32_7_importa_una_clave_y_devuelve_su_huella() {
        let keys = Arc::new(FakeSshKeys::default());
        let h = ImportSshKeyHandler::new(keys.clone());
        let dto = run(&h, import("/home/ana/Descargas/trabajo.pub", "")).unwrap();
        assert_eq!(dto.name, "trabajo");
        assert_eq!(dto.fingerprint.as_deref(), Some("SHA256:trabajo"));
        assert_eq!(keys.calls(), ["import /home/ana/Descargas/trabajo trabajo"]);
    }

    #[test]
    fn f_32_7_importar_nunca_sobrescribe_ni_acepta_rutas_relativas() {
        let keys = Arc::new(FakeSshKeys::with_keys(vec![FakeSshKeys::key("id", "a")]));
        let h = ImportSshKeyHandler::new(keys.clone());
        assert_eq!(
            run(&h, import("/tmp/otra/id", "")).unwrap_err().code,
            "ssh-key.exists"
        );
        assert_eq!(
            run(&h, import("descargas/id", "nueva")).unwrap_err().code,
            "ssh-key.import-path"
        );
        assert!(keys.calls().is_empty());
    }

    fn delete(name: &str, confirmation: &str) -> DeleteSshKey {
        DeleteSshKey {
            name: name.into(),
            confirmation: confirmation.into(),
        }
    }

    #[test]
    fn f_32_8_borra_la_clave_solo_tras_escribir_su_nombre() {
        let keys = Arc::new(FakeSshKeys::with_keys(vec![FakeSshKeys::key(
            "trabajo", "a",
        )]));
        let h = DeleteSshKeyHandler::new(keys.clone());
        assert_eq!(
            run(&h, delete("trabajo", "trabaj")).unwrap_err().code,
            "ssh-key.confirmation-mismatch"
        );
        assert_eq!(
            run(&h, delete("otra", "otra")).unwrap_err().code,
            "ssh-key.not-found"
        );
        assert_eq!(
            run(&h, delete("../x", "../x")).unwrap_err().code,
            "ssh-key.invalid-name"
        );
        assert!(keys.calls().is_empty());
        run(&h, delete("trabajo", "trabajo")).unwrap();
        assert_eq!(keys.calls(), ["delete trabajo"]);
        assert!(keys.files.lock().unwrap().is_empty());
    }

    #[test]
    fn f_32_3_probar_conexion_con_la_forja_interpreta_el_saludo() {
        let mut fake = FakeSshKeys::with_keys(vec![FakeSshKeys::key("id", "a")]);
        fake.test_output = SshTestOutput {
            code: 1,
            stderr: "Hi ana! You've successfully authenticated, but GitHub does not provide shell access.".into(),
            ..SshTestOutput::default()
        };
        let keys = Arc::new(fake);
        let h = TestSshKeyHandler::new(keys.clone());
        let r = run(
            &h,
            TestSshKey {
                forge: ForgeKind::Github,
                name: None,
            },
        )
        .unwrap();
        assert_eq!(r.status, SshKeyTestStatus::Authenticated);
        assert_eq!(r.user.as_deref(), Some("ana"));
        run(
            &h,
            TestSshKey {
                forge: ForgeKind::Bitbucket,
                name: Some("id".into()),
            },
        )
        .unwrap();
        assert_eq!(
            keys.calls(),
            ["test github.com agent", "test bitbucket.org id"]
        );
        let e = run(
            &h,
            TestSshKey {
                forge: ForgeKind::Gitlab,
                name: Some("-oProxyCommand=x".into()),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "ssh-key.invalid-name");
    }

    fn upload(name: &str, title: &str) -> UploadSshKeyToGitHub {
        UploadSshKeyToGitHub {
            name: name.into(),
            title: title.into(),
        }
    }

    #[test]
    fn f_32_3_sube_la_clave_publica_a_github() {
        let keys = Arc::new(FakeSshKeys::with_keys(vec![FakeSshKeys::key("id", "a")]));
        let github = Arc::new(FakeGitHub::ready());
        let h = UploadSshKeyToGitHubHandler::new(keys, github.clone());
        run(&h, upload("id", "  Portátil de Ana ")).unwrap();
        assert_eq!(
            *github.ssh_keys_added.lock().unwrap(),
            [(
                "/home/ana/.ssh/id.pub".to_string(),
                "Portátil de Ana".to_string()
            )]
        );
    }

    #[test]
    fn f_32_3_subir_a_github_exige_gh_autenticado_y_datos_validos() {
        let keys = Arc::new(FakeSshKeys::with_keys(vec![FakeSshKeys::key("id", "a")]));
        let anonymous = Arc::new(FakeGitHub::default());
        let e = run(
            &UploadSshKeyToGitHubHandler::new(keys.clone(), anonymous.clone()),
            upload("id", "t"),
        )
        .unwrap_err();
        assert_eq!(e.code, "gh.not-authenticated");
        assert!(anonymous.ssh_keys_added.lock().unwrap().is_empty());

        let github = Arc::new(FakeGitHub::ready());
        let h = UploadSshKeyToGitHubHandler::new(keys, github.clone());
        assert_eq!(
            run(&h, upload("id", " ")).unwrap_err().code,
            "ssh-key.invalid-title"
        );
        assert_eq!(
            run(&h, upload("otra", "t")).unwrap_err().code,
            "ssh-key.not-found"
        );
        assert!(github.ssh_keys_added.lock().unwrap().is_empty());
    }
}
