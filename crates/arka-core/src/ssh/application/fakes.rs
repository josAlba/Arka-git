//! Dobles del contexto `ssh` para los tests del núcleo.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use arka_contract::{RemoteDirectoryDto, RemoteEntryDto, RemoteRepoStatusDto, SshProbeDto};
use async_trait::async_trait;

use super::ports::{
    AgentKeys, KeyFingerprint, RemoteCloneRequest, RemoteScan, SshGateway, SshIdGenerator,
    SshKeyFile, SshKeyGateway,
};
use crate::shared::{AppResult, Ctx, DomainError};
use crate::ssh::domain::keys::{ImportPlan, KeyName, NewSshKey, Passphrase, SshTestOutput};
use crate::ssh::domain::{RemotePath, SshConnection};

/// F-32: `~/.ssh` en memoria. Recuerda cada llamada (`operación nombre`) sin guardar passphrases.
pub struct FakeSshKeys {
    pub files: Mutex<Vec<SshKeyFile>>,
    /// Nombres sin `.pub` que solo tienen la privada.
    pub private_only: Vec<String>,
    pub agent: Mutex<AgentKeys>,
    pub unreadable: Vec<String>,
    pub failure: Option<DomainError>,
    pub test_output: SshTestOutput,
    pub calls: Mutex<Vec<String>>,
    /// Lo que recibió `ssh-keygen` (para comprobar que la passphrase llega al proceso).
    pub generated: Mutex<Vec<NewSshKey>>,
    /// F-32.6: claves protegidas y la passphrase que las abre.
    pub protected: Vec<(String, String)>,
    /// F-32.6: passphrases que llegaron a `ssh-add` (solo para comprobarlas en los tests).
    pub agent_passphrases: Mutex<Vec<String>>,
}

impl Default for FakeSshKeys {
    fn default() -> Self {
        Self {
            files: Mutex::default(),
            private_only: Vec::new(),
            agent: Mutex::new(AgentKeys::Loaded(Vec::new())),
            unreadable: Vec::new(),
            failure: None,
            test_output: SshTestOutput::default(),
            calls: Mutex::default(),
            generated: Mutex::default(),
            protected: Vec::new(),
            agent_passphrases: Mutex::default(),
        }
    }
}

impl FakeSshKeys {
    pub const DIR: &'static str = "/home/ana/.ssh";

    /// Una clave Ed25519 con privada y su `.pub`.
    pub fn key(name: &str, comment: &str) -> SshKeyFile {
        SshKeyFile {
            name: name.into(),
            public_path: format!("{}/{name}.pub", Self::DIR),
            private_path: Some(format!("{}/{name}", Self::DIR)),
            public_key: format!("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA{name} {comment}"),
        }
    }

