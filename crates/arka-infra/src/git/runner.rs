//! `GitRunner`: invoca el binario de git con opciones estables y traduce sus errores a `DomainError`.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use arka_core::audit::domain::AuditOrigin;
use arka_core::integrations::domain::HostCredential;
use arka_core::shared::{AppResult, Ctx, DomainError, Progress};
use async_trait::async_trait;

use super::credential_hosts::{
    ConfiguredUrl, URL_KEYS_PATTERN, credentials_for_hosts, operation_hosts, parse_config_urls,
};
use super::hooks::{HookRunLog, HookTrace, hook_error, record_failure, runs_hooks};
use crate::process::{self, Interrupted, ProcessOutput, RunOptions};

/// Construye un `Vec<String>` de argumentos a partir de `&str`/`String`/`&String`.
#[macro_export]
macro_rules! git_args {
    ($($a:expr),* $(,)?) => { ::std::vec::Vec::<::std::string::String>::from([$(::std::string::String::from($a)),*]) };
}

/// Registro de auditoría de cada comando (F-15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRecord {
    pub origin: AuditOrigin,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub code: i32,
    pub duration: Duration,
    /// Extracto de la salida (`audit_excerpt`); el registro lo sanea y redacta antes de guardarlo.
    pub stdout: String,
    pub stderr: String,
}

pub type CommandAudit = Arc<dyn Fn(&CommandRecord) + Send + Sync>;

/// Opciones de una invocación concreta de git.
#[derive(Clone, Default)]
pub struct GitOptions {
    pub input: Option<String>,
    /// Códigos de salida aceptados (por defecto, solo `0`).
    pub ok_codes: Option<Vec<i32>>,
    pub progress: Option<Progress>,
    pub cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Duración máxima de esta invocación. `None` aplica el límite por defecto del tipo de
    /// comando (`GitTimeouts`); nunca queda sin límite.
    pub timeout: Option<Duration>,
    pub env: Vec<(String, String)>,
}

/// #329: límites por defecto de cada invocación de git, para que ninguna cuelgue la app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitTimeouts {
    /// Red sin hooks (clone, fetch, ls-remote…): se corta tras este tiempo **sin salida**, así
    /// que una transferencia larga que sigue avanzando no se interrumpe.
    pub network: Duration,
    /// Consultas y comandos locales corrientes (status, log, blame, diff…): duración total.
    pub local: Duration,
    /// Operaciones largas o que pueden esperar a un hook o a la firma (gc, fsck, commit,
    /// push, merge, rebase…): duración total.
    pub long: Duration,
}

impl Default for GitTimeouts {
    fn default() -> Self {
        Self {
            network: Duration::from_secs(120),
            local: Duration::from_secs(60),
            long: Duration::from_secs(30 * 60),
        }
    }
}

/// Límite que se aplica a una invocación: total o por inactividad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitLimit {
    Total(Duration),
    Idle(Duration),
}

/// Subcomando y sus argumentos, saltando opciones globales (`-c k=v`, `-C dir`, `--no-pager`…).
fn subcommand(args: &[String]) -> &[String] {
    let mut i = 0;
    while let Some(a) = args.get(i) {
        match a.as_str() {
            "-c" | "-C" => i += 2,
            a if a.starts_with('-') => i += 1,
            _ => break,
        }
    }
    args.get(i..).unwrap_or_default()
}

/// Escriben el índice o el árbol de trabajo: en repos grandes tardan, y cortarlas a los pocos
/// segundos deja el trabajo a medias.
fn writes_tree(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some("add" | "apply" | "clean" | "mv" | "reset" | "restore" | "rm" | "sparse-checkout")
    )
}

/// Operaciones locales que pueden tardar mucho o esperar a una persona (firma, hooks).
fn is_long_command(args: &[String]) -> bool {
    runs_hooks(args)
        || writes_tree(args)
        || matches!(
            args.first().map(String::as_str),
            Some(
                "gc" | "repack"
                    | "prune"
                    | "fsck"
                    | "maintenance"
                    | "rebase"
                    | "cherry-pick"
                    | "revert"
                    | "tag"
                    | "bisect"
                    | "archive"
                    | "filter-branch"
                    | "lfs"
                    | "submodule"
                    | "worktree"
                    | "credential"
                    | "stash"
            )
        )
}

/// #329: límite por defecto de una invocación según su tipo.
pub fn default_limit(args: &[String], timeouts: &GitTimeouts) -> GitLimit {
    let args = subcommand(args);
    if is_long_command(args) {
        GitLimit::Total(timeouts.long)
    } else if is_network_command(args) {
        GitLimit::Idle(timeouts.network)
    } else {
        GitLimit::Total(timeouts.local)
    }
}

