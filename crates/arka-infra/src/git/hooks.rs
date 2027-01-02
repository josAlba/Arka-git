//! F-29: hooks de git sobre el sistema de archivos y la CLI de git.
//!
//! - `GitHooks`: carpeta efectiva de hooks (`core.hooksPath` o `.git/hooks`), lectura, renombrado
//!   reversible, ejecución manual (`git hook run` o el script directamente, con args en array) e
//!   instalación sin sobrescribir.
//! - `HookTrace`: detecta con trace2 (`GIT_TRACE2_EVENT`) qué hook hizo fallar una operación.
//! - `HookRunLog`: última salida conocida de cada hook (en memoria, por repositorio).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arka_contract::HookRunDto;
use arka_core::shared::{AppResult, DomainError};
use arka_core::version_control::application::ports::HookGateway;
use arka_core::version_control::domain::{HookFile, HookSnapshot};
use async_trait::async_trait;
use serde_json::Value;

use super::runner::{GitOptions, GitRunner};
use crate::git_args;
use crate::process::{self, RunOptions};

/// Bytes del principio de cada hook que se leen para reconocer al gestor.
const HEAD_BYTES: usize = 2048;
/// Tiempo máximo de «Ejecutar ahora».
const RUN_TIMEOUT: Duration = Duration::from_secs(600);
/// Archivo temporal (dentro de `.git`) con el mensaje de prueba de los hooks de mensaje.
const TEST_MESSAGE_FILE: &str = "ARKA_HOOK_TEST_MSG";
/// Archivos de la raíz que delatan a un gestor de hooks.
const MARKERS: [&str; 11] = [
    ".husky",
    "lefthook.yml",
    ".lefthook.yml",
    "lefthook.yaml",
    ".lefthook.yaml",
    "lefthook.toml",
    ".lefthook.toml",
    "lefthook.json",
    ".lefthook.json",
    ".pre-commit-config.yaml",
    ".pre-commit-config.yml",
];

fn io_error(e: &std::io::Error) -> DomainError {
    DomainError::new("hook.io", format!("No se puede acceder al hook: {e}"))
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

// ───────────────────────────── Última salida conocida ─────────────────────────────

/// Última ejecución de cada hook por repositorio (en memoria durante la sesión).
#[derive(Clone, Default)]
pub struct HookRunLog {
    runs: Arc<Mutex<HashMap<String, Vec<HookRunDto>>>>,
}

fn repo_key(repo: &str) -> String {
    let trimmed = repo.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() { repo } else { trimmed }.to_string()
}

impl HookRunLog {
    pub fn record(&self, repo: &str, run: HookRunDto) {
        let mut map = match self.runs.lock() {
            Ok(m) => m,
            Err(e) => e.into_inner(),
        };
        let list = map.entry(repo_key(repo)).or_default();
        list.retain(|r| r.hook != run.hook);
        list.push(run);
    }

    pub fn runs(&self, repo: &str) -> Vec<HookRunDto> {
        let map = match self.runs.lock() {
            Ok(m) => m,
            Err(e) => e.into_inner(),
        };
        map.get(&repo_key(repo)).cloned().unwrap_or_default()
    }
}

// ───────────────────────────── trace2 ─────────────────────────────

/// Hook que terminó con código distinto de cero según trace2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedHook {
    pub name: String,
    pub code: i32,
    pub duration_ms: u64,
}

/// Busca en los eventos trace2 (`GIT_TRACE2_EVENT`, JSON por línea) el último hook que falló.
///
/// `child_start` con `child_class: "hook"` da el nombre; `child_exit` del mismo proceso (`sid`)
/// y `child_id` da el código y la duración (`t_rel`, en segundos).
pub fn parse_failed_hook(events: &str) -> Option<FailedHook> {
    let mut started: HashMap<(String, u64), String> = HashMap::new();
    let mut failed = None;
    for line in events.lines() {
        let Ok(ev) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let sid = ev["sid"].as_str().unwrap_or_default().to_string();
        let Some(child) = ev["child_id"].as_u64() else {
            continue;
        };
        match ev["event"].as_str() {
            Some("child_start") if ev["child_class"] == "hook" => {
                let name = ev["hook_name"].as_str().unwrap_or_default().to_string();
                started.insert((sid, child), name);
            }
            Some("child_exit") => {
                let Some(name) = started.get(&(sid, child)) else {
                    continue;
                };
                let code = ev["code"]
                    .as_i64()
                    .and_then(|c| i32::try_from(c).ok())
                    .unwrap_or(-1);
                if code != 0 {
                    let secs = ev["t_rel"].as_f64().unwrap_or(0.0).max(0.0);
                    failed = Some(FailedHook {
                        name: name.clone(),
                        code,
                        // Redondeo a milisegundos de una duración positiva y acotada.
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        duration_ms: (secs * 1000.0).round() as u64,
                    });
                }
            }
            _ => {}
        }
    }
    failed
}

