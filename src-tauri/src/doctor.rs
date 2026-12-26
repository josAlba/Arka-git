//! F-21.26: `arka doctor` — diagnóstico de solo lectura del índice y MCP.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{DoctorSeverityDto, McpStatusDto, MemoryDoctorDto};
use arka_core::memory::application::handlers::MemoryService;
use arka_core::memory::application::null::{NullEnricher, NullHistory};
use arka_core::memory::application::{McpControl, MemoryStore, RepoSource};
use arka_infra::GitRunner;
use arka_infra::memory::{MemoryIndexer, MemoryRepoSource, SqliteMemoryStore};

/// Implementación mínima para el diagnóstico sin arrancar MCP.
struct NullMcp;

impl McpControl for NullMcp {
    fn status(&self) -> McpStatusDto {
        McpStatusDto {
            enabled: false,
            running: false,
            host: "127.0.0.1".into(),
            message: Some("MCP no iniciado en este proceso".into()),
            ..Default::default()
        }
    }
    fn start(&self) -> arka_core::shared::AppResult<()> {
        Ok(())
    }
    fn stop(&self) -> arka_core::shared::AppResult<()> {
        Ok(())
    }
    fn configure(
        &self,
        client: &str,
        _repo: Option<&str>,
        _write: bool,
    ) -> arka_core::shared::AppResult<arka_contract::McpClientConfigDto> {
        Ok(arka_contract::McpClientConfigDto {
            client: client.into(),
            guidance: "Configura MCP desde Opciones en la aplicación.".into(),
            ..Default::default()
        })
    }
    fn revoke(&self, _client: &str) -> arka_core::shared::AppResult<()> {
        Ok(())
    }
}

/// Directorio de datos por defecto cuando no se ejecuta dentro de Tauri.
pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ARKA_USER_DATA") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/dev.arka.git")
    } else if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or(home)
            .join("dev.arka.git")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"))
            .join("dev.arka.git")
    }
}

fn home() -> String {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default()
}

const USAGE: &str = "\
arka doctor [--repo <ruta>] [--json]
  --repo  repositorio a diagnosticar (por defecto, el directorio actual)
  --json  salida legible por máquina
Código de salida: 0 sano, 1 avisos, 2 errores.";

/// Resultado del doctor, antes de decidir cómo mostrarlo.
#[derive(Debug, PartialEq, Eq)]
struct Output {
    text: String,
    /// Va a la salida de error.
    error: bool,
    code: i32,
}

impl Output {
    fn show(&self, json: bool) {
        if needs_dialog(stdout_available(), json) {
            show_dialog(self);
        } else if self.error {
            eprintln!("{}", self.text);
        } else {
            println!("{}", self.text);
        }
    }
}

/// En Windows la app no tiene consola: lanzada desde una terminal sin redirigir, lo impreso se
/// pierde y se muestra en un cuadro de diálogo. Con `--json` nunca: lo espera un programa.
fn needs_dialog(stdout_available: bool, json: bool) -> bool {
    !stdout_available && !json
}

#[cfg(windows)]
fn stdout_available() -> bool {
    use std::os::windows::io::AsRawHandle;
    // Sin consola ni redirección, `GetStdHandle` devuelve 0 (o INVALID_HANDLE_VALUE).
    let handle = std::io::stdout().as_raw_handle() as isize;
    handle != 0 && handle != -1
}

#[cfg(not(windows))]
fn stdout_available() -> bool {
    true
}

#[cfg(windows)]
fn show_dialog(output: &Output) {
    let level = if output.code == 0 {
        rfd::MessageLevel::Info
    } else {
        rfd::MessageLevel::Warning
    };
    rfd::MessageDialog::new()
        .set_level(level)
        .set_title("Arka doctor")
        .set_description(output.text.as_str())
        .show();
}

#[cfg(not(windows))]
fn show_dialog(_output: &Output) {}

/// Argumentos de `arka doctor` ya validados.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Diagnose { repo: Option<PathBuf>, json: bool },
}

/// #337: `--repo` exige una ruta (no otra opción) y solo se admite un repositorio.
fn parse_args(args: &[String]) -> Result<Command, String> {
    let mut repo = None;
    let mut json = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let path = match arg.as_str() {
            "--json" => {
                json = true;
                continue;
            }
            "-h" | "--help" => return Ok(Command::Help),
            "--repo" => match iter.next() {
                Some(value) if !value.starts_with('-') => value,
                _ => return Err("--repo necesita una ruta".into()),
            },
            other if !other.starts_with('-') => other,
            other => return Err(format!("Argumento desconocido: {other}")),
        };
        if repo.replace(PathBuf::from(path)).is_some() {
            return Err("Solo se puede diagnosticar un repositorio".into());
        }
    }
    Ok(Command::Diagnose { repo, json })
}

/// Ejecuta el doctor y devuelve el código de salida sugerido.
pub fn run(args: &[String]) -> i32 {
    let output = execute(args);
    output.show(args.iter().any(|a| a == "--json"));
    output.code
}

fn execute(args: &[String]) -> Output {
    let (repo, json) = match parse_args(args) {
        Ok(Command::Help) => {
            return Output {
                text: USAGE.into(),
                error: true,
                code: 0,
            };
        }
        Ok(Command::Diagnose { repo, json }) => (repo, json),
        Err(message) => {
            return Output {
                text: format!("{message}\n{USAGE}"),
                error: true,
                code: 2,
            };
        }
    };
    let repo =
        repo.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let result = if repo.is_dir() {
        diagnose(&default_data_dir(), &repo)
    } else {
        Err(arka_core::shared::DomainError::new(
            "doctor.repo",
            format!("No existe la carpeta {}", repo.display()),
        ))
    };
    match result {
        Ok(report) => Output {
            text: report_text(&report, json),
            error: false,
            code: report.exit_code,
        },
        Err(e) if json => Output {
            text: serde_json::json!({"error": e.code, "message": e.message}).to_string(),
            error: false,
            code: 2,
        },
        Err(e) => Output {
            text: format!("Error: {}", e.message),
            error: true,
            code: 2,
        },
    }
}

