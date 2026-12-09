//! F-37: lectura de cada lado de un archivo para el visor de imágenes y binarios.
//!
//! Las revisiones y el índice se leen con `git cat-file` (sin filtros: un puntero de Git LFS se
//! devuelve tal cual); el árbol de trabajo, del disco. La clasificación (imagen, binario, LFS) y
//! el límite de tamaño se deciden en `arka-core` (`version_control::domain::blob`).

use std::path::PathBuf;
use std::process::Stdio;

use arka_contract::BlobSideDto;
use arka_core::shared::{AppResult, DomainError, fail};
use arka_core::version_control::application::BlobGateway;
use arka_core::version_control::domain::blob::{BlobStat, blob_temp_name};
use async_trait::async_trait;
use tokio::process::Command;

use super::runner::{GitOptions, GitRunner};
use super::version_control::resolve_inside;
use crate::git_args;

#[derive(Clone)]
pub struct GitBlobs {
    git: GitRunner,
    /// Carpeta donde se copian las revisiones que se abren con el visor del sistema.
    temp_dir: PathBuf,
}

impl GitBlobs {
    pub fn new(git: GitRunner) -> Self {
        Self {
            git,
            temp_dir: std::env::temp_dir().join("arka-git-blobs"),
        }
    }

    /// Carpeta de temporales propia (tests).
    pub fn with_temp_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.temp_dir = dir.into();
        self
    }

    /// `<rev>:<ruta>` o `:<ruta>`; `None` para el árbol de trabajo.
    fn object_spec(path: &str, side: &BlobSideDto) -> Option<String> {
        match side {
            BlobSideDto::Rev { rev } => Some(format!("{rev}:{path}")),
            BlobSideDto::Index => Some(format!(":{path}")),
            BlobSideDto::WorkTree => None,
        }
    }

    fn disk_path(repo: &str, path: &str) -> AppResult<PathBuf> {
        resolve_inside(repo, path).ok_or_else(|| {
            DomainError::new(
                "vc.path-outside-repo",
                format!("Ruta fuera del repositorio: {path}"),
            )
        })
    }

    /// Contenido crudo de un objeto: `git cat-file blob` devuelve bytes, no texto, así que se
    /// lanza directamente (sin shell y con argumentos en array).
    async fn cat_file(&self, repo: &str, spec: &str) -> AppResult<Vec<u8>> {
        let mut cmd = Command::new(crate::binary::resolve_program(&self.git.git_path()));
        cmd.args(["cat-file", "blob", spec])
            .current_dir(repo)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let out = cmd
            .output()
            .await
            .map_err(|e| DomainError::new("blob.read", format!("No se pudo ejecutar git: {e}")))?;
        if !out.status.success() {
            return fail(
                "blob.read",
                format!(
                    "No se pudo leer {spec}: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            );
        }
        Ok(out.stdout)
    }
}

/// Lee `<oid> <tipo> <tamaño>` de `git cat-file --batch-check`; `None` si falta o no es un blob.
fn parse_batch_check(line: &str) -> Option<BlobStat> {
    let mut parts = line.split_whitespace();
    let (oid, kind, size) = (parts.next()?, parts.next()?, parts.next()?);
    (kind == "blob").then_some(())?;
    Some(BlobStat {
        size: size.parse().ok()?,
        oid: oid.to_string(),
    })
}

#[async_trait]
impl BlobGateway for GitBlobs {
    async fn stat(
        &self,
        repo: &str,
        path: &str,
        side: &BlobSideDto,
    ) -> AppResult<Option<BlobStat>> {
        let Some(spec) = Self::object_spec(path, side) else {
            let full = Self::disk_path(repo, path)?;
            let Ok(meta) = tokio::fs::metadata(&full).await else {
                return Ok(None);
            };
            if !meta.is_file() {
                return Ok(None);
            }
            let oid = self
                .git
                .try_exec(repo, &git_args!["hash-object", "--no-filters", "--", path])
                .await
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            return Ok(Some(BlobStat {
                size: meta.len(),
                oid,
            }));
        };
        let out = self
            .git
            .exec_with(
                Some(repo),
                &git_args!["cat-file", "--batch-check"],
                &GitOptions {
                    input: Some(format!("{spec}\n")),
                    ..Default::default()
                },
            )
            .await?;
        Ok(out.lines().next().and_then(parse_batch_check))
    }

    async fn read(&self, repo: &str, path: &str, side: &BlobSideDto) -> AppResult<Vec<u8>> {
        match Self::object_spec(path, side) {
            Some(spec) => self.cat_file(repo, &spec).await,
            None => {
                let full = Self::disk_path(repo, path)?;
                tokio::fs::read(&full).await.map_err(|e| {
                    DomainError::new("blob.read", format!("No se pudo leer {path}: {e}"))
                })
            }
        }
    }

    async fn materialize(&self, repo: &str, path: &str, side: &BlobSideDto) -> AppResult<String> {
        if matches!(side, BlobSideDto::WorkTree) {
            let full = Self::disk_path(repo, path)?;
            if !full.is_file() {
                return fail("blob.missing", format!("No existe {path}"));
            }
            return Ok(full.to_string_lossy().into_owned());
        }
        let Some(stat) = self.stat(repo, path, side).await? else {
            return fail("blob.missing", format!("No existe {path} en esa versión"));
        };
        let bytes = self.read(repo, path, side).await?;
        let write_err = |e: std::io::Error| {
            DomainError::new("blob.write", format!("No se pudo copiar {path}: {e}"))
        };
        tokio::fs::create_dir_all(&self.temp_dir)
            .await
            .map_err(write_err)?;
        let target = self.temp_dir.join(blob_temp_name(path, &stat.oid));
        tokio::fs::write(&target, bytes).await.map_err(write_err)?;
        Ok(target.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_37_interpreta_la_salida_de_batch_check() {
        assert_eq!(
            parse_batch_check("e69de29bb2d1d6434b8b29ae775ad8c2e48c5391 blob 42"),
            Some(BlobStat {
                size: 42,
                oid: "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391".into()
            })
        );
        assert_eq!(parse_batch_check("HEAD:nada missing"), None);
        assert_eq!(parse_batch_check("abc tree 10"), None);
        assert_eq!(parse_batch_check(""), None);
    }
}