/// Subcomandos que ejecutan hooks del lado cliente que pueden hacer fallar la operación.
pub fn runs_hooks(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some("commit" | "push" | "checkout" | "switch" | "merge" | "pull" | "am")
    )
}

static TRACE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Archivo temporal privado para los eventos trace2 de una invocación (se borra al soltarlo).
pub struct HookTrace {
    path: PathBuf,
}

impl HookTrace {
    /// Crea el archivo (nuevo, solo para el usuario); `None` si no se puede.
    pub fn create() -> Option<Self> {
        let n = TRACE_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or_default();
        let path = std::env::temp_dir().join(format!(
            "arka-trace2-{}-{n}-{nanos}.json",
            std::process::id()
        ));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(&path).ok()?;
        Some(Self { path })
    }

    /// Variable de entorno que activa trace2 hacia este archivo.
    pub fn env(&self) -> (String, String) {
        (
            "GIT_TRACE2_EVENT".into(),
            self.path.to_string_lossy().into_owned(),
        )
    }

    pub fn failed_hook(&self) -> Option<FailedHook> {
        parse_failed_hook(&std::fs::read_to_string(&self.path).ok()?)
    }
}

impl Drop for HookTrace {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Error de dominio para una operación que falló por un hook (con su salida y código).
pub fn hook_error(hook: &FailedHook, stdout: &str, stderr: &str) -> DomainError {
    DomainError::new(
        "git.hook-failed",
        format!(
            "El hook «{}» ha fallado con código {}. Revisa su salida.",
            hook.name, hook.code
        ),
    )
    .with_hook(arka_contract::HookFailureDto {
        hook: hook.name.clone(),
        exit_code: hook.code,
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
        duration_ms: hook.duration_ms,
    })
}

// ───────────────────────────── Adaptador ─────────────────────────────

/// F-29: hooks del repositorio.
pub struct GitHooks {
    git: GitRunner,
    log: HookRunLog,
}

impl GitHooks {
    pub fn new(git: GitRunner, log: HookRunLog) -> Self {
        Self { git, log }
    }

    async fn toplevel(&self, repo: &str) -> PathBuf {
        self.git
            .try_exec(repo, &git_args!["rev-parse", "--show-toplevel"])
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map_or_else(|| PathBuf::from(repo), PathBuf::from)
    }

    async fn hooks_path(&self, repo: &str) -> Option<String> {
        self.git
            .try_exec(repo, &git_args!["config", "--get", "core.hooksPath"])
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// Carpeta efectiva: `core.hooksPath` (relativa a la raíz del árbol) o la de `.git`.
    async fn dir(&self, repo: &str) -> (PathBuf, Option<String>) {
        let hooks_path = self.hooks_path(repo).await;
        let dir = match &hooks_path {
            Some(p) => {
                let expanded = match p.strip_prefix("~/") {
                    Some(rest) => std::env::var_os("HOME")
                        .map_or_else(|| PathBuf::from(p), |h| PathBuf::from(h).join(rest)),
                    None => PathBuf::from(p),
                };
                if expanded.is_absolute() {
                    expanded
                } else {
                    self.toplevel(repo).await.join(expanded)
                }
            }
            None => {
                let rel = self
                    .git
                    .try_exec(repo, &git_args!["rev-parse", "--git-path", "hooks"])
                    .await
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|| ".git/hooks".into());
                let p = PathBuf::from(rel);
                if p.is_absolute() {
                    p
                } else {
                    Path::new(repo).join(p)
                }
            }
        };
        (dir, hooks_path)
    }

