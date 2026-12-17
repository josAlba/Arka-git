//! Adaptador SSH (F-24, ADR-0010): cliente `ssh` del sistema por proceso, sin shell local.
//!
//! - Los argumentos locales van en array (`tokio::process::Command`).
//! - El comando remoto es una única cadena que interpreta el shell del servidor: todo valor variable
//!   se entrecomilla con [`shell_quote`] / [`RemotePath::to_shell`] (comillas simples POSIX).
//! - Las operaciones no interactivas usan `BatchMode=yes`: `ssh` nunca pregunta, así que Arka no
//!   gestiona contraseñas. La terminal remota sí es interactiva ([`terminal_args`]).
//!
//! Las funciones que construyen argumentos y las que interpretan la salida son puras y tienen tests;
//! no hace falta un servidor SSH para probarlas.

use std::time::Duration;

use arka_contract::{RemoteDirectoryDto, RemoteEntryDto, RemoteRepoStatusDto, SshProbeDto};
use arka_core::shared::{AppResult, Ctx, DomainError};
use arka_core::ssh::application::{RemoteCloneRequest, RemoteScan, SshGateway};
use arka_core::ssh::domain::{RemotePath, SshAuth, SshConnection, shell_quote};
use async_trait::async_trait;

use crate::binary::resolve_program;
use crate::git::parsers::parse_status_v2;
use crate::process::{self, Interrupted, ProcessOutput, RunOptions};

/// Separador de secciones en la salida del listado remoto.
const MARK: &str = "--arka-ssh--";
/// Marca de «conectado» en la prueba de conexión.
const PROBE_MARK: &str = "arka-ssh-ok";
/// Código de salida de los comandos remotos cuando la carpeta no existe.
const NO_DIR: i32 = 3;
const QUICK: Duration = Duration::from_secs(30);
const SCAN: Duration = Duration::from_secs(120);

/// Opciones comunes de `ssh` para una conexión. `batch` = sin preguntas (todo salvo la terminal).
pub fn base_args(c: &SshConnection, batch: bool) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut opt = |v: &str| {
        args.push("-o".into());
        args.push(v.into());
    };
    if batch {
        opt("BatchMode=yes");
    }
    opt("ConnectTimeout=10");
    opt("StrictHostKeyChecking=accept-new");
    if let SshAuth::Key { .. } = &c.auth {
        opt("IdentitiesOnly=yes");
    }
    if let SshAuth::Key { path } = &c.auth {
        args.push("-i".into());
        args.push(path.clone());
    }
    if let Some(port) = c.port {
        args.push("-p".into());
        args.push(port.to_string());
    }
    args
}

/// `ssh <opciones> -- <destino> <comando remoto>` (no interactivo).
pub fn command_args(c: &SshConnection, remote_command: &str) -> Vec<String> {
    let mut args = base_args(c, true);
    args.push("--".into());
    args.push(c.destination());
    args.push(remote_command.into());
    args
}

/// F-24.5: terminal interactiva en `path` (`ssh -t … 'cd <ruta> && exec "$SHELL" -l'`).
pub fn terminal_args(c: &SshConnection, path: &RemotePath) -> Vec<String> {
    let mut args = vec!["-t".to_string()];
    args.extend(base_args(c, false));
    args.push("--".into());
    args.push(c.destination());
    args.push(format!("cd {} && exec \"$SHELL\" -l", path.to_shell()));
    args
}

/// F-24.1: comando remoto de la prueba de conexión.
pub fn probe_command() -> String {
    format!(
        "echo {PROBE_MARK}; uname -s; command -v git >/dev/null 2>&1 && git --version || echo no-git; echo \"$HOME\""
    )
}

/// F-24.2: `pwd` y subcarpetas de `path`, y las que contienen `.git`.
pub fn list_command(path: &RemotePath) -> String {
    format!(
        "cd {} || exit {NO_DIR}; pwd; echo {MARK}; find . -mindepth 1 -maxdepth 1 -type d -print 2>/dev/null; echo {MARK}; find . -mindepth 2 -maxdepth 2 -name .git -print 2>/dev/null",
        path.to_shell()
    )
}

