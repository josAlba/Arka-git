//! F-37: lectura de cada lado de un archivo (revisión, índice y disco) sobre git real.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{BlobDto, BlobKindDto, BlobSideDto, VcBlob};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::{BlobGateway, BlobQueryHandler};
use arka_infra::{GitBlobs, GitRunner};
use tempfile::TempDir;

/// PNG de 3×2 (solo la cabecera, más un byte NUL para que git lo trate como binario).
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

fn canonical(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).expect("canonicalize");
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => c,
    }
}

struct Sandbox {
    _tmp: TempDir,
    dir: PathBuf,
    temp: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-blobs-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let global = base.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        let dir = base.join("w");
        std::fs::create_dir(&dir).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            dir,
            temp: base.join("abiertos"),
            git,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb
    }

    fn root(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(&self.root(), &args).await {
            Ok(out) => out.trim().to_string(),
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    fn write(&self, file: &str, bytes: &[u8]) {
        let path = self.dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(path, bytes).expect("write");
    }

    async fn commit(&self, file: &str, bytes: &[u8], message: &str) {
        self.write(file, bytes);
        self.sh(&["add", "--", file]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    fn blobs(&self) -> GitBlobs {
        GitBlobs::new(self.git.clone()).with_temp_dir(&self.temp)
    }

    async fn blob(&self, path: &str, side: BlobSideDto) -> BlobDto {
        BlobQueryHandler::new(Arc::new(self.blobs()))
            .handle(
                VcBlob {
                    repo: self.root(),
                    path: path.into(),
                    side,
                },
                &Ctx::default(),
            )
            .await
            .expect("blob")
    }
}

fn rev(r: &str) -> BlobSideDto {
    BlobSideDto::Rev { rev: r.into() }
}

#[tokio::test]
async fn f_37_lee_las_dos_versiones_de_una_imagen_modificada() {
    let sb = Sandbox::new().await;
    sb.commit("img/logo.png", &png(3, 2), "inicial").await;
    sb.commit("img/logo.png", &png(30, 20), "más grande").await;

    let before = sb.blob("img/logo.png", rev("HEAD^")).await;
    let after = sb.blob("img/logo.png", rev("HEAD")).await;
    assert!(before.exists && after.exists);
    assert_eq!(before.kind, BlobKindDto::Image);
    assert_eq!((before.width, before.height), (Some(3), Some(2)));
    assert_eq!((after.width, after.height), (Some(30), Some(20)));
    assert_eq!(after.size, png(30, 20).len() as u64);
    assert_eq!(after.short_hash.as_ref().map(String::len), Some(7));
    assert_ne!(before.short_hash, after.short_hash);
    assert!(
        after
            .data
            .as_deref()
            .is_some_and(|d| d.starts_with("iVBORw0KGgo"))
    );
}

#[tokio::test]
async fn f_37_un_archivo_anadido_no_tiene_lado_anterior() {
    let sb = Sandbox::new().await;
    sb.commit("a.txt", b"hola\n", "inicial").await;
    sb.commit("nuevo.png", &png(1, 1), "añade imagen").await;
    let before = sb.blob("nuevo.png", rev("HEAD^")).await;
    assert!(!before.exists);
    assert_eq!(before.kind, BlobKindDto::Image);
    // Un commit raíz no tiene padre: tampoco es un error.
    let root = sb.blob("a.txt", rev("HEAD~1^")).await;
    assert!(!root.exists);
}

#[tokio::test]
async fn f_37_lee_el_indice_y_el_arbol_de_trabajo() {
    let sb = Sandbox::new().await;
    sb.commit("foto.png", &png(4, 4), "inicial").await;
    sb.write("foto.png", &png(8, 8));
    sb.sh(&["add", "foto.png"]).await;
    sb.write("foto.png", &png(16, 16));

    let head = sb.blob("foto.png", rev("HEAD")).await;
    let index = sb.blob("foto.png", BlobSideDto::Index).await;
    let disk = sb.blob("foto.png", BlobSideDto::WorkTree).await;
    assert_eq!(head.width, Some(4));
    assert_eq!(index.width, Some(8));
    assert_eq!(disk.width, Some(16));
    assert_eq!(disk.short_hash.as_ref().map(String::len), Some(7));

    // Sin preparar todavía: el índice no lo tiene.
    sb.write("otra.png", &png(2, 2));
    assert!(!sb.blob("otra.png", BlobSideDto::Index).await.exists);
    assert!(sb.blob("otra.png", BlobSideDto::WorkTree).await.exists);
    assert!(!sb.blob("no-existe.png", BlobSideDto::WorkTree).await.exists);
}

#[tokio::test]
async fn f_37_un_binario_desconocido_no_lleva_contenido() {
    let sb = Sandbox::new().await;
    sb.commit("datos.bin", b"\0\x01\x02\x03PK", "binario").await;
    sb.commit("doc.pdf", b"%PDF-1.4\n\0\0\0", "pdf").await;
    let bin = sb.blob("datos.bin", rev("HEAD")).await;
    assert_eq!(bin.kind, BlobKindDto::Binary);
    assert_eq!(bin.mime, "application/octet-stream");
    assert_eq!(bin.data, None);
    let pdf = sb.blob("doc.pdf", rev("HEAD")).await;
    assert_eq!(pdf.mime, "application/pdf");
    assert_eq!(pdf.size, 12);
}

#[tokio::test]
async fn f_37_un_puntero_lfs_muestra_sus_metadatos() {
    let sb = Sandbox::new().await;
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\nsize 1048576\n";
    sb.commit("big.png", pointer, "lfs").await;
    let dto = sb.blob("big.png", rev("HEAD")).await;
    assert_eq!(dto.kind, BlobKindDto::LfsPointer);
    let lfs = dto.lfs.expect("lfs");
    assert!(lfs.oid.starts_with("sha256:4d7a2146"));
    assert_eq!(lfs.size, 1_048_576);
    assert_eq!(dto.data, None);
}

#[tokio::test]
async fn f_37_copia_una_revision_a_un_temporal_para_abrirla() {
    let sb = Sandbox::new().await;
    sb.commit("img/logo.png", &png(3, 2), "inicial").await;
    sb.write("img/logo.png", &png(9, 9));
    let blobs = sb.blobs();
    let path = blobs
        .materialize(&sb.root(), "img/logo.png", &rev("HEAD"))
        .await
        .expect("materialize");
    assert!(path.starts_with(sb.temp.to_string_lossy().as_ref()));
    assert!(path.ends_with("-logo.png"), "{path}");
    assert_eq!(std::fs::read(&path).unwrap(), png(3, 2));
    // El árbol de trabajo se abre en su sitio, sin copiar.
    let disk = blobs
        .materialize(&sb.root(), "img/logo.png", &BlobSideDto::WorkTree)
        .await
        .expect("disk");
    assert_eq!(PathBuf::from(disk), sb.dir.join("img/logo.png"));
    assert!(
        blobs
            .materialize(&sb.root(), "nada.png", &rev("HEAD"))
            .await
            .is_err()
    );
}

/// Auditoría #413: los temporales van a una carpeta privada (0700, del usuario) y se reescriben de
/// forma atómica; una carpeta que es un enlace simbólico (ataque en `/tmp`) se rechaza.
#[cfg(unix)]
#[tokio::test]
async fn audit_413_los_temporales_van_a_una_carpeta_privada() {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new().await;
    sb.commit("img/logo.png", &png(3, 2), "inicial").await;

    // Una carpeta previa con permisos abiertos se cierra.
    std::fs::create_dir(&sb.temp).unwrap();
    std::fs::set_permissions(&sb.temp, std::fs::Permissions::from_mode(0o777)).unwrap();
    let path = sb
        .blobs()
        .materialize(&sb.root(), "img/logo.png", &rev("HEAD"))
        .await
        .expect("materialize");
    let mode = std::fs::metadata(&sb.temp).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700, "{mode:o}");
    let file_mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(file_mode & 0o077, 0, "{file_mode:o}");
    // Abrir otra vez la misma revisión reescribe el archivo sin fallar ni dejar restos.
    sb.blobs()
        .materialize(&sb.root(), "img/logo.png", &rev("HEAD"))
        .await
        .expect("otra vez");
    assert_eq!(std::fs::read_dir(&sb.temp).unwrap().count(), 1);

    // Un enlace simbólico en lugar de la carpeta se rechaza.
    let elsewhere = sb.dir.join("otro");
    std::fs::create_dir(&elsewhere).unwrap();
    let link = sb.dir.join("enlace");
    std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
    let err = GitBlobs::new(sb.git.clone())
        .with_temp_dir(&link)
        .materialize(&sb.root(), "img/logo.png", &rev("HEAD"))
        .await
        .expect_err("symlink");
    assert_eq!(err.code, "blob.write");
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}