    /// Archivos de la carpeta por defecto (`<común>/hooks`), que git ignora si `core.hooksPath`
    /// apunta a otra (`dir`). `--git-path hooks` no sirve: ya aplica `core.hooksPath`.
    async fn default_files(&self, repo: &str, dir: &Path) -> Vec<String> {
        let Some(common) = self
            .git
            .try_exec(repo, &git_args!["rev-parse", "--git-common-dir"])
            .await
        else {
            return Vec::new();
        };
        let default = Path::new(repo).join(common.trim()).join("hooks");
        let same = match (default.canonicalize(), dir.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if same {
            return Vec::new();
        }
        // Informativo: si no se puede leer, no hay nada que avisar.
        let mut names: Vec<String> = list_files(&default)
            .unwrap_or_default()
            .into_iter()
            .map(|(name, ..)| name)
            .collect();
        names.sort();
        names
    }

    /// Ruta de un archivo dentro de la carpeta de hooks (sin separadores ni `..`).
    async fn file(&self, repo: &str, file_name: &str) -> AppResult<PathBuf> {
        if file_name.is_empty()
            || file_name.contains(['/', '\\'])
            || file_name == ".."
            || file_name.starts_with('.')
        {
            return Err(DomainError::new("hook.unknown", "Nombre de hook no válido"));
        }
        Ok(self.dir(repo).await.0.join(file_name))
    }
}

fn is_executable(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        true
    }
}

fn read_head(path: &Path, limit: usize) -> std::io::Result<(String, bool)> {
    let file = std::fs::File::open(path)?;
    let mut buf = Vec::new();
    let read = file.take(limit as u64 + 1).read_to_end(&mut buf)?;
    let truncated = read > limit;
    buf.truncate(limit);
    Ok((String::from_utf8_lossy(&buf).into_owned(), truncated))
}

/// Archivos (no carpetas) de `dir`: nombre, ruta y metadatos.
fn list_files(dir: &Path) -> std::io::Result<Vec<(String, PathBuf, std::fs::Metadata)>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        // `metadata` sigue enlaces simbólicos (husky y otros enlazan sus scripts).
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            files.push((name, path, meta));
        }
    }
    Ok(files)
}

#[async_trait]
impl HookGateway for GitHooks {
    async fn snapshot(&self, repo: &str) -> AppResult<HookSnapshot> {
        let (dir, hooks_path) = self.dir(repo).await;
        let mut files = Vec::new();
        // Solo «no existe» equivale a «sin hooks»; cualquier otro fallo (permisos, privacidad de
        // macOS…) se cuenta para no afirmar que el repositorio no tiene hooks.
        let (entries, dir_missing) = match list_files(&dir) {
            Ok(entries) => (entries, false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Vec::new(), true),
            Err(e) => {
                return Err(DomainError::new(
                    "hook.io",
                    format!(
                        "No se puede leer la carpeta de hooks {}: {e}",
                        dir.to_string_lossy()
                    ),
                ));
            }
        };
        for (file_name, path, meta) in entries {
            files.push(HookFile {
                file_name,
                executable: is_executable(&meta),
                head: read_head(&path, HEAD_BYTES)
                    .map(|(h, _)| h)
                    .unwrap_or_default(),
                path: path.to_string_lossy().into_owned(),
            });
        }
        let default_files = match &hooks_path {
            Some(_) => self.default_files(repo, &dir).await,
            None => Vec::new(),
        };
        files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        let root = self.toplevel(repo).await;
        let markers = MARKERS
            .iter()
            .filter(|m| root.join(m).exists())
            .map(|m| (*m).to_string())
            .collect();
        let git_version = self
            .git
            .try_exec(repo, &git_args!["version"])
            .await
            .map(|s| s.trim().to_string());
        Ok(HookSnapshot {
            dir: dir.to_string_lossy().into_owned(),
            hooks_path,
            dir_missing,
            files,
            default_files,
            markers,
            git_version,
            last_runs: self.log.runs(repo),
        })
    }

    async fn read(&self, repo: &str, file_name: &str, limit: usize) -> AppResult<(String, bool)> {
        let path = self.file(repo, file_name).await?;
        read_head(&path, limit).map_err(|e| io_error(&e))
    }

    async fn rename(&self, repo: &str, from: &str, to: &str) -> AppResult<()> {
        let from = self.file(repo, from).await?;
        let to = self.file(repo, to).await?;
        if to.exists() {
            return Err(DomainError::new(
                "hook.exists",
                format!("Ya existe {}", to.to_string_lossy()),
            ));
        }
        std::fs::rename(&from, &to).map_err(|e| io_error(&e))
    }

