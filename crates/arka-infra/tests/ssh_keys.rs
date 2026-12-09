//! F-32: claves SSH con `ssh-keygen` y `ssh-agent` reales en un `HOME` temporal, sin red.
//!
//! Si `ssh-keygen` (o `ssh-agent`, para el test del agente) no está instalado, el test se salta
//! con un aviso en stderr: no es un fallo de Arka.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use arka_contract::{
    AddSshKeyToAgent, GenerateSshKey, SshKeyTypeDto, SshKeys, SshKeysDto, SshPublicKey,
};
use arka_core::identity::application::ports::{GitIdentity, IdentityConfig, IdentityConfigGateway};
use arka_core::shared::{AppResult, Ctx, Handler};
use arka_core::ssh::application::{
    AddSshKeyToAgentHandler, GenerateSshKeyHandler, SshKeyGateway, SshKeysHandler,
    SshPublicKeyHandler,
};
use arka_infra::SshKeysCli;
use async_trait::async_trait;
use tempfile::TempDir;

const PASSPHRASE: &str = "frase-muy-secreta";

fn installed(program: &str) -> bool {
    Command::new(program)
        .arg("-?")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

fn skip(tool: &str) {
    eprintln!("F-32: «{tool}» no está instalado; se omite el test de claves SSH que lo necesita.");
}

/// Identidad global fija (comentario sugerido).
struct Identity;

#[async_trait]
impl IdentityConfigGateway for Identity {
    async fn read(&self, _repo: &str) -> AppResult<IdentityConfig> {
        Ok(IdentityConfig {
            local: GitIdentity::default(),
            global: GitIdentity {
                email: Some("ana@ejemplo.com".into()),
                ..GitIdentity::default()
            },
        })
    }
    async fn write_local(
        &self,
        _repo: &str,
        _profile: &arka_contract::IdentityProfileDto,
    ) -> AppResult<()> {
        Ok(())
    }
    async fn write_global(&self, _profile: &arka_contract::IdentityProfileDto) -> AppResult<()> {
        Ok(())
    }
    async fn remote_urls(&self, _repo: &str) -> AppResult<Vec<String>> {
        Ok(vec![])
    }
}

struct Home {
    _tmp: TempDir,
    home: PathBuf,
}

impl Home {
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let home = tmp.path().to_path_buf();
        Self { _tmp: tmp, home }
    }

    fn ssh(&self) -> PathBuf {
        self.home.join(".ssh")
    }

    fn gateway(&self) -> Arc<SshKeysCli> {
        Arc::new(SshKeysCli::for_home(&self.home))
    }
}

/// `ssh-agent` propio en primer plano, con su socket en el `HOME` temporal.
struct Agent {
    child: Child,
    socket: PathBuf,
}