impl GitOptions {
    pub fn with_progress(progress: Option<Progress>) -> Self {
        Self {
            progress,
            ..Default::default()
        }
    }
    /// Progreso y cancelación tomados del contexto del mensaje.
    pub fn from_ctx(ctx: &Ctx) -> Self {
        Self {
            progress: ctx.sink.clone(),
            cancel: Some(ctx.cancelled.clone()),
            ..Default::default()
        }
    }
}

/// F-23.2: credenciales por host (cuentas conectadas en Integraciones) para comandos de red.
#[async_trait]
pub trait CredentialSource: Send + Sync {
    async fn credentials(&self) -> Vec<HostCredential>;
}

/// ¿El comando habla con un remoto? Solo a esos se les pasan credenciales.
pub fn is_network_command(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("clone" | "fetch" | "pull" | "push" | "ls-remote") => true,
        Some("remote") => matches!(args.get(1).map(String::as_str), Some("prune" | "update")),
        // F-26: clonar/actualizar submódulos y descargar objetos LFS también van a la red.
        Some("submodule") => matches!(args.get(1).map(String::as_str), Some("update")),
        Some("lfs") => matches!(args.get(1).map(String::as_str), Some("pull" | "fetch")),
        _ => false,
    }
}

/// Configuración de git por entorno (`GIT_CONFIG_COUNT`): para cada host se vacía la lista de
/// helpers y se añade uno que lee usuario y token de variables del propio proceso. El token
/// nunca aparece en la URL, en los argumentos ni en la auditoría.
pub fn credential_env(creds: &[HostCredential]) -> Vec<(String, String)> {
    if creds.is_empty() {
        return Vec::new();
    }
    let mut env = Vec::new();
    let mut n = 0usize;
    for (i, c) in creds.iter().enumerate() {
        let key = format!("credential.https://{}.helper", c.host);
        env.push((format!("GIT_CONFIG_KEY_{n}"), key.clone()));
        env.push((format!("GIT_CONFIG_VALUE_{n}"), String::new()));
        n += 1;
        env.push((format!("GIT_CONFIG_KEY_{n}"), key));
        env.push((
            format!("GIT_CONFIG_VALUE_{n}"),
            format!(
                "!f() {{ test \"$1\" = get && echo \"username=$ARKA_FORGE_USER_{i}\" && echo \"password=$ARKA_FORGE_TOKEN_{i}\"; }}; f"
            ),
        ));
        n += 1;
        env.push((format!("ARKA_FORGE_USER_{i}"), c.username.clone()));
        env.push((format!("ARKA_FORGE_TOKEN_{i}"), c.token.clone()));
    }
    env.push(("GIT_CONFIG_COUNT".into(), n.to_string()));
    env
}

/// Configuración que Arka fija en cada invocación: la del usuario (`~/.gitconfig`) no puede cambiar
/// el formato de lo que se parsea ni de los parches que se vuelven a aplicar.
const PINNED_CONFIG: [&str; 13] = [
    "core.quotepath=false",
    "color.ui=false",
    "color.diff=false",
    "color.status=false",
    "color.branch=false",
    "column.ui=never",
    "column.branch=never",
    "log.showSignature=false",
    // Sin `a/` y `b/`, `git apply` quitaría una carpeta de la ruta y tocaría otro archivo.
    "diff.noprefix=false",
    "diff.mnemonicPrefix=false",
    "diff.srcPrefix=a/",
    "diff.dstPrefix=b/",
    "diff.suppressBlankEmpty=false",
];

/// Opciones de los subcomandos que producen diffs: el diff externo no se anula con `-c`.
const PINNED_DIFF_FLAGS: [&str; 2] = ["--no-ext-diff", "--no-textconv"];

/// `format.noprefix` tampoco (git ignora el valor). No sirve para `git stash show`, que corrompe
/// los prefijos recibidos por opción.
const PINNED_PREFIX_FLAGS: [&str; 2] = ["--src-prefix=a/", "--dst-prefix=b/"];

/// Argumentos completos de una invocación, con la configuración y las opciones de diff fijadas.
fn pinned_args(args: &[String]) -> Vec<String> {
    let mut full: Vec<String> = PINNED_CONFIG
        .iter()
        .flat_map(|c| git_args!["-c", *c])
        .collect();
    let sub = subcommand(args);
    let verb_len = match (
        sub.first().map(String::as_str),
        sub.get(1).map(String::as_str),
    ) {
        (Some("diff" | "show" | "log" | "format-patch" | "diff-tree"), _) => 1,
        (Some("stash"), Some("show")) => 2,
        _ => 0,
    };
    let at = args.len() - sub.len() + verb_len;
    full.extend_from_slice(&args[..at]);
    if verb_len > 0 {
        full.extend(PINNED_DIFF_FLAGS.map(String::from));
    }
    if verb_len == 1 {
        full.extend(PINNED_PREFIX_FLAGS.map(String::from));
    }
    full.extend_from_slice(&args[at..]);
    full
}