/// Diagnóstico de solo lectura: no crea ni migra la base de memoria (F-21.26).
fn diagnose(data: &Path, repo: &Path) -> arka_core::shared::AppResult<MemoryDoctorDto> {
    let store: Arc<dyn MemoryStore> = Arc::new(SqliteMemoryStore::open_read_only(data, home())?);
    let source: Arc<dyn RepoSource> = Arc::new(MemoryRepoSource::new(GitRunner::new(), home()));
    let indexer = Arc::new(MemoryIndexer::new(store.clone(), source.clone(), home()));
    let service = MemoryService::new(
        store,
        source,
        Arc::new(NullHistory),
        Arc::new(NullEnricher),
        indexer,
        Arc::new(NullMcp),
        home(),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| arka_core::shared::DomainError::new("doctor.runtime", e.to_string()))?;
    runtime.block_on(service.doctor(Some(repo.to_string_lossy().as_ref())))
}

fn severity_label(s: DoctorSeverityDto) -> &'static str {
    match s {
        DoctorSeverityDto::Ok => "OK",
        DoctorSeverityDto::Info => "INFO",
        DoctorSeverityDto::Warning => "AVISO",
        DoctorSeverityDto::Error => "ERROR",
    }
}

fn report_text(report: &MemoryDoctorDto, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(report).unwrap_or_default();
    }
    let mut lines = vec![match &report.repo {
        Some(repo) => format!("Arka doctor · {repo}"),
        None => "Arka doctor".to_string(),
    }];
    for check in &report.checks {
        lines.push(format!(
            "  [{:5}] {:<24} {}",
            severity_label(check.severity),
            check.title,
            check.detail
        ));
        if let Some(hint) = &check.hint {
            lines.push(format!("          → {hint}"));
        }
    }
    lines.push(format!(
        "Resultado: {}",
        match report.worst {
            Some(DoctorSeverityDto::Error) => "error",
            Some(DoctorSeverityDto::Warning) => "avisos",
            _ => "sano",
        }
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn f_21_26_sin_salida_visible_el_informe_va_a_un_dialogo_salvo_en_json() {
        assert!(needs_dialog(false, false));
        assert!(!needs_dialog(false, true), "lo espera un programa");
        assert!(!needs_dialog(true, false));
    }

    #[test]
    fn f_21_26_ayuda_errores_e_informe_conservan_su_codigo() {
        let help = execute(&args(&["-h"]));
        assert_eq!((help.code, help.text.as_str()), (0, USAGE));

        let unknown = execute(&args(&["--force"]));
        assert_eq!(unknown.code, 2);
        assert!(unknown.error && unknown.text.starts_with("Argumento desconocido: --force"));

        let missing = execute(&args(&["--json", "/arka/no/existe"]));
        assert_eq!(missing.code, 2);
        assert!(!missing.error, "el JSON va siempre a la salida estándar");
        let json: serde_json::Value = serde_json::from_str(&missing.text).unwrap();
        assert_eq!(json["error"], "doctor.repo");
    }

    #[test]
    fn f_21_26_el_informe_de_texto_lista_las_comprobaciones_y_el_resultado() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let report = diagnose(&data.path().join("datos"), repo.path()).unwrap();

        let text = report_text(&report, false);

        assert!(text.starts_with("Arka doctor"));
        assert!(report.checks.iter().all(|c| text.contains(&c.title)));
        assert!(text.lines().last().unwrap().starts_with("Resultado: "));
    }

    #[test]
    fn f_21_26_repo_seguido_de_opcion_es_un_error() {
        assert!(parse_args(&args(&["--repo", "--json"])).is_err());
        assert!(parse_args(&args(&["--repo"])).is_err());
    }

    #[test]
    fn f_21_26_acepta_repo_y_json_en_cualquier_orden() {
        let expected = Command::Diagnose {
            repo: Some(PathBuf::from("/tmp/r")),
            json: true,
        };
        assert_eq!(
            parse_args(&args(&["--repo", "/tmp/r", "--json"])),
            Ok(expected)
        );
        assert_eq!(
            parse_args(&args(&["--json", "/tmp/r"])),
            Ok(Command::Diagnose {
                repo: Some(PathBuf::from("/tmp/r")),
                json: true,
            })
        );
        assert_eq!(parse_args(&args(&["-h"])), Ok(Command::Help));
    }

    #[test]
    fn f_21_26_rechaza_opciones_desconocidas_y_varios_repos() {
        assert!(parse_args(&args(&["--force"])).is_err());
        assert!(parse_args(&args(&["/a", "--repo", "/b"])).is_err());
    }

    #[test]
    fn f_21_26_diagnostico_no_crea_la_base_de_memoria() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let dir = data.path().join("datos");

        let report = diagnose(&dir, repo.path()).unwrap();

        assert!(!report.checks.is_empty());
        assert!(!dir.exists(), "el doctor es de solo lectura");
    }

    #[test]
    fn f_21_26_diagnostico_lee_una_base_existente() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        drop(SqliteMemoryStore::new(data.path(), home()).unwrap());

        let report = diagnose(data.path(), repo.path()).unwrap();

        assert!(!report.checks.is_empty());
    }
}