/// F-24.3: `pwd` y las carpetas `.git` bajo `root` (sin entrar en ocultas ni `node_modules`).
pub fn find_command(root: &RemotePath, depth: u8, limit: usize) -> String {
    format!(
        "cd {} || exit {NO_DIR}; pwd; find . -mindepth 1 -maxdepth {} '(' -name .git -print -prune ')' -o '(' -name node_modules -prune ')' -o '(' -name '.*' -prune ')' 2>/dev/null | head -n {}",
        root.to_shell(),
        u32::from(depth) + 1,
        limit + 1
    )
}

/// F-24.4: `git clone --progress` en el servidor. Falla si la URL o la rama no se pueden
/// entrecomillar con seguridad (contienen `\\`, ver [`shell_quote`]).
pub fn clone_command(req: &RemoteCloneRequest) -> AppResult<String> {
    let mut cmd = String::from("LC_ALL=C git clone --progress");
    if let Some(branch) = &req.branch {
        cmd.push_str(" --branch ");
        cmd.push_str(&shell_quote(branch)?);
    }
    if let Some(depth) = req.depth {
        cmd.push_str(&format!(" --depth {depth}"));
    }
    cmd.push_str(" -- ");
    cmd.push_str(&shell_quote(&req.url)?);
    cmd.push(' ');
    cmd.push_str(&req.destination.to_shell());
    Ok(cmd)
}

/// F-24.5: estado del repositorio remoto (formato estable de git).
pub fn status_command(path: &RemotePath) -> String {
    format!(
        "LC_ALL=C git -C {} status --porcelain=v2 -z --branch --untracked-files=all",
        path.to_shell()
    )
}

fn last_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Clasifica los fallos del propio `ssh` (código 255) para la interfaz.
pub fn map_ssh_error(code: i32, stderr: &str) -> DomainError {
    let lower = stderr.to_lowercase();
    let has = |n: &str| lower.contains(n);
    if code == -1 && has("enoent") {
        return DomainError::new(
            "ssh.missing",
            "No se encontró el cliente ssh (OpenSSH) en el PATH",
        );
    }
    if has("remote host identification has changed") || has("host key verification failed") {
        return DomainError::new(
            "ssh.host-key",
            "La clave del servidor no coincide con la de known_hosts. Revísala antes de conectar",
        );
    }
    if has("permission denied") || has("too many authentication failures") {
        return DomainError::new(
            "ssh.auth-failed",
            "Autenticación rechazada: carga tu clave en ssh-agent o revisa la clave y el usuario",
        );
    }
    if has("could not resolve hostname") || has("name or service not known") {
        return DomainError::new("ssh.unresolved-host", "No se encuentra el host");
    }
    if has("connection refused")
        || has("timed out")
        || has("no route to host")
        || has("network is unreachable")
    {
        return DomainError::new("ssh.unreachable", "No se pudo conectar con el servidor");
    }
    DomainError::new(
        "ssh.failed",
        match last_line(stderr) {
            l if l.is_empty() => format!("ssh terminó con código {code}"),
            l => l,
        },
    )
}

fn check(out: ProcessOutput) -> AppResult<ProcessOutput> {
    match out.interrupted {
        Some(Interrupted::Cancelled) => {
            return Err(DomainError::new("ssh.cancelled", "Operación cancelada"));
        }
        Some(Interrupted::TimedOut) => {
            return Err(DomainError::new(
                "ssh.timeout",
                "El servidor tardó demasiado en responder",
            ));
        }
        None => {}
    }
    match out.code {
        0 => Ok(out),
        255 | -1 => Err(map_ssh_error(out.code, &out.stderr)),
        NO_DIR => Err(DomainError::new(
            "ssh.path-not-found",
            "La carpeta remota no existe o no se puede abrir",
        )),
        _ => Ok(out),
    }
}