/// Ejecutor de git. Clonable y barato de compartir: la ruta del binario se puede cambiar en caliente (Ajustes).
#[derive(Clone)]
pub struct GitRunner {
    git_path: Arc<RwLock<String>>,
    env: Vec<(String, String)>,
    audit: Option<CommandAudit>,
    credentials: Option<Arc<dyn CredentialSource>>,
    /// F-29: donde se guarda la salida de los hooks que hacen fallar una operación.
    hook_log: Option<HookRunLog>,
    timeouts: GitTimeouts,
}

impl Default for GitRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl GitRunner {
    /// Usa `git` del `PATH`.
    pub fn new() -> Self {
        Self::with_git_path(Arc::new(RwLock::new("git".into())))
    }

    /// Comparte la ruta del binario con los ajustes (se lee en cada invocación).
    pub fn with_git_path(git_path: Arc<RwLock<String>>) -> Self {
        Self {
            git_path,
            env: Vec::new(),
            audit: None,
            credentials: None,
            hook_log: None,
            timeouts: GitTimeouts::default(),
        }
    }

    /// #329: cambia los límites por defecto (las opciones de cada llamada siguen mandando).
    pub fn with_timeouts(mut self, timeouts: GitTimeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// Variables de entorno extra para todas las invocaciones (p. ej. identidad en tests).
    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// F-23.2: credenciales de las cuentas conectadas para clone/fetch/pull/push.
    pub fn with_credentials(mut self, source: Arc<dyn CredentialSource>) -> Self {
        self.credentials = Some(source);
        self
    }

    /// F-29: registra la salida de los hooks que hagan fallar una operación.
    pub fn with_hook_log(mut self, log: HookRunLog) -> Self {
        self.hook_log = Some(log);
        self
    }

    pub fn with_audit(mut self, audit: CommandAudit) -> Self {
        self.audit = Some(audit);
        self
    }

    pub fn git_path(&self) -> String {
        self.git_path
            .read()
            .map(|p| p.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn set_git_path(&self, path: impl Into<String>) {
        let path = path.into();
        match self.git_path.write() {
            Ok(mut p) => *p = path,
            Err(e) => *e.into_inner() = path,
        }
    }

    /// F-23.2 / auditoría A3: entorno con las credenciales de los hosts a los que habla `args`.
    /// Vacío si no es un comando de red, no hay cuentas o no se puede determinar el host.
    pub async fn network_credential_env(
        &self,
        cwd: Option<&str>,
        args: &[String],
    ) -> Vec<(String, String)> {
        let Some(source) = &self.credentials else {
            return Vec::new();
        };
        if !is_network_command(args) {
            return Vec::new();
        }
        let urls = match cwd {
            Some(dir) => self.configured_urls(dir, args).await,
            None => Vec::new(),
        };
        let hosts = operation_hosts(args, &urls);
        if hosts.is_empty() {
            return Vec::new();
        }
        credential_env(&credentials_for_hosts(source.credentials().await, &hosts))
    }

    /// URLs de remotos y submódulos del repositorio (`git config`, sin auditoría ni hooks).
    async fn configured_urls(&self, cwd: &str, args: &[String]) -> Vec<ConfiguredUrl> {
        let program = crate::binary::resolve_program(&self.git_path());
        let read = |extra: &[&str]| {
            let mut a = git_args!["config"];
            a.extend(extra.iter().map(|s| (*s).to_string()));
            a.extend(git_args!["--get-regexp", URL_KEYS_PATTERN]);
            let mut env = git_args_env();
            env.extend(self.env.iter().cloned());
            let program = program.clone();
            async move {
                process::run(
                    &program,
                    &a,
                    RunOptions {
                        cwd: Some(PathBuf::from(cwd)),
                        env,
                        timeout: Some(self.timeouts.local),
                        ..RunOptions::default()
                    },
                )
                .await
            }
        };
        let mut urls = parse_config_urls(&read(&[]).await.stdout);
        // `submodule update --init` lee las URLs de `.gitmodules` antes de copiarlas a la config.
        if args.first().map(String::as_str) == Some("submodule") {
            urls.extend(parse_config_urls(
                &read(&["--file", ".gitmodules"]).await.stdout,
            ));
        }
        urls
    }

    /// Ejecuta git y devuelve la salida cruda (sin interpretar el código de salida).
    pub async fn run_raw(
        &self,
        cwd: Option<&str>,
        args: &[String],
        opts: &GitOptions,
    ) -> ProcessOutput {
        self.run_utf8(cwd, args, opts).await.0
    }

    /// Como [`Self::run_raw`], e indica si stdout era UTF-8 válido.
    async fn run_utf8(
        &self,
        cwd: Option<&str>,
        args: &[String],
        opts: &GitOptions,
    ) -> (ProcessOutput, bool) {
        let started = Instant::now();
        let full = pinned_args(args);
        let mut env = git_args_env();
        env.extend(self.env.iter().cloned());
        if cfg!(windows) && is_submodule_deinit(args) {
            env.push(literal_msys_args(std::env::var("MSYS").ok().as_deref()));
        }
        env.extend(self.network_credential_env(cwd, args).await);
        env.extend(opts.env.iter().cloned());
        let limit = opts
            .timeout
            .map_or_else(|| default_limit(args, &self.timeouts), GitLimit::Total);
        let (timeout, idle_timeout) = match limit {
            GitLimit::Total(t) => (Some(t), None),
            GitLimit::Idle(t) => (None, Some(t)),
        };
        let (out, utf8) = process::run_utf8(
            &crate::binary::resolve_program(&self.git_path()),
            &full,
            RunOptions {
                cwd: cwd.map(PathBuf::from),
                input: opts.input.clone(),
                env,
                timeout,
                idle_timeout,
                on_stderr_line: opts.progress.clone(),
                cancel: opts.cancel.clone(),
            },
        )
        .await;
        if let Some(audit) = &self.audit {
            audit(&CommandRecord {
                origin: AuditOrigin::Git,
                command: "git".into(),
                args: args.to_vec(),
                cwd: cwd.map(str::to_string),
                code: out.code,
                duration: started.elapsed(),
                stdout: crate::audit::audit_excerpt(&out.stdout),
                stderr: crate::audit::audit_excerpt(&out.stderr),
            });
        }
        (out, utf8)
    }

    /// Ejecuta git; si el código no está en `ok_codes`, traduce el error.
    ///
    /// F-29.2: en las operaciones que ejecutan hooks (commit, push, checkout…) se activa trace2
    /// hacia un archivo temporal; si falla por un hook, el error lleva su nombre, código y salida.
    pub async fn exec_with(
        &self,
        cwd: Option<&str>,
        args: &[String],
        opts: &GitOptions,
    ) -> AppResult<String> {
        let ok_codes = opts.ok_codes.as_deref().unwrap_or(&[0]);
        let trace = runs_hooks(args).then(HookTrace::create).flatten();
        let Some(trace) = trace else {
            return check(self.run_raw(cwd, args, opts).await, ok_codes);
        };
        let mut traced = opts.clone();
        traced.env.push(trace.env());
        let out = self.run_raw(cwd, args, &traced).await;
        if out.interrupted.is_some() || ok_codes.contains(&out.code) {
            return check(out, ok_codes);
        }
        match trace.failed_hook() {
            Some(hook) => {
                if let (Some(log), Some(repo)) = (&self.hook_log, cwd) {
                    record_failure(log, repo, &hook, &out.stdout, &out.stderr);
                }
                Err(hook_error(&hook, &out.stdout, &out.stderr))
            }
            None => check(out, ok_codes),
        }
    }

    pub async fn exec(&self, cwd: &str, args: &[String]) -> AppResult<String> {
        self.exec_with(Some(cwd), args, &GitOptions::default())
            .await
    }

    /// Como `exec`, pero falla con `git.not-utf8` si la salida no es UTF-8 válido: para lo que se
    /// vuelve a escribir en disco, donde un `U+FFFD` sería una corrupción silenciosa.
    pub async fn exec_utf8(&self, cwd: &str, args: &[String]) -> AppResult<String> {
        let (out, utf8) = self.run_utf8(Some(cwd), args, &GitOptions::default()).await;
        let stdout = check(out, &[0])?;
        if utf8 {
            Ok(stdout)
        } else {
            Err(DomainError::new(
                "git.not-utf8",
                "El contenido no está en UTF-8 y se corrompería al escribirlo.",
            ))
        }
    }

    /// Como `exec`, pero `None` si el comando falla (consultas opcionales).
    pub async fn try_exec(&self, cwd: &str, args: &[String]) -> Option<String> {
        self.exec(cwd, args).await.ok()
    }

    /// F-39.6: lanza git como proceso aparte (herramientas externas de diff/merge) sin esperar a
    /// que termine ni usar shell. Solo falla si el proceso no arranca; queda en la auditoría.
    pub fn spawn_detached(&self, cwd: &str, args: &[String]) -> AppResult<()> {
        let program = crate::binary::resolve_program(&self.git_path());
        let mut cmd = tokio::process::Command::new(&program);
        cmd.args(args)
            .current_dir(cwd)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(false);
        for (k, v) in git_args_env().iter().chain(self.env.iter()) {
            if k != "LC_ALL" {
                cmd.env(k, v);
            }
        }
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let started = Instant::now();
        let spawned = cmd.spawn();
        let code = if spawned.is_ok() { 0 } else { -1 };
        if let Some(audit) = &self.audit {
            audit(&CommandRecord {
                origin: AuditOrigin::Git,
                command: "git".into(),
                args: args.to_vec(),
                cwd: Some(cwd.to_string()),
                code,
                duration: started.elapsed(),
                stdout: String::new(),
                stderr: spawned
                    .as_ref()
                    .err()
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            });
        }
        match spawned {
            Ok(mut child) => {
                // Recoge el proceso cuando termine para no dejar zombis.
                tokio::spawn(async move {
                    let _ = child.wait().await;
                });
                Ok(())
            }
            Err(e) => Err(DomainError::new(
                "external-tool.launch-failed",
                format!("No se pudo lanzar git: {e}"),
            )),
        }
    }
}

fn git_args_env() -> Vec<(String, String)> {
    vec![
        ("GIT_TERMINAL_PROMPT".into(), "0".into()),
        ("LC_ALL".into(), "C".into()),
        ("GIT_OPTIONAL_LOCKS".into(), "0".into()),
    ]
}

/// Solo `deinit`, que vacía carpetas y recibe rutas relativas con `/`: sin comodines, MSYS tampoco
/// interpreta las barras invertidas, y `submodule add C:\repo` guardaría una URL rota.
fn is_submodule_deinit(args: &[String]) -> bool {
    matches!(subcommand(args), [first, second, ..] if first == "submodule" && second == "deinit")
}

/// En Windows `git submodule` es un script y MSYS expande los comodines de sus argumentos antes de
/// ejecutarlo: `lib[1]` llegaría como `lib1` y se quitaría otro submódulo. Conserva las opciones que
/// ya tuviera el usuario.
fn literal_msys_args(current: Option<&str>) -> (String, String) {
    let options = current.unwrap_or_default().trim();
    ("MSYS".into(), format!("{options} noglob").trim().into())
}

/// Convierte una salida de proceso en resultado según los códigos aceptados.
pub fn check(out: ProcessOutput, ok_codes: &[i32]) -> AppResult<String> {
    match out.interrupted {
        Some(Interrupted::Cancelled) => {
            return Err(DomainError::new("git.cancelled", "Operación cancelada"));
        }
        Some(Interrupted::TimedOut) => {
            return Err(DomainError::new(
                "git.timeout",
                "git ha tardado demasiado y se ha detenido",
            ));
        }
        None => {}
    }
    if ok_codes.contains(&out.code) {
        Ok(out.stdout)
    } else {
        let text = if out.stderr.trim().is_empty() {
            &out.stdout
        } else {
            &out.stderr
        };
        Err(map_git_error(text, out.code))
    }
}

/// Traduce errores de git a códigos de dominio estables.
pub fn map_git_error(stderr: &str, code: i32) -> DomainError {
    let s = stderr.trim();
    let lower = s.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    // Equivalente a /A.*B/ (en la misma línea).
    let seq = |a: &str, b: &str| {
        lower
            .lines()
            .any(|l| l.find(a).is_some_and(|i| l[i + a.len()..].contains(b)))
    };

    let rule: Option<(&str, &str)> = if has(&["not a git repository"]) {
        Some((
            "git.not-a-repository",
            "Esta carpeta no es un repositorio git",
        ))
    } else if has(&[
        ".lock': file exists",
        "another git process seems to be running",
    ]) {
        Some((
            "git.stale-lock",
            "El repositorio está bloqueado por un archivo .lock de otra operación de git. Si no hay ningún git en marcha, límpialo desde «Salud» del repositorio.",
        ))
    } else if has(&[
        "authentication failed",
        "could not read username",
        "permission denied (publickey)",
    ]) {
        Some((
            "git.auth-failed",
            "Error de autenticación con el remoto. Revisa tus credenciales o claves SSH.",
        ))
    } else if has(&[
        "not possible to fast-forward",
        "not possible to fast forward",
    ]) {
        Some((
            "git.not-fast-forward",
            "La rama destino no puede avanzar en línea recta. Usa un merge normal o rebase.",
        ))
    } else if has(&["stale info", "but expected"]) {
        Some((
            "git.lease-failed",
            "El remoto cambió desde la previsualización y el lease ha abortado el push. Actualiza la vista y vuelve a intentarlo.",
        ))
    } else if seq("[rejected]", "(fetch first)")
        || has(&["non-fast-forward", "updates were rejected"])
    {
        Some((
            "git.push-rejected",
            "El remoto tiene cambios que no tienes. Haz pull antes de subir.",
        ))
    } else if has(&[
        "has no upstream branch",
        "no upstream configured",
        "there is no tracking information",
    ]) {
        Some((
            "git.no-upstream",
            "La rama no tiene rama remota asociada. Súbela con \"Publicar rama\".",
        ))
    } else if seq("your local changes ", " would be overwritten") {
        Some((
            "git.local-changes",
            "Tienes cambios locales que se sobrescribirían. Haz commit o stash primero.",
        ))
    } else if has(&["conflict", "automatic merge failed", "fix conflicts"]) {
        Some(("git.conflict", "Hay conflictos que resolver."))
    } else if has(&["not fully merged"]) {
        Some((
            "git.branch-not-merged",
            "La rama no está mergeada. Usa \"forzar\" si estás seguro.",
        ))
    } else if has(&["already exists"]) {
        Some(("git.already-exists", "Ya existe."))
    } else if has(&["could not resolve host", "unable to access"]) {
        Some((
            "git.network",
            "No se puede conectar con el remoto. Revisa tu conexión.",
        ))
    } else if has(&["enoent", "command not found", "not recognized"]) {
        Some((
            "git.not-installed",
            "No se encuentra git. Instálalo o indica su ruta en Ajustes.",
        ))
    } else {
        None
    };
    match rule {
        Some((c, m)) => DomainError::new(c, m),
        None => {
            let last = s.lines().rfind(|l| !l.trim().is_empty());
            DomainError::new(
                "git.failed",
                last.map_or_else(|| format!("git terminó con código {code}"), str::to_string),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cred(host: &str, user: &str, token: &str) -> HostCredential {
        HostCredential {
            host: host.into(),
            username: user.into(),
            token: token.into(),
        }
    }

    #[test]
    fn f_26_5_solo_la_retirada_de_submodulos_desactiva_los_comodines() {
        assert!(is_submodule_deinit(&git_args![
            "--literal-pathspecs",
            "submodule",
            "deinit",
            "-f",
            "--",
            "lib[1]"
        ]));
        assert!(!is_submodule_deinit(&git_args![
            "submodule",
            "add",
            "C:\\repo",
            "lib"
        ]));
        assert!(!is_submodule_deinit(&git_args!["submodule"]));
    }

    #[test]
    fn f_26_5_msys_no_expande_las_rutas_y_conserva_las_opciones_del_usuario() {
        let value = |current| literal_msys_args(current).1;
        assert_eq!(value(None), "noglob");
        assert_eq!(
            value(Some("winsymlinks:nativestrict")),
            "winsymlinks:nativestrict noglob"
        );
    }

    #[test]
    fn f_23_2_solo_los_comandos_de_red_reciben_credenciales() {
        let a = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert!(is_network_command(&a(&["clone", "--progress"])));
        assert!(is_network_command(&a(&["push", "origin"])));
        assert!(is_network_command(&a(&["remote", "prune", "origin"])));
        assert!(!is_network_command(&a(&["remote", "-v"])));
        assert!(!is_network_command(&a(&["status"])));
    }

    #[test]
    fn f_23_2_el_entorno_no_pone_el_token_en_la_configuracion() {
        let env = credential_env(&[cred("github.com", "x-access-token", "ghp_secreto")]);
        let get = |k: &str| {
            env.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("GIT_CONFIG_COUNT"), Some("2"));
        assert_eq!(
            get("GIT_CONFIG_KEY_0"),
            Some("credential.https://github.com.helper")
        );
        assert_eq!(get("GIT_CONFIG_VALUE_0"), Some(""));
        assert!(!get("GIT_CONFIG_VALUE_1").unwrap().contains("ghp_secreto"));
        assert_eq!(get("ARKA_FORGE_TOKEN_0"), Some("ghp_secreto"));
        assert!(credential_env(&[]).is_empty());
    }

    struct FixedCredentials(Vec<HostCredential>);

    #[async_trait]
    impl CredentialSource for FixedCredentials {
        async fn credentials(&self) -> Vec<HostCredential> {
            self.0.clone()
        }
    }

    /// Auditoría A3: un push a GitHub no exporta el token de GitLab (ni otros) al entorno de git.
    #[tokio::test]
    async fn audit_a3_solo_se_exporta_el_token_del_host_del_remoto() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().to_str().unwrap();
        let git = GitRunner::new().with_credentials(Arc::new(FixedCredentials(vec![
            cred("github.com", "x-access-token", "tok-github"),
            cred("gitlab.com", "oauth2", "tok-gitlab"),
        ])));
        git.exec(repo, &git_args!["init", "-q"]).await.unwrap();
        git.exec(
            repo,
            &git_args!["remote", "add", "origin", "https://github.com/a/b.git"],
        )
        .await
        .unwrap();
        let tokens = |env: Vec<(String, String)>| {
            env.into_iter()
                .filter(|(k, _)| k.starts_with("ARKA_FORGE_TOKEN_"))
                .map(|(_, v)| v)
                .collect::<Vec<_>>()
        };
        let push = git
            .network_credential_env(Some(repo), &git_args!["push", "origin", "main"])
            .await;
        assert_eq!(tokens(push), ["tok-github"]);
        let unknown = git
            .network_credential_env(Some(repo), &git_args!["push", "otro"])
            .await;
        assert!(unknown.is_empty());
        let local = git
            .network_credential_env(Some(repo), &git_args!["status"])
            .await;
        assert!(local.is_empty());
    }

    /// Integración real: `git credential fill` usa el helper inyectado para su host y no otro.
    #[tokio::test]
    async fn f_23_2_git_obtiene_usuario_y_token_del_helper() {
        let git = GitRunner::new();
        let opts = GitOptions {
            input: Some("protocol=https\nhost=gitlab.com\n\n".into()),
            env: credential_env(&[
                cred("github.com", "x-access-token", "tok-github"),
                cred("gitlab.com", "oauth2", "tok-gitlab"),
            ]),
            ..Default::default()
        };
        let out = git
            .exec_with(None, &git_args!["credential", "fill"], &opts)
            .await
            .unwrap();
        assert!(out.contains("username=oauth2"), "{out}");
        assert!(out.contains("password=tok-gitlab"), "{out}");
    }

    #[test]
    fn traduce_errores_de_git_a_codigos_estables() {
        let cases = [
            (
                "fatal: not a git repository (or any of the parent directories): .git",
                "git.not-a-repository",
            ),
            (
                " ! [rejected]        main -> main (fetch first)\nerror: failed to push",
                "git.push-rejected",
            ),
            (
                " ! [rejected]        main -> main (stale info)\nerror: failed to push",
                "git.lease-failed",
            ),
            (
                "fatal: The current branch x has no upstream branch.",
                "git.no-upstream",
            ),
            (
                "error: The branch 'x' is not fully merged.",
                "git.branch-not-merged",
            ),
            (
                "fatal: unable to access 'https://x/': Could not resolve host: x",
                "git.network",
            ),
            (
                "fatal: Authentication failed for 'https://x/'",
                "git.auth-failed",
            ),
            (
                "error: Your local changes to the following files would be overwritten by checkout",
                "git.local-changes",
            ),
            (
                "fatal: Not possible to fast-forward, aborting.",
                "git.not-fast-forward",
            ),
            (
                "CONFLICT (content): Merge conflict in a.txt",
                "git.conflict",
            ),
            (
                "fatal: a branch named 'x' already exists",
                "git.already-exists",
            ),
            ("spawn git ENOENT", "git.not-installed"),
            (
                "fatal: Unable to create '/r/.git/index.lock': File exists.\n\nAnother git process seems to be running in this repository",
                "git.stale-lock",
            ),
            ("algo raro", "git.failed"),
        ];
        for (stderr, code) in cases {
            assert_eq!(map_git_error(stderr, 1).code, code, "{stderr}");
        }
    }

    #[test]
    fn f_329_cada_comando_tiene_un_limite_por_defecto() {
        let t = GitTimeouts::default();
        let limit =
            |v: &[&str]| default_limit(&v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>(), &t);
        assert_eq!(limit(&["fetch", "--all"]), GitLimit::Idle(t.network));
        assert_eq!(limit(&["clone", "x", "y"]), GitLimit::Idle(t.network));
        assert_eq!(limit(&["status"]), GitLimit::Total(t.local));
        assert_eq!(limit(&["blame", "--porcelain"]), GitLimit::Total(t.local));
        assert_eq!(limit(&["gc", "--prune=now"]), GitLimit::Total(t.long));
        // push ejecuta hooks (pre-push) que pueden callar mucho rato: límite total largo.
        assert_eq!(limit(&["push", "origin"]), GitLimit::Total(t.long));
        assert_eq!(
            limit(&["-c", "commit.gpgsign=true", "commit", "-m", "x"]),
            GitLimit::Total(t.long)
        );
        // Escriben índice o árbol: cortarlas pronto en un repo grande deja el trabajo a medias.
        for writer in [
            "add",
            "apply",
            "checkout",
            "clean",
            "mv",
            "reset",
            "restore",
            "rm",
            "sparse-checkout",
            "switch",
        ] {
            assert_eq!(limit(&[writer]), GitLimit::Total(t.long), "{writer}");
        }
        assert!(t.network <= Duration::from_secs(120));
    }

    #[test]
    fn los_diffs_no_usan_programas_externos_y_el_resto_no_cambia() {
        let tail = |v: &[&str]| {
            pinned_args(&v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>())
                .split_off(PINNED_CONFIG.len() * 2)
                .join(" ")
        };
        assert_eq!(
            tail(&["diff", "--cached", "--", "a"]),
            "diff --no-ext-diff --no-textconv --src-prefix=a/ --dst-prefix=b/ --cached -- a"
        );
        assert_eq!(
            tail(&["stash", "show", "stash@{0}"]),
            "stash show --no-ext-diff --no-textconv stash@{0}"
        );
        assert_eq!(tail(&["stash", "pop"]), "stash pop");
        assert_eq!(
            tail(&["--literal-pathspecs", "add", "--", "diff"]),
            "--literal-pathspecs add -- diff"
        );
        assert_eq!(tail(&["--version"]), "--version");
        assert_eq!(tail(&["-c"]), "-c");
    }

    #[test]
    fn el_error_generico_usa_la_ultima_linea_o_el_codigo() {
        assert_eq!(map_git_error("uno\ndos\n\n", 2).message, "dos");
        assert_eq!(map_git_error("", 128).message, "git terminó con código 128");
    }

    #[test]
    fn el_rechazo_exige_fetch_first_en_la_misma_linea() {
        assert_ne!(
            map_git_error("[rejected]\n(fetch first)", 1).code,
            "git.push-rejected"
        );
    }

    #[tokio::test]
    async fn la_ruta_de_git_se_puede_cambiar_en_caliente() {
        let path = Arc::new(RwLock::new("arka-git-inexistente".to_string()));
        let git = GitRunner::with_git_path(path.clone());
        let e = git.exec(".", &git_args!["--version"]).await.unwrap_err();
        assert_eq!(e.code, "git.not-installed");
        git.set_git_path("git");
        assert!(
            git.exec(".", &git_args!["--version"])
                .await
                .unwrap()
                .starts_with("git version")
        );
        assert_eq!(*path.read().unwrap(), "git");
    }

    #[tokio::test]
    async fn acepta_codigos_extra_y_audita() {
        let seen = Arc::new(std::sync::Mutex::new(Vec::<CommandRecord>::new()));
        let s = seen.clone();
        let git = GitRunner::new().with_audit(Arc::new(move |r| s.lock().unwrap().push(r.clone())));
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().to_str().unwrap();
        let e = git
            .exec(cwd, &git_args!["rev-parse", "--git-dir"])
            .await
            .unwrap_err();
        assert_eq!(e.code, "git.not-a-repository");
        let opts = GitOptions {
            ok_codes: Some(vec![128]),
            ..Default::default()
        };
        assert!(
            git.exec_with(Some(cwd), &git_args!["rev-parse", "--git-dir"], &opts)
                .await
                .is_ok()
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].origin, AuditOrigin::Git);
        assert_eq!(seen[0].args, vec!["rev-parse", "--git-dir"]);
        assert_eq!(seen[0].code, 128);
        assert!(
            seen[0].stderr.contains("not a git repository"),
            "{}",
            seen[0].stderr
        );
    }

    #[tokio::test]
    async fn f_15_el_git_runner_se_integra_con_el_registro_de_auditoria() {
        let log = Arc::new(crate::audit::AuditLog::new(10));
        let git = GitRunner::new().with_audit(log.hook());
        git.exec(".", &git_args!["--version"]).await.unwrap();
        let entries = arka_core::audit::application::ports::AuditTrail::list(
            log.as_ref(),
            &Default::default(),
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].origin, AuditOrigin::Git);
        assert_eq!(entries[0].args, ["--version"]);
        assert!(
            entries[0].summary.starts_with("git version"),
            "{:?}",
            entries[0]
        );
    }
}