    pub fn with_keys(files: Vec<SshKeyFile>) -> Self {
        Self {
            files: Mutex::new(files),
            ..Self::default()
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, call: String) -> AppResult<()> {
        self.calls.lock().unwrap().push(call);
        match &self.failure {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl SshKeyGateway for FakeSshKeys {
    fn directory(&self) -> String {
        Self::DIR.into()
    }

    async fn key_files(&self) -> AppResult<Vec<SshKeyFile>> {
        Ok(self.files.lock().unwrap().clone())
    }

    async fn fingerprint(&self, file: &SshKeyFile) -> AppResult<KeyFingerprint> {
        if self.unreadable.contains(&file.name) {
            return Err(DomainError::new("ssh-key.unreadable", "clave ilegible"));
        }
        let comment = file
            .public_key
            .splitn(3, ' ')
            .nth(2)
            .unwrap_or_default()
            .to_string();
        Ok(KeyFingerprint {
            bits: Some(256),
            fingerprint: format!("SHA256:{}", file.name),
            comment,
            key_type: "ED25519".into(),
        })
    }

    async fn agent_keys(&self) -> AgentKeys {
        self.agent.lock().unwrap().clone()
    }

    async fn exists(&self, name: &KeyName) -> AppResult<bool> {
        Ok(self.private_only.iter().any(|n| n == name.as_str())
            || self
                .files
                .lock()
                .unwrap()
                .iter()
                .any(|f| f.name == name.as_str()))
    }

    async fn generate(&self, key: &NewSshKey) -> AppResult<()> {
        self.record(format!("generate {}", key.name.as_str()))?;
        self.generated.lock().unwrap().push(key.clone());
        self.files
            .lock()
            .unwrap()
            .push(Self::key(key.name.as_str(), key.comment.as_str()));
        Ok(())
    }

    async fn add_to_agent(&self, name: &KeyName, passphrase: &Passphrase) -> AppResult<()> {
        self.record(format!("add {}", name.as_str()))?;
        self.agent_passphrases
            .lock()
            .unwrap()
            .push(passphrase.expose().to_string());
        if let Some((_, right)) = self.protected.iter().find(|(n, _)| n == name.as_str()) {
            if passphrase.is_empty() {
                return Err(DomainError::new("ssh-key.passphrase-required", "protegida"));
            }
            if passphrase.expose() != right {
                return Err(DomainError::new(
                    "ssh-key.wrong-passphrase",
                    format!("ssh-add rechazó {}", passphrase.expose()),
                ));
            }
        }
        if let AgentKeys::Loaded(list) = &mut *self.agent.lock().unwrap() {
            list.push(format!("SHA256:{}", name.as_str()));
        }
        Ok(())
    }

    async fn import(&self, plan: &ImportPlan) -> AppResult<()> {
        self.record(format!("import {} {}", plan.source, plan.name.as_str()))?;
        self.files
            .lock()
            .unwrap()
            .push(Self::key(plan.name.as_str(), "importada"));
        Ok(())
    }

    async fn delete(&self, name: &KeyName) -> AppResult<()> {
        self.record(format!("delete {}", name.as_str()))?;
        self.files
            .lock()
            .unwrap()
            .retain(|f| f.name != name.as_str());
        Ok(())
    }

    async fn test_connection(&self, host: &str, key: Option<&KeyName>) -> AppResult<SshTestOutput> {
        let key = key.map_or("agent", KeyName::as_str);
        self.record(format!("test {host} {key}"))?;
        Ok(self.test_output.clone())
    }
}

#[derive(Default)]
pub struct SeqSshIds(AtomicU32);

impl SshIdGenerator for SeqSshIds {
    fn next_id(&self) -> String {
        format!("ssh{}", self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

/// Gateway falso: responde con datos fijos y recuerda cada llamada (`operación destino ruta`).
#[derive(Default)]
pub struct FakeSshGateway {
    pub failure: Option<DomainError>,
    pub scan: RemoteScan,
    pub calls: Mutex<Vec<String>>,
    pub clones: Mutex<Vec<RemoteCloneRequest>>,
}

impl FakeSshGateway {
    pub fn failing(code: &str) -> Self {
        Self {
            failure: Some(DomainError::new(code, "fallo simulado")),
            ..Self::default()
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, op: &str, c: &SshConnection, path: &str) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{op} {} {path}", c.destination()));
        match &self.failure {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl SshGateway for FakeSshGateway {
    async fn probe(&self, c: &SshConnection) -> AppResult<SshProbeDto> {
        self.record("probe", c, "")?;
        Ok(SshProbeDto {
            os: "Linux".into(),
            git_version: Some("git version 2.43.0".into()),
            home: "/home/ana".into(),
        })
    }

    async fn list_directory(
        &self,
        c: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteDirectoryDto> {
        self.record("ls", c, path.as_str())?;
        Ok(RemoteDirectoryDto {
            path: "/home/ana".into(),
            parent: Some("/home".into()),
            entries: vec![RemoteEntryDto {
                name: "src".into(),
                path: "/home/ana/src".into(),
                is_repository: false,
                hidden: false,
            }],
        })
    }

    async fn find_repositories(
        &self,
        c: &SshConnection,
        root: &RemotePath,
        depth: u8,
        limit: usize,
    ) -> AppResult<RemoteScan> {
        self.record("find", c, &format!("{} {depth} {limit}", root.as_str()))?;
        Ok(self.scan.clone())
    }

    async fn clone_repository(
        &self,
        c: &SshConnection,
        request: &RemoteCloneRequest,
        ctx: &Ctx,
    ) -> AppResult<()> {
        self.record("clone", c, request.destination.as_str())?;
        ctx.emit("Receiving objects: 100% (3/3), done.");
        self.clones.lock().unwrap().push(request.clone());
        Ok(())
    }

    async fn repository_status(
        &self,
        c: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteRepoStatusDto> {
        self.record("status", c, path.as_str())?;
        Ok(RemoteRepoStatusDto {
            branch: Some("main".into()),
            dirty_count: 2,
            ahead: 1,
            behind: 0,
        })
    }
}