/// F-24.1: interpreta la salida de [`probe_command`].
pub fn parse_probe(stdout: &str) -> AppResult<SshProbeDto> {
    let mut lines = stdout
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != PROBE_MARK)
        .skip(1);
    let (Some(os), Some(git), Some(home)) = (lines.next(), lines.next(), lines.next()) else {
        return Err(DomainError::new(
            "ssh.unexpected-output",
            "El servidor respondió con un formato inesperado (¿shell no POSIX?)",
        ));
    };
    Ok(SshProbeDto {
        os: os.to_string(),
        git_version: (git != "no-git" && !git.is_empty()).then(|| git.to_string()),
        home: home.to_string(),
    })
}

fn join_abs(base: &str, rel: &str) -> String {
    let rel = rel.trim_start_matches("./");
    if base == "/" {
        format!("/{rel}")
    } else {
        format!("{}/{rel}", base.trim_end_matches('/'))
    }
}

fn parent_abs(path: &str) -> Option<String> {
    if path == "/" || !path.starts_with('/') {
        return None;
    }
    let (head, _) = path.trim_end_matches('/').rsplit_once('/')?;
    Some(if head.is_empty() {
        "/".into()
    } else {
        head.into()
    })
}

/// F-24.2: interpreta la salida de [`list_command`].
pub fn parse_listing(stdout: &str) -> AppResult<RemoteDirectoryDto> {
    let sep = format!("{MARK}\n");
    let mut sections = stdout.split(sep.as_str());
    let pwd = sections.next().unwrap_or_default().trim().to_string();
    if !pwd.starts_with('/') {
        return Err(DomainError::new(
            "ssh.unexpected-output",
            "El servidor respondió con un formato inesperado",
        ));
    }
    let dirs = sections.next().unwrap_or_default();
    let repos: Vec<&str> = sections
        .next()
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("./")?.strip_suffix("/.git"))
        .collect();
    let mut entries: Vec<RemoteEntryDto> = dirs
        .lines()
        .filter_map(|l| l.strip_prefix("./"))
        .filter(|n| !n.is_empty() && !n.contains('/'))
        .map(|name| RemoteEntryDto {
            name: name.to_string(),
            path: join_abs(&pwd, name),
            is_repository: repos.contains(&name),
            hidden: name.starts_with('.'),
        })
        .collect();
    entries.sort_by_key(|e| e.name.to_lowercase());
    Ok(RemoteDirectoryDto {
        parent: parent_abs(&pwd),
        path: pwd,
        entries,
    })
}

/// F-24.3: interpreta la salida de [`find_command`].
pub fn parse_scan(stdout: &str, limit: usize) -> RemoteScan {
    let mut lines = stdout.lines();
    let pwd = lines.next().unwrap_or_default().trim().to_string();
    let mut repositories: Vec<String> = lines
        .filter_map(|l| l.strip_suffix("/.git"))
        .filter(|l| l.starts_with("./"))
        .map(|rel| join_abs(&pwd, rel))
        .collect();
    let truncated = repositories.len() > limit;
    repositories.truncate(limit);
    RemoteScan {
        repositories,
        truncated,
    }
}

/// Clasifica el fallo de un `git` remoto (código ≠ 0 y ≠ 255).
pub fn map_remote_git_error(stderr: &str) -> DomainError {
    let lower = stderr.to_lowercase();
    if lower.contains("already exists and is not an empty directory") {
        return DomainError::new(
            "clone.destination-exists",
            "Ya existe esa carpeta en el servidor. Elige otro nombre.",
        );
    }
    if lower.contains("not a git repository") {
        return DomainError::new(
            "ssh.not-a-repository",
            "La carpeta remota no es un repositorio git",
        );
    }
    if lower.contains("git: not found") || lower.contains("command not found") {
        return DomainError::new("ssh.git-missing", "git no está instalado en el servidor");
    }
    DomainError::new(
        "ssh.git-failed",
        match last_line(stderr) {
            l if l.is_empty() => "git falló en el servidor".to_string(),
            l => l,
        },
    )
}

