//! F-37: visor de imágenes y binarios (un handler por mensaje).

use std::sync::Arc;

use arka_contract::{BLOB_PREVIEW_LIMIT, BlobDto, BlobSideDto, VcBlob};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx, Handler};
use crate::version_control::domain::blob::{
    BlobStat, build_blob, validate_blob_path, validate_blob_rev,
};

/// F-37: lectura de un lado (revisión, índice o disco) de un archivo.
#[async_trait]
pub trait BlobGateway: Send + Sync {
    /// Tamaño y hash del lado; `None` si no existe en esa revisión, el índice o el disco.
    async fn stat(&self, repo: &str, path: &str, side: &BlobSideDto)
    -> AppResult<Option<BlobStat>>;
    /// Contenido completo del lado (solo se pide por debajo del límite de previsualización).
    async fn read(&self, repo: &str, path: &str, side: &BlobSideDto) -> AppResult<Vec<u8>>;
    /// Ruta en disco que se puede abrir con el visor del sistema: el propio archivo del árbol de
    /// trabajo o un temporal con el contenido de la revisión.
    async fn materialize(&self, repo: &str, path: &str, side: &BlobSideDto) -> AppResult<String>;
}

/// Valida el lado y la ruta antes de tocar git o el disco.
pub fn validated_side<'a>(path: &'a str, side: &BlobSideDto) -> AppResult<(&'a str, BlobSideDto)> {
    let path = validate_blob_path(path)?;
    let side = match side {
        BlobSideDto::Rev { rev } => BlobSideDto::Rev {
            rev: validate_blob_rev(rev)?.to_string(),
        },
        other => other.clone(),
    };
    Ok((path, side))
}

/// F-37: un lado de un archivo con su tipo, tamaño, hash, dimensiones y (si es una imagen dentro
/// del límite) su contenido en base64. Un lado que no existe no es un error: es un añadido o un
/// borrado.
pub struct BlobQueryHandler {
    blobs: Arc<dyn BlobGateway>,
}

impl BlobQueryHandler {
    pub fn new(blobs: Arc<dyn BlobGateway>) -> Self {
        Self { blobs }
    }
}

#[async_trait]
impl Handler<VcBlob> for BlobQueryHandler {
    async fn handle(&self, p: VcBlob, _ctx: &Ctx) -> AppResult<BlobDto> {
        let (path, side) = validated_side(&p.path, &p.side)?;
        let Some(stat) = self.blobs.stat(&p.repo, path, &side).await? else {
            return Ok(build_blob(path, None, None));
        };
        if stat.size > BLOB_PREVIEW_LIMIT {
            return Ok(build_blob(path, Some(&stat), None));
        }
        let bytes = self.blobs.read(&p.repo, path, &side).await?;
        Ok(build_blob(path, Some(&stat), Some(&bytes)))
    }
}

/// Doble de pruebas del puerto: lados por `"<lado>:<ruta>"` (`rev@HEAD:a.png`, `index:a.png`,
/// `worktree:a.png`).
#[cfg(test)]
#[derive(Default)]
pub struct FakeBlobs {
    pub blobs: std::collections::HashMap<String, (BlobStat, Vec<u8>)>,
    pub reads: std::sync::Mutex<Vec<String>>,
}

#[cfg(test)]
impl FakeBlobs {
    pub fn key(path: &str, side: &BlobSideDto) -> String {
        match side {
            BlobSideDto::Rev { rev } => format!("rev@{rev}:{path}"),
            BlobSideDto::Index => format!("index:{path}"),
            BlobSideDto::WorkTree => format!("worktree:{path}"),
        }
    }

    pub fn with(mut self, path: &str, side: BlobSideDto, size: u64, bytes: &[u8]) -> Self {
        self.blobs.insert(
            Self::key(path, &side),
            (
                BlobStat {
                    size,
                    oid: "0123456789abcdef".into(),
                },
                bytes.to_vec(),
            ),
        );
        self
    }
}

#[cfg(test)]
#[async_trait]
impl BlobGateway for FakeBlobs {
    async fn stat(
        &self,
        _repo: &str,
        path: &str,
        side: &BlobSideDto,
    ) -> AppResult<Option<BlobStat>> {
        Ok(self.blobs.get(&Self::key(path, side)).map(|b| b.0.clone()))
    }
    async fn read(&self, _repo: &str, path: &str, side: &BlobSideDto) -> AppResult<Vec<u8>> {
        let key = Self::key(path, side);
        self.reads.lock().unwrap().push(key.clone());
        match self.blobs.get(&key) {
            Some(b) => Ok(b.1.clone()),
            None => crate::shared::fail("blob.missing", key),
        }
    }
    async fn materialize(&self, _repo: &str, path: &str, side: &BlobSideDto) -> AppResult<String> {
        Ok(format!("/tmp/{}", Self::key(path, side)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::BlobKindDto;
    use futures::executor::block_on;

    const PNG_1X1: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";

    fn query(path: &str, side: BlobSideDto) -> VcBlob {
        VcBlob {
            repo: "/r".into(),
            path: path.into(),
            side,
        }
    }

    fn head() -> BlobSideDto {
        BlobSideDto::Rev { rev: "HEAD".into() }
    }

    #[test]
    fn f_37_devuelve_la_imagen_con_sus_metadatos() {
        let fake = FakeBlobs::default().with("a.png", head(), PNG_1X1.len() as u64, PNG_1X1);
        let h = BlobQueryHandler::new(Arc::new(fake));
        let dto = block_on(h.handle(query("a.png", head()), &Ctx::default())).unwrap();
        assert!(dto.exists);
        assert_eq!(dto.kind, BlobKindDto::Image);
        assert_eq!((dto.width, dto.height), (Some(1), Some(1)));
        assert!(dto.data.is_some());
    }

    #[test]
    fn f_37_un_lado_que_no_existe_es_un_anadido_o_borrado() {
        let h = BlobQueryHandler::new(Arc::new(FakeBlobs::default()));
        let dto =
            block_on(h.handle(query("nuevo.png", BlobSideDto::Index), &Ctx::default())).unwrap();
        assert!(!dto.exists);
        assert_eq!(dto.data, None);
    }

    #[test]
    fn f_37_no_lee_lados_por_encima_del_limite() {
        let fake = Arc::new(FakeBlobs::default().with(
            "big.png",
            BlobSideDto::WorkTree,
            BLOB_PREVIEW_LIMIT + 1,
            PNG_1X1,
        ));
        let h = BlobQueryHandler::new(fake.clone());
        let dto =
            block_on(h.handle(query("big.png", BlobSideDto::WorkTree), &Ctx::default())).unwrap();
        assert!(dto.too_large);
        assert_eq!(dto.data, None);
        assert!(fake.reads.lock().unwrap().is_empty());
    }

    #[test]
    fn f_37_rechaza_rutas_y_revisiones_peligrosas() {
        let h = BlobQueryHandler::new(Arc::new(FakeBlobs::default()));
        let err = block_on(h.handle(query("../x.png", head()), &Ctx::default())).unwrap_err();
        assert_eq!(err.code, "blob.invalid-path");
        let bad = BlobSideDto::Rev {
            rev: "--output=/tmp/x".into(),
        };
        let err = block_on(h.handle(query("a.png", bad), &Ctx::default())).unwrap_err();
        assert_eq!(err.code, "blob.invalid-rev");
    }
}
