//! Adaptador de claves SSH (F-32): `ssh-keygen`, `ssh-add` y `ssh` del sistema, sin shell.
//!
//! - Todos los procesos llevan los argumentos en array ([`process::run`]).
//! - Nunca se lee una clave privada: solo se comprueba que el archivo existe.
//! - La passphrase solo viaja como argumento de `ssh-keygen`; este adaptador no registra
//!   argumentos ni salidas (no pasa por la auditoría de git/gh) y redacta la passphrase de los
//!   mensajes de error.
//!
//! Las funciones que construyen argumentos y las que interpretan la salida son puras y tienen
//! tests con salidas reales de OpenSSH.

use std::path::{Path, PathBuf};
use std::time::Duration;

use arka_core::shared::{AppResult, DomainError};
use arka_core::ssh::application::{AgentKeys, KeyFingerprint, SshKeyFile, SshKeyGateway};
use arka_core::ssh::domain::keys::{KeyName, NewSshKey, SshTestOutput, describe_public_key};
use async_trait::async_trait;

use crate::binary::resolve_program;
use crate::process::{self, Interrupted, ProcessOutput, RunOptions};

const LOCAL: Duration = Duration::from_secs(15);
/// RSA 4096 con passphrase puede tardar unos segundos en equipos lentos.
const GENERATE: Duration = Duration::from_secs(60);
/// `ssh-add` puede abrir el diálogo de passphrase del sistema (`SSH_ASKPASS`).
const AGENT_ADD: Duration = Duration::from_secs(60);
const CONNECT_TEST: Duration = Duration::from_secs(25);
/// Tamaño máximo que se lee de una `.pub` (una clave RSA de 16384 bits ocupa unos 3 KB).
const MAX_PUBLIC_KEY: u64 = 16 * 1024;

/// F-32.1: interpreta `ssh-keygen -lf <pub>` (`256 SHA256:… comentario (ED25519)`).
pub fn parse_fingerprint(stdout: &str) -> Option<KeyFingerprint> {
    let line = stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    let (bits, rest) = line.split_once(' ')?;
    let bits: u32 = bits.parse().ok()?;
    let (fingerprint, rest) = rest.split_once(' ').unwrap_or((rest, ""));
    if !fingerprint.starts_with("SHA256:") && !fingerprint.starts_with("MD5:") {
        return None;
    }
    let (comment, key_type) = match rest.rsplit_once(" (") {
        Some((comment, t)) => (comment, t.trim_end_matches(')')),
        None => match rest.strip_prefix('(') {
            Some(t) => ("", t.trim_end_matches(')')),
            None => (rest, ""),
        },
    };
    let comment = if comment == "no comment" { "" } else { comment };
    Some(KeyFingerprint {
        bits: Some(bits),
        fingerprint: fingerprint.to_string(),
        comment: comment.trim().to_string(),
        key_type: key_type.to_string(),
    })
}

/// F-32.1: interpreta `ssh-add -l`. Código 1 = agente sin claves; 2 = no hay agente.
pub fn parse_agent_list(out: &ProcessOutput) -> AgentKeys {
    let all = format!("{}\n{}", out.stdout, out.stderr);
    if out.code == 0 {
        return AgentKeys::Loaded(
            out.stdout
                .lines()
                .filter_map(parse_fingerprint)
                .map(|f| f.fingerprint)
                .collect(),
        );
    }
    if all.contains("has no identities") {
        return AgentKeys::Loaded(Vec::new());
    }
    if out.code == -1 && all.contains("ENOENT") {
        return AgentKeys::Unavailable("No se encontró ssh-add (OpenSSH) en el PATH".into());
    }
    AgentKeys::Unavailable(
        "ssh-agent no está en marcha o no es accesible (SSH_AUTH_SOCK)".to_string(),
    )
}

fn last_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

/// F-32.2: errores de `ssh-keygen` al generar.
pub fn map_keygen_error(out: &ProcessOutput) -> DomainError {
    let lower = out.stderr.to_lowercase();
    if out.interrupted == Some(Interrupted::TimedOut) {
        return DomainError::new("ssh-key.timeout", "ssh-keygen tardó demasiado");
    }
    if out.code == -1 && out.stderr.contains("ENOENT") {
        return DomainError::new(
            "ssh-key.keygen-missing",
            "No se encontró ssh-keygen (OpenSSH) en el PATH",
        );
    }
    if lower.contains("already exists") {
        return DomainError::new(
            "ssh-key.exists",
            "Ya existe una clave con ese nombre; elige otro",
        );
    }
    if lower.contains("passphrase too short") {
        return DomainError::new(
            "ssh-key.invalid-passphrase",
            "La passphrase es demasiado corta",
        );
    }
    DomainError::new(
        "ssh-key.generate-failed",
        match last_line(&out.stderr) {
            l if l.is_empty() => format!("ssh-keygen terminó con código {}", out.code),
            l => l,
        },
    )
}