/// Adaptador [`SshGateway`] con el cliente `ssh` del sistema.
#[derive(Clone)]
pub struct SshCli {
    program: String,
}

impl Default for SshCli {
    fn default() -> Self {
        Self::new()
    }
}

impl SshCli {
    pub fn new() -> Self {
        Self {
            program: "ssh".into(),
        }
    }

    /// Ruta resuelta del binario (`PATH` y ubicaciones habituales), también para la terminal.
    pub fn program(&self) -> String {
        resolve_program(&self.program)
    }

    async fn run(
        &self,
        c: &SshConnection,
        remote: &str,
        opts: RunOptions,
    ) -> AppResult<ProcessOutput> {
        let out = process::run(&self.program(), &command_args(c, remote), opts).await;
        check(out)
    }
}

fn quick() -> RunOptions {
    RunOptions {
        timeout: Some(QUICK),
        ..RunOptions::default()
    }
}

#[async_trait]
impl SshGateway for SshCli {
    async fn probe(&self, c: &SshConnection) -> AppResult<SshProbeDto> {
        let out = self.run(c, &probe_command(), quick()).await?;
        if out.code != 0 {
            return Err(map_ssh_error(out.code, &out.stderr));
        }
        parse_probe(&out.stdout)
    }

    async fn list_directory(
        &self,
        c: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteDirectoryDto> {
        let out = self.run(c, &list_command(path), quick()).await?;
        parse_listing(&out.stdout)
    }

    async fn find_repositories(
        &self,
        c: &SshConnection,
        root: &RemotePath,
        depth: u8,
        limit: usize,
    ) -> AppResult<RemoteScan> {
        let opts = RunOptions {
            timeout: Some(SCAN),
            ..RunOptions::default()
        };
        let out = self.run(c, &find_command(root, depth, limit), opts).await?;
        Ok(parse_scan(&out.stdout, limit))
    }

    async fn clone_repository(
        &self,
        c: &SshConnection,
        req: &RemoteCloneRequest,
        ctx: &Ctx,
    ) -> AppResult<()> {
        let sink = ctx.sink.clone();
        let opts = RunOptions {
            on_stderr_line: sink,
            cancel: Some(ctx.cancelled.clone()),
            ..RunOptions::default()
        };
        let out = self.run(c, &clone_command(req)?, opts).await?;
        if out.code != 0 {
            return Err(map_remote_git_error(&out.stderr));
        }
        Ok(())
    }

    async fn repository_status(
        &self,
        c: &SshConnection,
        path: &RemotePath,
    ) -> AppResult<RemoteRepoStatusDto> {
        let out = self.run(c, &status_command(path), quick()).await?;
        if out.code != 0 {
            return Err(map_remote_git_error(&out.stderr));
        }
        let st = parse_status_v2(&out.stdout);
        Ok(RemoteRepoStatusDto {
            branch: st.branch,
            dirty_count: u32::try_from(st.files.len()).unwrap_or(u32::MAX),
            ahead: st.ahead,
            behind: st.behind,
        })
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::{SshAuthDto, SshConnectionInputDto};

    use super::*;

    fn conn(auth: SshAuthDto, port: Option<u16>) -> SshConnection {
        SshConnection::from_input(
            "c1",
            &SshConnectionInputDto {
                name: "dev".into(),
                host: "dev.example.com".into(),
                port,
                user: Some("ana".into()),
                auth,
            },
        )
        .unwrap()
    }

    fn p(s: &str) -> RemotePath {
        RemotePath::parse(s).unwrap()
    }

    #[test]
    fn f_24_1_argumentos_no_interactivos_con_agente() {
        let args = command_args(&conn(SshAuthDto::Agent, None), "echo hi");
        assert_eq!(
            args,
            [
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "-o",
                "StrictHostKeyChecking=accept-new",
                "--",
                "ana@dev.example.com",
                "echo hi"
            ]
        );
    }

    #[test]
    fn f_24_1_clave_privada_y_puerto_van_como_argumentos_separados() {
        let c = conn(
            SshAuthDto::Key {
                path: "~/.ssh/id ed25519".into(),
            },
            Some(2222),
        );
        let args = command_args(&c, "true");
        let pos = |v: &str| args.iter().position(|a| a == v).unwrap();
        assert_eq!(args[pos("-i") + 1], "~/.ssh/id ed25519");
        assert_eq!(args[pos("-p") + 1], "2222");
        assert!(args.contains(&"IdentitiesOnly=yes".to_string()));
        // El destino siempre va detrás de `--`: nunca se interpreta como opción.
        assert_eq!(args[pos("--") + 1], "ana@dev.example.com");
    }

    #[test]
    fn f_24_5_la_terminal_es_interactiva_y_entra_en_la_ruta_entrecomillada() {
        let args = terminal_args(&conn(SshAuthDto::Config, None), &p("~/my repo"));
        assert_eq!(args[0], "-t");
        assert!(!args.contains(&"BatchMode=yes".to_string()));
        assert_eq!(
            args.last().unwrap(),
            "cd \"$HOME\"/'my repo' && exec \"$SHELL\" -l"
        );
    }

    #[test]
    fn f_24_2_los_comandos_remotos_entrecomillan_las_rutas() {
        let evil = p("/srv/x'; rm -rf ~; echo '");
        let cmd = list_command(&evil);
        assert!(cmd.starts_with("cd '/srv/x'\\''; rm -rf ~; echo '\\''' || exit 3;"));
        let find = find_command(&p("~/src"), 3, 500);
        assert!(
            find.starts_with("cd \"$HOME\"/'src' || exit 3; pwd; find . -mindepth 1 -maxdepth 4 ")
        );
        assert!(find.ends_with("| head -n 501"));
        assert!(status_command(&p("/r")).starts_with("LC_ALL=C git -C '/r' status --porcelain=v2"));
    }

    #[test]
    fn f_24_4_el_clonado_entrecomilla_url_rama_y_destino() {
        let req = RemoteCloneRequest {
            url: "https://github.com/a/b.git".into(),
            destination: p("~/src/b"),
            branch: Some("feature/x".into()),
            depth: Some(1),
        };
        assert_eq!(
            clone_command(&req).unwrap(),
            "LC_ALL=C git clone --progress --branch 'feature/x' --depth 1 -- 'https://github.com/a/b.git' \"$HOME\"/'src/b'"
        );
    }

    #[test]
    fn audit_a2_el_clonado_rechaza_valores_que_fish_ejecutaria() {
        let evil = "a\\';touch pwned;#".to_string();
        let base = RemoteCloneRequest {
            url: "https://github.com/a/b.git".into(),
            destination: p("~/src/b"),
            branch: None,
            depth: None,
        };
        let by_branch = RemoteCloneRequest {
            branch: Some(evil.clone()),
            ..base.clone()
        };
        let by_url = RemoteCloneRequest { url: evil, ..base };
        for req in [by_branch, by_url] {
            assert_eq!(clone_command(&req).unwrap_err().code, "ssh.unsafe-argument");
        }
    }

    #[test]
    fn f_24_1_interpreta_la_prueba_de_conexion() {
        let out = "Bienvenido al servidor\narka-ssh-ok\nLinux\ngit version 2.43.0\n/home/ana\n";
        let probe = parse_probe(out).unwrap();
        assert_eq!(probe.os, "Linux");
        assert_eq!(probe.git_version.as_deref(), Some("git version 2.43.0"));
        assert_eq!(probe.home, "/home/ana");
        let no_git = parse_probe("arka-ssh-ok\nDarwin\nno-git\n/Users/ana\n").unwrap();
        assert_eq!(no_git.git_version, None);
        assert_eq!(
            parse_probe("basura").unwrap_err().code,
            "ssh.unexpected-output"
        );
    }

    #[test]
    fn f_24_2_interpreta_el_listado_y_marca_repositorios_y_ocultas() {
        let out = "/home/ana\n--arka-ssh--\n./src\n./.config\n./Api\n--arka-ssh--\n./Api/.git\n";
        let dir = parse_listing(out).unwrap();
        assert_eq!(dir.path, "/home/ana");
        assert_eq!(dir.parent.as_deref(), Some("/home"));
        let got: Vec<_> = dir
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.path.as_str(), e.is_repository, e.hidden))
            .collect();
        assert_eq!(
            got,
            [
                (".config", "/home/ana/.config", false, true),
                ("Api", "/home/ana/Api", true, false),
                ("src", "/home/ana/src", false, false),
            ]
        );
        let root = parse_listing("/\n--arka-ssh--\n./srv\n--arka-ssh--\n").unwrap();
        assert_eq!(root.parent, None);
        assert_eq!(root.entries[0].path, "/srv");
        assert!(parse_listing("").is_err());
    }

