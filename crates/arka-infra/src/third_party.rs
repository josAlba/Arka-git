//! F-43: detección e instalación de software de terceros.
//!
//! La sonda localiza binarios como el resto de adaptadores ([`locate_program`]) y lee su versión
//! con un timeout corto. El instalador ejecuta el programa con argumentos en array (nunca un
//! shell) y añade su carpeta al `PATH`: una app lanzada desde Finder hereda un `PATH` mínimo y
//! `brew` o `go` necesitan encontrar sus propias herramientas.

use std::path::Path;
use std::time::Duration;

use arka_core::shared::{AppResult, DomainError};
use arka_core::system::application::ports::{ToolInstaller, ToolProbe};
use arka_core::system::domain::Os;
use async_trait::async_trait;

use crate::binary::locate_program;
use crate::process::{self, RunOptions};

/// Tiempo máximo para `--version`.
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
/// Una instalación puede descargar y compilar: margen amplio, pero no infinito.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// Líneas finales de la salida que acompañan a un error de instalación.
const ERROR_TAIL_LINES: usize = 15;

/// Sistema operativo en el que corre Arka.
pub fn current_os() -> Os {
    if cfg!(target_os = "macos") {
        Os::MacOs
    } else if cfg!(target_os = "windows") {
        Os::Windows
    } else {
        Os::Linux
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemToolProbe;

#[async_trait]
impl ToolProbe for SystemToolProbe {
    fn os(&self) -> Os {
        current_os()
    }

    async fn locate(&self, binary: &str) -> Option<String> {
        let binary = binary.to_string();
        // Recorre directorios del disco: fuera del runtime asíncrono.
        tokio::task::spawn_blocking(move || locate_program(&binary))
            .await
            .ok()
            .flatten()
    }

    async fn output(&self, path: &str, args: &[&str]) -> Option<String> {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let out = process::run(
            path,
            &args,
            RunOptions {
                timeout: Some(VERSION_TIMEOUT),
                env: path_env(path),
                ..Default::default()
            },
        )
        .await;
        if out.code != 0 {
            return None;
        }
        let text = if out.stdout.trim().is_empty() {
            out.stderr
        } else {
            out.stdout
        };
        Some(text.trim().to_string()).filter(|t| !t.is_empty())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessToolInstaller;

#[async_trait]
impl ToolInstaller for ProcessToolInstaller {
    async fn install(&self, program: &str, args: &[String]) -> AppResult<()> {
        let out = process::run(
            program,
            args,
            RunOptions {
                timeout: Some(INSTALL_TIMEOUT),
                env: path_env(program),
                ..Default::default()
            },
        )
        .await;
        if out.code == 0 && out.interrupted.is_none() {
            return Ok(());
        }
        let detail = tail(&format!("{}\n{}", out.stdout, out.stderr), ERROR_TAIL_LINES);
        let message = if out.interrupted.is_some() {
            format!("La instalación tardó demasiado y se canceló.\n{detail}")
        } else {
            format!("La instalación falló (código {}).\n{detail}", out.code)
        };
        Err(DomainError::new("system.install.failed", message.trim()))
    }
}

/// `PATH` con la carpeta del programa delante, para que encuentre sus herramientas hermanas.
fn path_env(program: &str) -> Vec<(String, String)> {
    let Some(dir) = Path::new(program)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
    else {
        return Vec::new();
    };
    let mut paths = vec![dir.to_path_buf()];
    if let Some(current) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&current));
    }
    match std::env::join_paths(paths) {
        Ok(joined) => vec![("PATH".into(), joined.to_string_lossy().into_owned())],
        Err(_) => Vec::new(),
    }
}

/// Últimas `n` líneas no vacías de `text`.
fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_43_el_error_lleva_solo_las_ultimas_lineas() {
        let text = (1..=20)
            .map(|i| format!("línea {i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let out = tail(&text, 3);
        assert_eq!(out, "línea 18\nlínea 19\nlínea 20");
        assert_eq!(tail("", 3), "");
    }

    #[test]
    fn f_43_el_path_del_instalador_empieza_por_su_carpeta() {
        let env = path_env("/opt/homebrew/bin/brew");
        assert_eq!(env.len(), 1);
        assert_eq!(env[0].0, "PATH");
        assert!(env[0].1.starts_with("/opt/homebrew/bin"));
        assert!(path_env("brew").is_empty());
    }

    #[tokio::test]
    async fn f_43_la_sonda_lee_la_version_de_git_real() {
        let probe = SystemToolProbe;
        let Some(git) = probe.locate("git").await else {
            return; // Entorno sin git: nada que comprobar.
        };
        let output = probe.output(&git, &["--version"]).await.unwrap();
        assert!(output.starts_with("git version"), "{output}");
        assert!(probe.locate("arka-binario-inexistente-123").await.is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn f_43_un_instalador_que_falla_devuelve_su_salida() {
        let Some(failing) = locate_program("false") else {
            return;
        };
        let err = ProcessToolInstaller
            .install(&failing, &[])
            .await
            .unwrap_err();
        assert_eq!(err.code, "system.install.failed");
        assert!(err.message.contains("código 1"), "{}", err.message);
        let ok = locate_program("true").unwrap();
        ProcessToolInstaller.install(&ok, &[]).await.unwrap();
    }
}