/// F-32.3: errores de `ssh-add <clave>`.
pub fn map_agent_add_error(out: &ProcessOutput) -> DomainError {
    let lower = format!("{}\n{}", out.stdout, out.stderr).to_lowercase();
    let has = |n: &str| lower.contains(n);
    if out.code == -1 && has("enoent") {
        return DomainError::new(
            "ssh-key.agent-missing",
            "No se encontró ssh-add (OpenSSH) en el PATH",
        );
    }
    if has("could not open a connection") || has("error connecting to agent") {
        return DomainError::new(
            "ssh-key.agent-unavailable",
            "ssh-agent no está en marcha. Arráncalo (eval \"$(ssh-agent)\") o usa el del sistema",
        );
    }
    if has("are too open") || has("bad permissions") {
        return DomainError::new(
            "ssh-key.bad-permissions",
            "Los permisos de la clave privada son demasiado abiertos (deben ser 0600)",
        );
    }
    if has("passphrase") || out.interrupted == Some(Interrupted::TimedOut) {
        return DomainError::new(
            "ssh-key.passphrase-required",
            "La clave tiene passphrase y Arka no la pide: añádela desde una terminal con ssh-add",
        );
    }
    DomainError::new(
        "ssh-key.agent-failed",
        match last_line(&out.stderr) {
            l if l.is_empty() => format!("ssh-add terminó con código {}", out.code),
            l => l,
        },
    )
}

/// F-32.3: `ssh -T` no interactivo, aceptando la clave del host solo la primera vez.
pub fn test_args(host: &str, identity: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = vec!["-T".into()];
    for opt in [
        "BatchMode=yes",
        "StrictHostKeyChecking=accept-new",
        "ConnectTimeout=10",
    ] {
        args.push("-o".into());
        args.push(opt.into());
    }
    if let Some(path) = identity {
        args.extend([
            "-i".into(),
            path.into(),
            "-o".into(),
            "IdentitiesOnly=yes".into(),
        ]);
    }
    args.push("--".into());
    args.push(format!("git@{host}"));
    args
}

/// Carpeta personal: `HOME` o, en Windows, `USERPROFILE`.
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// Adaptador [`SshKeyGateway`] con OpenSSH.
#[derive(Clone)]
pub struct SshKeysCli {
    directory: PathBuf,
    env: Vec<(String, String)>,
}

impl Default for SshKeysCli {
    fn default() -> Self {
        Self::new()
    }
}

impl SshKeysCli {
    /// `~/.ssh` del usuario actual.
    pub fn new() -> Self {
        Self {
            directory: home_dir().unwrap_or_default().join(".ssh"),
            env: Vec::new(),
        }
    }

    /// Claves de `<home>/.ssh` con `HOME=<home>` en los procesos (tests).
    pub fn for_home(home: &Path) -> Self {
        Self {
            directory: home.join(".ssh"),
            env: vec![("HOME".into(), home.to_string_lossy().into_owned())],
        }
    }

    /// Usa el agente de `socket` en lugar del de la sesión (tests).
    pub fn with_agent_socket(mut self, socket: &Path) -> Self {
        self.env.push((
            "SSH_AUTH_SOCK".into(),
            socket.to_string_lossy().into_owned(),
        ));
        self
    }

    fn private_path(&self, name: &KeyName) -> PathBuf {
        self.directory.join(name.as_str())
    }

    fn public_path(&self, name: &KeyName) -> PathBuf {
        self.directory.join(name.public_file())
    }

    async fn run(&self, program: &str, args: &[String], timeout: Duration) -> ProcessOutput {
        let opts = RunOptions {
            env: self.env.clone(),
            timeout: Some(timeout),
            ..RunOptions::default()
        };
        process::run(&resolve_program(program), args, opts).await
    }