    #[test]
    fn f_24_3_interpreta_la_busqueda_y_detecta_truncado() {
        let out = "/home/ana/src\n./api/.git\n./group/web/.git\n./c/.git\n";
        let scan = parse_scan(out, 2);
        assert_eq!(
            scan.repositories,
            ["/home/ana/src/api", "/home/ana/src/group/web"]
        );
        assert!(scan.truncated);
        assert!(!parse_scan(out, 5).truncated);
    }

    #[test]
    fn f_24_1_clasifica_los_errores_de_ssh() {
        let code = |c: i32, s: &str| map_ssh_error(c, s).code;
        assert_eq!(code(-1, "spawn ssh ENOENT: x"), "ssh.missing");
        assert_eq!(
            code(255, "ana@h: Permission denied (publickey)."),
            "ssh.auth-failed"
        );
        assert_eq!(
            code(
                255,
                "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\nHost key verification failed."
            ),
            "ssh.host-key"
        );
        assert_eq!(
            code(
                255,
                "ssh: Could not resolve hostname nope: Name or service not known"
            ),
            "ssh.unresolved-host"
        );
        assert_eq!(
            code(255, "ssh: connect to host h port 22: Connection refused"),
            "ssh.unreachable"
        );
        let other = map_ssh_error(255, "algo\nraro\n");
        assert_eq!(
            (other.code.as_str(), other.message.as_str()),
            ("ssh.failed", "raro")
        );
    }

