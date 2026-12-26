//! F-36: exportar e importar parches con `git format-patch`, `git apply` y `git am`.
//!
//! Solo ejecuta git (args en array, el parche siempre por stdin) y lee o escribe los archivos;
//! la lectura del buzón, los rangos y los nombres se validan en `arka-core`.

use std::io::ErrorKind;

use arka_core::shared::{AppResult, DomainError, fail};
use arka_core::version_control::application::ports::{OperationOutcome, PatchFileGateway};
use arka_core::version_control::domain::{PATCH_LOG_FORMAT, PATCH_MAX_BYTES};
use async_trait::async_trait;
use tokio::io::AsyncWriteExt;

use super::runner::{GitOptions, GitRunner, check};
use super::version_control::detect_operation;
use crate::git_args;

#[derive(Clone)]
pub struct GitPatches {
    git: GitRunner,
}

impl GitPatches {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    fn with_input(patch: &str) -> GitOptions {
        GitOptions {
            input: Some(patch.to_string()),
            ..Default::default()
        }
    }

    async fn conflicted_files(&self, repo: &str) -> Vec<String> {
        let out = self
            .git
            .try_exec(
                repo,
                &git_args!["diff", "--name-only", "--diff-filter=U", "-z"],
            )
            .await
            .unwrap_or_default();
        let mut files: Vec<String> = Vec::new();
        for f in out.split('\0').map(str::trim).filter(|f| !f.is_empty()) {
            if !files.iter().any(|x| x == f) {
                files.push(f.to_string());
            }
        }
        files
    }
}

fn io_error(code: &str, what: &str, e: &std::io::Error) -> DomainError {
    DomainError::new(code, format!("{what}: {e}"))
}

#[async_trait]
impl PatchFileGateway for GitPatches {
    async fn export_log(&self, repo: &str, revs: &[String]) -> AppResult<String> {
        let mut args = git_args![
            "log",
            "--numstat",
            "--no-renames",
            format!("--format={PATCH_LOG_FORMAT}")
        ];
        args.extend(revs.iter().cloned());
        args.push("--".into());
        self.git.exec(repo, &args).await
    }

    async fn export_single(&self, repo: &str, revs: &[String], path: &str) -> AppResult<()> {
        let mut args = git_args!["format-patch", "--stdout"];
        args.extend(revs.iter().cloned());
        args.push("--".into());
        let content = self.git.exec_utf8(repo, &args).await.map_err(|e| {
            if e.code == "git.not-utf8" {
                DomainError::new(
                    e.code,
                    "Algún commit tiene archivos que no están en UTF-8. Exporta un archivo por commit, que conserva los bytes originales.",
                )
            } else {
                e
            }
        })?;
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .await
            .map_err(|e| match e.kind() {
                ErrorKind::AlreadyExists => DomainError::new(
                    "patch.file-exists",
                    format!("Ya existe {path}; elige otro nombre."),
                ),
                _ => io_error("patch.write", &format!("No se pudo crear {path}"), &e),
            })?;
        file.write_all(content.as_bytes())
            .await
            .map_err(|e| io_error("patch.write", &format!("No se pudo escribir {path}"), &e))?;
        file.flush()
            .await
            .map_err(|e| io_error("patch.write", &format!("No se pudo escribir {path}"), &e))
    }

    async fn export_series(
        &self,
        repo: &str,
        revs: &[String],
        dir: &str,
    ) -> AppResult<Vec<String>> {
        let mut args = git_args!["format-patch", "-o", dir];
        args.extend(revs.iter().cloned());
        args.push("--".into());
        let out = self.git.exec(repo, &args).await?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect())
    }

    async fn read_file(&self, path: &str) -> AppResult<String> {
        let meta = tokio::fs::metadata(path)
            .await
            .map_err(|e| io_error("patch.read", &format!("No se pudo leer {path}"), &e))?;
        if !meta.is_file() {
            return fail("patch.read", format!("{path} no es un archivo"));
        }
        if meta.len() > PATCH_MAX_BYTES as u64 {
            return fail(
                "patch.too-large",
                "El parche supera los 20 MiB; aplícalo desde la terminal.",
            );
        }
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|e| io_error("patch.read", &format!("No se pudo leer {path}"), &e))?;
        String::from_utf8(bytes).map_err(|_| {
            DomainError::new(
                "patch.not-utf8",
                "El parche no está en UTF-8 y aplicarlo corrompería los archivos. Aplícalo desde la terminal con git am.",
            )
        })
    }

    async fn check(&self, repo: &str, patch: &str) -> AppResult<Option<String>> {
        let out = self
            .git
            .run_raw(
                Some(repo),
                &git_args!["apply", "--check", "-"],
                &Self::with_input(patch),
            )
            .await;
        if out.interrupted.is_some() {
            return check(out, &[0]).map(|_| None);
        }
        Ok((out.code != 0).then(|| {
            if out.stderr.trim().is_empty() {
                out.stdout
            } else {
                out.stderr
            }
        }))
    }

    async fn am(&self, repo: &str, patch: &str) -> AppResult<OperationOutcome> {
        let result = self
            .git
            .exec_with(
                Some(repo),
                &git_args!["am", "--3way"],
                &Self::with_input(patch),
            )
            .await;
        let operation = detect_operation(&self.git, repo).await;
        if operation.is_none() {
            result?;
            return Ok(OperationOutcome::done(
                "Parches aplicados con git am: los commits conservan su autor.",
            ));
        }
        let conflicted_files = self.conflicted_files(repo).await;
        let n = conflicted_files.len();
        Ok(OperationOutcome {
            operation,
            in_progress: true,
            conflicted_files,
            message: if n == 0 {
                "git am se ha detenido: el parche no aplica. Salta este parche o aborta.".into()
            } else {
                format!(
                    "Conflicto en {n} archivo(s). Resuélvelos y pulsa Continuar, salta el parche o aborta."
                )
            },
        })
    }

    async fn apply(&self, repo: &str, patch: &str) -> AppResult<()> {
        self.git
            .exec_with(
                Some(repo),
                &git_args!["apply", "-"],
                &Self::with_input(patch),
            )
            .await
            .map(|_| ())
    }
}