    /// Crea `~/.ssh` con permisos 0700 si no existe.
    fn ensure_directory(&self) -> AppResult<()> {
        if self.directory.is_dir() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.directory).map_err(|e| {
            DomainError::new(
                "ssh-key.directory",
                format!("No se pudo crear {}: {e}", self.directory.display()),
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&self.directory, std::fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }
}

fn path_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Primera línea de la `.pub` si es pequeña y parece una clave pública.
fn read_public_key(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PUBLIC_KEY {
        return None;
    }
    let content = std::fs::read_to_string(path).ok()?;
    let line = content.lines().map(str::trim).find(|l| !l.is_empty())?;
    describe_public_key(line).map(|_| line.to_string())
}

#[async_trait]
impl SshKeyGateway for SshKeysCli {
    fn directory(&self) -> String {
        path_string(&self.directory)
    }

    async fn key_files(&self) -> AppResult<Vec<SshKeyFile>> {
        let Ok(entries) = std::fs::read_dir(&self.directory) else {
            // Sin `~/.ssh` todavía: no hay claves.
            return Ok(Vec::new());
        };
        let mut files: Vec<SshKeyFile> = entries
            .flatten()
            .filter_map(|entry| {
                let file_name = entry.file_name().to_string_lossy().into_owned();
                let stem = file_name.strip_suffix(".pub")?;
                let name = KeyName::parse(stem).ok()?;
                let public_key = read_public_key(&entry.path())?;
                let private = self.private_path(&name);
                Some(SshKeyFile {
                    name: name.as_str().to_string(),
                    public_path: path_string(&entry.path()),
                    private_path: private.is_file().then(|| path_string(&private)),
                    public_key,
                })
            })
            .collect();
        files.sort_by_key(|f| f.name.to_lowercase());
        Ok(files)
    }

    async fn fingerprint(&self, file: &SshKeyFile) -> AppResult<KeyFingerprint> {
        let args = vec!["-lf".to_string(), file.public_path.clone()];
        let out = self.run("ssh-keygen", &args, LOCAL).await;
        match (out.code, parse_fingerprint(&out.stdout)) {
            (0, Some(fp)) => Ok(fp),
            _ => Err(DomainError::new(
                "ssh-key.unreadable",
                format!("ssh-keygen no pudo leer {}", file.name),
            )),
        }
    }

    async fn agent_keys(&self) -> AgentKeys {
        let out = self.run("ssh-add", &["-l".to_string()], LOCAL).await;
        parse_agent_list(&out)
    }

    async fn exists(&self, name: &KeyName) -> AppResult<bool> {
        // `symlink_metadata` también detecta enlaces rotos: tampoco se pisan.
        Ok(std::fs::symlink_metadata(self.private_path(name)).is_ok()
            || std::fs::symlink_metadata(self.public_path(name)).is_ok())
    }

    async fn generate(&self, key: &NewSshKey) -> AppResult<()> {
        self.ensure_directory()?;
        if self.exists(&key.name).await? {
            return Err(DomainError::new(
                "ssh-key.exists",
                "Ya existe una clave con ese nombre; elige otro",
            ));
        }
        let private = path_string(&self.private_path(&key.name));
        let args = key.keygen_args(&private);
        let opts = RunOptions {
            env: self.env.clone(),
            timeout: Some(GENERATE),
            // Si a pesar de todo el archivo apareciera, `ssh-keygen` pregunta: la respuesta es «no».
            input: Some("n\n".into()),
            ..RunOptions::default()
        };
        let out = process::run(&resolve_program("ssh-keygen"), &args, opts).await;
        if out.code != 0 || out.interrupted.is_some() {
            let e = map_keygen_error(&out);
            return Err(DomainError {
                message: key.passphrase.redact(&e.message),
                ..e
            });
        }
        if !self.public_path(&key.name).is_file() {
            return Err(DomainError::new(
                "ssh-key.generate-failed",
                "ssh-keygen no creó la clave pública",
            ));
        }
        Ok(())
    }

    async fn add_to_agent(&self, name: &KeyName) -> AppResult<()> {
        let private = self.private_path(name);
        if !private.is_file() {
            return Err(DomainError::new(
                "ssh-key.no-private",
                "Solo está la clave pública; no se puede añadir al agente",
            ));
        }
        let out = self
            .run("ssh-add", &[path_string(&private)], AGENT_ADD)
            .await;
        if out.code == 0 && out.interrupted.is_none() {
            return Ok(());
        }
        Err(map_agent_add_error(&out))
    }

    async fn test_connection(&self, host: &str, key: Option<&KeyName>) -> AppResult<SshTestOutput> {
        let identity = key.map(|k| path_string(&self.private_path(k)));
        let out = self
            .run("ssh", &test_args(host, identity.as_deref()), CONNECT_TEST)
            .await;
        if out.code == -1 && out.stderr.contains("ENOENT") {
            return Err(DomainError::new(
                "ssh.missing",
                "No se encontró el cliente ssh (OpenSSH) en el PATH",
            ));
        }
        Ok(SshTestOutput {
            code: out.code,
            stdout: out.stdout,
            stderr: out.stderr,
            timed_out: out.interrupted == Some(Interrupted::TimedOut),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(code: i32, stdout: &str, stderr: &str) -> ProcessOutput {
        ProcessOutput {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
            interrupted: None,
        }
    }

    #[test]
    fn f_32_1_huella_de_ssh_keygen_con_y_sin_comentario() {
        let fp = parse_fingerprint(
            "2048 SHA256:bwEVzK6iUpxxi4N9cx9M1Q1rXHyprZZqLIx7Mn/A0n0 ana@x y (RSA)\n",
        )
        .unwrap();
        assert_eq!(fp.bits, Some(2048));
        assert_eq!(
            fp.fingerprint,
            "SHA256:bwEVzK6iUpxxi4N9cx9M1Q1rXHyprZZqLIx7Mn/A0n0"
        );
        assert_eq!(fp.comment, "ana@x y");
        assert_eq!(fp.key_type, "RSA");
        let none = parse_fingerprint(
            "256 SHA256:42efmoUyhcVkWN1KLLyxaZa6nm0KFENgS0NA4w0EdLI no comment (ED25519)",
        )
        .unwrap();
        assert_eq!(none.comment, "");
        assert_eq!(none.key_type, "ED25519");
        assert_eq!(parse_fingerprint(""), None);
        assert_eq!(
            parse_fingerprint("ssh-keygen: x.pub: No such file or directory"),
            None
        );
    }

    #[test]
    fn f_32_1_claves_del_agente() {
        let loaded = parse_agent_list(&output(
            0,
            "2048 SHA256:bwEVzK6iUpxxi4N9cx9M1Q1rXHyprZZqLIx7Mn/A0n0 ana@x y (RSA)\n256 SHA256:42ef no comment (ED25519)\n",
            "",
        ));
        assert_eq!(
            loaded,
            AgentKeys::Loaded(vec![
                "SHA256:bwEVzK6iUpxxi4N9cx9M1Q1rXHyprZZqLIx7Mn/A0n0".into(),
                "SHA256:42ef".into()
            ])
        );
        assert_eq!(
            parse_agent_list(&output(1, "The agent has no identities.\n", "")),
            AgentKeys::Loaded(vec![])
        );
        for stderr in [
            "Could not open a connection to your authentication agent.\n",
            "Error connecting to agent: No such file or directory\n",
        ] {
            assert!(matches!(
                parse_agent_list(&output(2, "", stderr)),
                AgentKeys::Unavailable(_)
            ));
        }
        assert!(matches!(
            parse_agent_list(&output(-1, "", "spawn ssh-add ENOENT: x")),
            AgentKeys::Unavailable(d) if d.contains("ssh-add")
        ));
    }

    #[test]
    fn f_32_2_errores_de_ssh_keygen() {
        assert_eq!(
            map_keygen_error(&output(
                1,
                "",
                "/home/ana/.ssh/id_ed25519 already exists.\nOverwrite (y/n)? "
            ))
            .code,
            "ssh-key.exists"
        );
        assert_eq!(
            map_keygen_error(&output(-1, "", "spawn ssh-keygen ENOENT: x")).code,
            "ssh-key.keygen-missing"
        );
        let other = map_keygen_error(&output(1, "", "Saving key failed: algo\n"));
        assert_eq!(other.code, "ssh-key.generate-failed");
        assert_eq!(other.message, "Saving key failed: algo");
    }

    #[test]
    fn f_32_3_errores_de_ssh_add() {
        let code = |code: i32, stderr: &str| map_agent_add_error(&output(code, "", stderr)).code;
        assert_eq!(
            code(
                2,
                "Could not open a connection to your authentication agent."
            ),
            "ssh-key.agent-unavailable"
        );
        assert_eq!(
            code(1, "Enter passphrase for /home/ana/.ssh/id_ed25519: "),
            "ssh-key.passphrase-required"
        );
        assert_eq!(
            code(
                1,
                "Permissions 0644 for '/home/ana/.ssh/id' are too open.\nThis private key will be ignored."
            ),
            "ssh-key.bad-permissions"
        );
        assert_eq!(code(-1, "spawn ssh-add ENOENT: x"), "ssh-key.agent-missing");
    }

    #[test]
    fn f_32_3_argumentos_de_la_prueba_de_conexion() {
        assert_eq!(
            test_args("github.com", None),
            [
                "-T",
                "-o",
                "BatchMode=yes",
                "-o",
                "StrictHostKeyChecking=accept-new",
                "-o",
                "ConnectTimeout=10",
                "--",
                "git@github.com"
            ]
        );
        let with_key = test_args("gitlab.com", Some("/home/ana/.ssh/id"));
        assert_eq!(
            with_key[7..],
            [
                "-i",
                "/home/ana/.ssh/id",
                "-o",
                "IdentitiesOnly=yes",
                "--",
                "git@gitlab.com"
            ]
        );
    }
}