    #[test]
    fn f_24_4_clasifica_los_errores_de_git_remoto() {
        let code = |s: &str| map_remote_git_error(s).code;
        assert_eq!(
            code("fatal: destination path 'b' already exists and is not an empty directory."),
            "clone.destination-exists"
        );
        assert_eq!(
            code("fatal: not a git repository (or any of the parent directories): .git"),
            "ssh.not-a-repository"
        );
        assert_eq!(code("bash: git: command not found"), "ssh.git-missing");
    }

    #[test]
    fn f_24_salidas_del_proceso_se_traducen_a_errores_de_dominio() {
        let out = |code: i32, interrupted| ProcessOutput {
            code,
            stdout: String::new(),
            stderr: "Permission denied".into(),
            interrupted,
        };
        assert_eq!(check(out(255, None)).unwrap_err().code, "ssh.auth-failed");
        assert_eq!(check(out(3, None)).unwrap_err().code, "ssh.path-not-found");
        assert_eq!(
            check(out(0, Some(Interrupted::Cancelled)))
                .unwrap_err()
                .code,
            "ssh.cancelled"
        );
        assert_eq!(
            check(out(0, Some(Interrupted::TimedOut))).unwrap_err().code,
            "ssh.timeout"
        );
        assert!(check(out(1, None)).is_ok());
    }

