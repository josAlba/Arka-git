//! F-38.1: `git archive` de una rama, tag o commit a ZIP o tar.gz.
//!
//! Los argumentos los construye el dominio (`archive_args`); aquí solo se ejecuta git (args en
//! array, nunca un shell), se escribe primero en un archivo temporal junto al destino y se
//! renombra al terminar, de modo que un fallo nunca deja un comprimido a medias ni pisa el anterior.

use std::path::{Path, PathBuf};

use arka_core::shared::{AppResult, DomainError, GitRevision, Progress, fail};
use arka_core::version_control::application::ports::ArchiveGateway;
use arka_core::version_control::domain::{ArchivePlan, archive_args};
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner};
use crate::git_args;

#[derive(Clone)]
pub struct GitArchive {
    git: GitRunner,
}

impl GitArchive {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }
}

/// Archivo temporal junto al destino (mismo volumen: el renombrado es atómico).
fn temp_path(output: &str) -> PathBuf {
    let out = Path::new(output);
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".into());
    out.with_file_name(format!(".{name}.arka-partial"))
}

fn io_error(path: &Path, e: &std::io::Error) -> DomainError {
    DomainError::new(
        "archive.write",
        format!("No se pudo escribir {}: {e}", path.display()),
    )
}

#[async_trait]
impl ArchiveGateway for GitArchive {
    async fn resolve(&self, repo: &str, reference: &str) -> AppResult<String> {
        let r = GitRevision::parse(
            reference,
            "vc.invalid-ref",
            format!("Referencia no válida: {reference}"),
        )?;
        match self
            .git
            .try_exec(
                repo,
                &git_args![
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    format!("{}^{{commit}}", r.value())
                ],
            )
            .await
        {
            Some(out) if !out.trim().is_empty() => Ok(out.trim().to_string()),
            _ => fail(
                "archive.unknown-ref",
                format!("No existe la rama, tag o commit «{reference}»"),
            ),
        }
    }

    async fn exists(&self, path: &str) -> bool {
        tokio::fs::try_exists(path).await.unwrap_or(false)
    }

    async fn archive(
        &self,
        repo: &str,
        plan: &ArchivePlan,
        commit: &str,
        progress: Option<Progress>,
    ) -> AppResult<u64> {
        let output = PathBuf::from(&plan.output);
        let dir = output.parent().unwrap_or(Path::new("."));
        if !tokio::fs::try_exists(dir).await.unwrap_or(false) {
            return fail(
                "archive.invalid-directory",
                format!("No existe la carpeta {}", dir.display()),
            );
        }
        let temp = temp_path(&plan.output);
        let staged = ArchivePlan {
            output: temp.to_string_lossy().into_owned(),
            ..plan.clone()
        };
        let result = self
            .git
            .exec_with(
                Some(repo),
                &archive_args(&staged, commit),
                &GitOptions::with_progress(progress),
            )
            .await;
        if let Err(e) = result {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(e);
        }
        if let Err(e) = tokio::fs::rename(&temp, &output).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(io_error(&output, &e));
        }
        tokio::fs::metadata(&output)
            .await
            .map(|m| m.len())
            .map_err(|e| io_error(&output, &e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_38_1_el_temporal_queda_junto_al_destino_y_oculto() {
        let t = temp_path("/out/app.zip");
        assert_eq!(t, PathBuf::from("/out/.app.zip.arka-partial"));
    }
}