impl Agent {
    fn start(dir: &Path) -> Option<Self> {
        let socket = dir.join("agent.sock");
        let child = Command::new("ssh-agent")
            .arg("-D")
            .arg("-a")
            .arg(&socket)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        for _ in 0..100 {
            if socket.exists() {
                return Some(Self { child, socket });
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn generate(name: &str, passphrase: &str) -> GenerateSshKey {
    GenerateSshKey {
        key_type: SshKeyTypeDto::Ed25519,
        name: name.into(),
        comment: "ana@ejemplo.com".into(),
        passphrase: passphrase.into(),
    }
}

async fn list(gateway: Arc<dyn SshKeyGateway>) -> SshKeysDto {
    SshKeysHandler::new(gateway, Arc::new(Identity))
        .handle(SshKeys, &Ctx::default())
        .await
        .expect("listar claves")
}

#[tokio::test]
async fn f_32_2_genera_una_clave_ed25519_con_permisos_y_passphrase() {
    if !installed("ssh-keygen") {
        return skip("ssh-keygen");
    }
    let home = Home::new();
    let gateway = home.gateway();
    let dto = GenerateSshKeyHandler::new(gateway.clone())
        .handle(generate("id_ed25519", PASSPHRASE), &Ctx::default())
        .await
        .expect("generar");
    let private = home.ssh().join("id_ed25519");
    let public = home.ssh().join("id_ed25519.pub");
    assert!(private.is_file() && public.is_file());
    assert_eq!(dto.key_type, "ED25519");
    assert_eq!(dto.comment, "ana@ejemplo.com");
    assert!(dto.fingerprint.as_deref().unwrap().starts_with("SHA256:"));
    assert_eq!(
        dto.private_path.as_deref(),
        Some(private.to_string_lossy().as_ref())
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&home.ssh()), 0o700, "~/.ssh se crea con 0700");
        assert_eq!(mode(&private), 0o600);
        assert_eq!(mode(&public), 0o644);
    }

    // La passphrase protege la clave: sin ella no se puede derivar la pública.
    let wrong = Command::new("ssh-keygen")
        .args(["-y", "-P", "otra-cualquiera", "-f"])
        .arg(&private)
        .output()
        .unwrap();
    assert!(!wrong.status.success());
    let right = Command::new("ssh-keygen")
        .args(["-y", "-P", PASSPHRASE, "-f"])
        .arg(&private)
        .output()
        .unwrap();
    assert!(right.status.success());

    // Ni la clave privada ni la passphrase llegan a lo que ve la UI.
    let private_content = std::fs::read_to_string(&private).unwrap();
    let listed = list(gateway.clone()).await;
    let json = serde_json::to_string(&listed).unwrap() + &serde_json::to_string(&dto).unwrap();
    assert!(!json.contains(PASSPHRASE));
    assert!(!json.contains("PRIVATE KEY"));
    let body = private_content
        .lines()
        .nth(1)
        .expect("cuerpo de la clave privada");
    assert!(!json.contains(body));

    let key = &listed.keys[0];
    assert_eq!(key.name, "id_ed25519");
    assert_eq!(key.fingerprint, dto.fingerprint);
    assert_eq!(listed.suggested_comment.as_deref(), Some("ana@ejemplo.com"));
    assert_eq!(listed.suggested_name, "id_ed25519_2");

    let public_key = SshPublicKeyHandler::new(gateway)
        .handle(
            SshPublicKey {
                name: "id_ed25519".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert_eq!(public_key, std::fs::read_to_string(&public).unwrap().trim());
    assert!(public_key.starts_with("ssh-ed25519 "));
}

#[tokio::test]
async fn f_32_2_nunca_sobrescribe_una_clave_existente() {
    if !installed("ssh-keygen") {
        return skip("ssh-keygen");
    }
    let home = Home::new();
    std::fs::create_dir_all(home.ssh()).unwrap();
    let existing = home.ssh().join("id_ed25519");
    std::fs::write(&existing, "no tocar").unwrap();
    let handler = GenerateSshKeyHandler::new(home.gateway());
    let e = handler
        .handle(generate("id_ed25519", ""), &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ssh-key.exists");
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "no tocar");
    assert!(!home.ssh().join("id_ed25519.pub").exists());

    // Tampoco si solo existe la `.pub`.
    std::fs::write(home.ssh().join("otra.pub"), "ssh-ed25519 AAAA x").unwrap();
    let e = handler
        .handle(generate("otra", ""), &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "ssh-key.exists");
    assert!(!home.ssh().join("otra").exists());
}

#[tokio::test]
async fn f_32_1_lista_tipos_rsa_y_omite_lo_que_no_es_una_clave() {
    if !installed("ssh-keygen") {
        return skip("ssh-keygen");
    }
    let home = Home::new();
    let gateway = home.gateway();
    let mut rsa = generate("servidor", "");
    rsa.key_type = SshKeyTypeDto::Rsa;
    rsa.comment = String::new();
    GenerateSshKeyHandler::new(gateway.clone())
        .handle(rsa, &Ctx::default())
        .await
        .unwrap();
    std::fs::write(home.ssh().join("config"), "Host *\n").unwrap();
    std::fs::write(home.ssh().join("notas.pub"), "no es una clave\n").unwrap();
    std::fs::write(home.ssh().join("known_hosts"), "").unwrap();
    let listed = list(gateway).await;
    assert_eq!(listed.keys.len(), 1);
    let key = &listed.keys[0];
    assert_eq!(key.name, "servidor");
    assert_eq!(key.key_type, "RSA");
    assert_eq!(key.bits, Some(4096));
    assert_eq!(key.comment, "");
}

#[tokio::test]
async fn f_32_3_anade_la_clave_a_un_agente_aislado() {
    if !installed("ssh-keygen") {
        return skip("ssh-keygen");
    }
    if !installed("ssh-agent") || !installed("ssh-add") {
        return skip("ssh-agent");
    }
    let home = Home::new();
    let Some(agent) = Agent::start(&home.home) else {
        return skip("ssh-agent");
    };
    let gateway = Arc::new(SshKeysCli::for_home(&home.home).with_agent_socket(&agent.socket));
    GenerateSshKeyHandler::new(gateway.clone())
        .handle(generate("id_ed25519", ""), &Ctx::default())
        .await
        .unwrap();
    let before = list(gateway.clone()).await;
    assert!(before.agent.available);
    assert!(!before.keys[0].loaded);

    AddSshKeyToAgentHandler::new(gateway.clone())
        .handle(
            AddSshKeyToAgent {
                name: "id_ed25519".into(),
            },
            &Ctx::default(),
        )
        .await
        .expect("ssh-add");
    let after = list(gateway).await;
    assert!(after.keys[0].loaded, "la huella aparece en ssh-add -l");

    // Sin agente accesible se informa sin romper la lista.
    let lost = Arc::new(
        SshKeysCli::for_home(&home.home).with_agent_socket(&home.home.join("no-existe.sock")),
    );
    let listed = list(lost.clone()).await;
    assert!(!listed.agent.available);
    let e = AddSshKeyToAgentHandler::new(lost)
        .handle(
            AddSshKeyToAgent {
                name: "id_ed25519".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "ssh-key.agent-unavailable");
}
