//! F-21.26: `arka doctor` — diagnóstico de solo lectura del índice y MCP.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{DoctorSeverityDto, McpStatusDto, MemoryDoctorDto};
use arka_core::memory::application::fakes::{NullEnricher, NullHistory};
use arka_core::memory::application::handlers::MemoryService;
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

fn usage() {
    eprintln!("arka doctor [--repo <ruta>] [--json]");
    eprintln!("  --repo  repositorio a diagnosticar (por defecto, el directorio actual)");
    eprintln!("  --json  salida legible por máquina");
    eprintln!("Código de salida: 0 sano, 1 avisos, 2 errores.");
}

/// Ejecuta el doctor y devuelve el código de salida sugerido.
pub fn run(args: &[String]) -> i32 {
    let mut repo = None;
    let mut json = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--repo" => repo = iter.next().map(PathBuf::from),
            "-h" | "--help" => {
                usage();
                return 0;
            }
            other if !other.starts_with('-') => repo = Some(PathBuf::from(other)),
            other => {
                eprintln!("Argumento desconocido: {other}");
                usage();
                return 2;
            }
        }
    }
    let repo =
        repo.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    match diagnose(&repo, json) {
        Ok(report) => {
            print_report(&report, json);
            report.exit_code
        }
        Err(e) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({"error": e.code, "message": e.message})
                );
            } else {
                eprintln!("Error: {}", e.message);
            }
            2
        }
    }
}

fn diagnose(repo: &Path, _json: bool) -> arka_core::shared::AppResult<MemoryDoctorDto> {
    let data = default_data_dir();
    let store: Arc<dyn MemoryStore> = Arc::new(SqliteMemoryStore::new(&data, home())?);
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

fn print_report(report: &MemoryDoctorDto, json: bool) {
    if json {
        if let Ok(text) = serde_json::to_string_pretty(report) {
            println!("{text}");
        }
        return;
    }
    if let Some(repo) = &report.repo {
        println!("Arka doctor · {repo}");
    } else {
        println!("Arka doctor");
    }
    for check in &report.checks {
        println!(
            "  [{:5}] {:<24} {}",
            severity_label(check.severity),
            check.title,
            check.detail
        );
        if let Some(hint) = &check.hint {
            println!("          → {hint}");
        }
    }
    println!(
        "Resultado: {}",
        match report.worst {
            Some(DoctorSeverityDto::Error) => "error",
            Some(DoctorSeverityDto::Warning) => "avisos",
            _ => "sano",
        }
    );
}