    async fn run(
        &self,
        repo: &str,
        name: &str,
        message: Option<&str>,
        via_git: bool,
    ) -> AppResult<HookRunDto> {
        let script = self.file(repo, name).await?;
        let message_file = match message {
            Some(msg) => {
                let rel = self
                    .git
                    .exec(
                        repo,
                        &git_args!["rev-parse", "--git-path", TEST_MESSAGE_FILE],
                    )
                    .await?;
                let p = PathBuf::from(rel.trim());
                let p = if p.is_absolute() {
                    p
                } else {
                    Path::new(repo).join(p)
                };
                std::fs::write(&p, format!("{msg}\n")).map_err(|e| io_error(&e))?;
                Some(p)
            }
            None => None,
        };
        let hook_args: Vec<String> = message_file
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let started = Instant::now();
        let out = if via_git {
            let mut args = git_args!["hook", "run", name];
            if !hook_args.is_empty() {
                args.push("--".into());
                args.extend(hook_args);
            }
            let opts = GitOptions {
                timeout: Some(RUN_TIMEOUT),
                ..Default::default()
            };
            self.git.run_raw(Some(repo), &args, &opts).await
        } else {
            // git < 2.36: el script directamente, desde la raíz del árbol como hace git.
            let root = self.toplevel(repo).await;
            #[cfg(windows)]
            let (program, args) = {
                let mut a = vec![script.to_string_lossy().into_owned()];
                a.extend(hook_args);
                ("sh".to_string(), a)
            };
            #[cfg(not(windows))]
            let (program, args) = (script.to_string_lossy().into_owned(), hook_args);
            process::run(
                &program,
                &args,
                RunOptions {
                    cwd: Some(root),
                    timeout: Some(RUN_TIMEOUT),
                    ..Default::default()
                },
            )
            .await
        };
        if let Some(p) = message_file {
            let _ = std::fs::remove_file(p);
        }
        let run = HookRunDto {
            hook: name.to_string(),
            exit_code: out.code,
            stdout: out.stdout,
            stderr: out.stderr,
            duration_ms: millis(started.elapsed()),
            via_git,
            at: now(),
        };
        self.log.record(repo, run.clone());
        Ok(run)
    }

    async fn install(&self, repo: &str, name: &str, content: &str) -> AppResult<()> {
        let path = self.file(repo, name).await?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_error(&e))?;
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o755);
        }
        let mut file = opts.open(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                DomainError::new("hook.exists", format!("Ya existe el hook «{name}»"))
            } else {
                io_error(&e)
            }
        })?;
        file.write_all(content.as_bytes()).map_err(|e| io_error(&e))
    }
}

/// Registra en el log el hook que hizo fallar una operación.
pub fn record_failure(log: &HookRunLog, repo: &str, hook: &FailedHook, stdout: &str, stderr: &str) {
    log.record(
        repo,
        HookRunDto {
            hook: hook.name.clone(),
            exit_code: hook.code,
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
            duration_ms: hook.duration_ms,
            via_git: true,
            at: now(),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACE: &str = r#"{"event":"version","sid":"A","evt":"4","exe":"2.53.0"}
{"event":"child_start","sid":"A","child_id":0,"child_class":"hook","hook_name":"pre-commit","argv":[".git/hooks/pre-commit"]}
{"event":"child_start","sid":"A/B","child_id":0,"child_class":"?","argv":["git","diff"]}
{"event":"child_exit","sid":"A/B","child_id":0,"pid":2,"code":1,"t_rel":0.001}
{"event":"child_exit","sid":"A","child_id":0,"pid":1,"code":3,"t_rel":0.0123}
no es json
"#;

    #[test]
    fn f_29_trace2_identifica_el_hook_que_fallo() {
        assert_eq!(
            parse_failed_hook(TRACE),
            Some(FailedHook {
                name: "pre-commit".into(),
                code: 3,
                duration_ms: 12,
            })
        );
    }

    #[test]
    fn f_29_trace2_sin_hooks_fallidos_no_devuelve_nada() {
        let ok = TRACE.replace("\"code\":3", "\"code\":0");
        assert_eq!(parse_failed_hook(&ok), None);
        assert_eq!(parse_failed_hook(""), None);
    }

    #[test]
    fn f_29_solo_se_trazan_las_operaciones_con_hooks() {
        let a = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert!(runs_hooks(&a(&["commit", "-F", "-"])));
        assert!(runs_hooks(&a(&["push", "--progress"])));
        assert!(runs_hooks(&a(&["switch", "main"])));
        assert!(!runs_hooks(&a(&["status"])));
        assert!(!runs_hooks(&a(&["log"])));
    }

    #[test]
    fn f_29_el_error_lleva_la_salida_y_el_codigo() {
        let e = hook_error(
            &FailedHook {
                name: "pre-push".into(),
                code: 1,
                duration_ms: 5,
            },
            "",
            "tests rotos",
        );
        assert_eq!(e.code, "git.hook-failed");
        let hook = e.hook.unwrap();
        assert_eq!((hook.hook.as_str(), hook.exit_code), ("pre-push", 1));
        assert_eq!(hook.stderr, "tests rotos");
    }

    #[test]
    fn f_29_el_log_guarda_la_ultima_ejecucion_de_cada_hook() {
        let log = HookRunLog::default();
        let run = |code| HookRunDto {
            hook: "pre-commit".into(),
            exit_code: code,
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: 0,
            via_git: true,
            at: String::new(),
        };
        log.record("/r/", run(1));
        log.record("/r", run(0));
        assert_eq!(log.runs("/r").len(), 1);
        assert_eq!(log.runs("/r/")[0].exit_code, 0);
        assert!(log.runs("/otro").is_empty());
    }
}