    /// `sshd` ejecuta el comando remoto como `$SHELL -c <comando>`: lo mismo con `/bin/sh` local
    /// comprueba que los comandos generados funcionan de verdad (y no ejecutan nada inyectado).
    #[cfg(unix)]
    async fn sh(cmd: &str, home: &std::path::Path) -> ProcessOutput {
        process::run(
            "/bin/sh",
            &["-c".to_string(), cmd.to_string()],
            RunOptions {
                env: vec![("HOME".into(), home.to_string_lossy().into_owned())],
                cwd: Some(home.to_path_buf()),
                ..RunOptions::default()
            },
        )
        .await
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn f_24_2_y_f_24_3_los_comandos_remotos_funcionan_en_sh_con_rutas_hostiles() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let weird = "it's $(touch pwned) dir";
        for d in [
            format!("{weird}/api/.git"),
            format!("{weird}/group/web/.git"),
            format!("{weird}/node_modules/dep/.git"),
            format!("{weird}/.hidden/secret/.git"),
            format!("{weird}/plain"),
        ] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        let root = p(&format!("~/{weird}"));

        let out = sh(&list_command(&root), &home).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let dir = parse_listing(&out.stdout).unwrap();
        assert_eq!(dir.path, home.join(weird).to_string_lossy());
        let names: Vec<_> = dir
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.is_repository))
            .collect();
        assert_eq!(
            names,
            [
                (".hidden", false),
                ("api", true),
                ("group", false),
                ("node_modules", false),
                ("plain", false)
            ]
        );

        let out = sh(&find_command(&root, 3, 500), &home).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let scan = parse_scan(&out.stdout, 500);
        let base = home.join(weird).to_string_lossy().into_owned();
        let mut found = scan.repositories.clone();
        found.sort();
        assert_eq!(found, [format!("{base}/api"), format!("{base}/group/web")]);

        let missing = sh(&list_command(&p("~/no existe")), &home).await;
        assert_eq!(missing.code, NO_DIR);
        assert!(!home.join("pwned").exists());
        assert!(!home.join(weird).join("pwned").exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn f_24_4_y_f_24_5_clonar_y_estado_funcionan_en_sh() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let src = home.join("origen");
        std::fs::create_dir_all(&src).unwrap();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(args)
                .current_dir(&src)
                .env("GIT_AUTHOR_NAME", "A")
                .env("GIT_AUTHOR_EMAIL", "a@x")
                .env("GIT_COMMITTER_NAME", "A")
                .env("GIT_COMMITTER_EMAIL", "a@x")
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(src.join("a.txt"), "a").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "init"]);

        let req = RemoteCloneRequest {
            url: src.to_string_lossy().into_owned(),
            destination: p("~/clones/mi copia"),
            branch: Some("main".into()),
            depth: None,
        };
        let out = sh(&clone_command(&req).unwrap(), &home).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let cloned = home.join("clones/mi copia");
        assert!(cloned.join("a.txt").exists());
        std::fs::write(cloned.join("b.txt"), "b").unwrap();

        let out = sh(&status_command(&p("~/clones/mi copia")), &home).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let st = parse_status_v2(&out.stdout);
        assert_eq!(st.branch.as_deref(), Some("main"));
        assert_eq!(st.files.len(), 1);

        let again = sh(&clone_command(&req).unwrap(), &home).await;
        assert_ne!(again.code, 0);
        assert_eq!(
            map_remote_git_error(&again.stderr).code,
            "clone.destination-exists"
        );
    }

    /// Prueba real contra `ARKA_SSH_TEST_HOST` (p. ej. `localhost` con tu clave en ssh-agent).
    #[tokio::test]
    #[ignore = "requiere un servidor SSH accesible sin contraseña"]
    async fn f_24_integracion_real_con_un_servidor_ssh() {
        let host = std::env::var("ARKA_SSH_TEST_HOST").unwrap_or_else(|_| "localhost".into());
        let c = SshConnection::from_input(
            "it",
            &SshConnectionInputDto {
                name: "it".into(),
                host,
                port: None,
                user: None,
                auth: SshAuthDto::Agent,
            },
        )
        .unwrap();
        let ssh = SshCli::new();
        let probe = ssh.probe(&c).await.unwrap();
        assert!(probe.home.starts_with('/'));
        let dir = ssh.list_directory(&c, &RemotePath::home()).await.unwrap();
        assert_eq!(dir.path, probe.home);
    }
}
