//! F-38: archivar con `git archive` y notas de commit sobre git real en carpetas temporales.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    ArchiveFormatDto, ArchiveRef, PushNotes, RemoveCommitNote, SetCommitNote, VcCommitNote, VcNotes,
};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::{
    ArchiveRefHandler, CommitNoteQueryHandler, NotesQueryHandler, PushNotesHandler,
    RemoveCommitNoteHandler, SetCommitNoteHandler,
};
use arka_infra::{GitArchive, GitNotes, GitRunner};
use tempfile::TempDir;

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
    base: PathBuf,
    dir: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-f38-")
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
        std::fs::create_dir(base.join("out")).expect("out");
        let sb = Self {
            _tmp: tmp,
            base,
            dir,
            git,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.write("README.md", "hola\n");
        sb.write("src/main.rs", "fn main() {}\n");
        sb.write("target/debug/app", "binario\n");
        sb.write("logs/a.log", "log\n");
        sb.sh(&["add", "-A"]).await;
        sb.sh(&["commit", "-q", "-m", "inicial"]).await;
        sb
    }

    fn root(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    fn out_dir(&self) -> String {
        self.base.join("out").to_string_lossy().into_owned()
    }

    fn write(&self, file: &str, content: &str) {
        let path = self.dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(path, content).expect("write");
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(&self.root(), &args).await {
            Ok(out) => out.trim().to_string(),
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    fn archive_cmd(&self, reference: &str, format: ArchiveFormatDto) -> ArchiveRef {
        ArchiveRef {
            repo: self.root(),
            reference: reference.into(),
            format,
            prefix: String::new(),
            directory: self.out_dir(),
            file_name: "export".into(),
            excludes: vec![],
            overwrite: false,
        }
    }
}

/// Nombres de las entradas de un tar sin comprimir (cabeceras de 512 bytes).
fn tar_entries(bytes: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut pos = 0;
    while pos + 512 <= bytes.len() {
        let header = &bytes[pos..pos + 512];
        if header.iter().all(|b| *b == 0) {
            break;
        }
        let name_end = header[..100].iter().position(|b| *b == 0).unwrap_or(100);
        let name = String::from_utf8_lossy(&header[..name_end]).into_owned();
        let size_field = String::from_utf8_lossy(&header[124..136]);
        let size = u64::from_str_radix(size_field.trim_matches(['\0', ' ']), 8).unwrap_or(0);
        let kind = header[156];
        // `g`/`x` son cabeceras pax (git añade el id del commit), no entradas.
        if kind != b'g' && kind != b'x' {
            names.push(name);
        }
        let blocks = size.div_ceil(512);
        pos += 512 + (blocks as usize) * 512;
    }
    names
}

fn targz_entries(path: &str) -> Vec<String> {
    let file = std::fs::read(path).expect("leer tar.gz");
    assert_eq!(&file[..2], &[0x1f, 0x8b], "no es gzip");
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(&file[..])
        .read_to_end(&mut raw)
        .expect("descomprimir");
    tar_entries(&raw)
}

/// Nombres del directorio central de un ZIP (firma `PK\x01\x02`).
fn zip_entries(path: &str) -> Vec<String> {
    let bytes = std::fs::read(path).expect("leer zip");
    assert_eq!(&bytes[..2], b"PK", "no es zip");
    let mut names = Vec::new();
    let mut i = 0;
    while i + 46 <= bytes.len() {
        if bytes[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            let n = u16::from_le_bytes([bytes[i + 28], bytes[i + 29]]) as usize;
            let extra = u16::from_le_bytes([bytes[i + 30], bytes[i + 31]]) as usize;
            let comment = u16::from_le_bytes([bytes[i + 32], bytes[i + 33]]) as usize;
            names.push(String::from_utf8_lossy(&bytes[i + 46..i + 46 + n]).into_owned());
            i += 46 + n + extra + comment;
        } else {
            i += 1;
        }
    }
    names
}

#[tokio::test]
async fn f_38_1_archivar_main_en_zip_contiene_el_arbol_y_no_git() {
    let sb = Sandbox::new().await;
    let handler = ArchiveRefHandler::new(Arc::new(GitArchive::new(sb.git.clone())));
    let out = handler
        .handle(
            sb.archive_cmd("main", ArchiveFormatDto::Zip),
            &Ctx::default(),
        )
        .await
        .expect("archivar");
    assert!(out.path.ends_with("export.zip"), "{}", out.path);
    let size = std::fs::metadata(&out.path).expect("existe").len();
    assert_eq!(out.size_bytes, size);
    assert!(size > 0);
    let names = zip_entries(&out.path);
    assert!(names.contains(&"README.md".to_string()), "{names:?}");
    assert!(names.contains(&"src/main.rs".to_string()), "{names:?}");
    assert!(
        !names.iter().any(|n| n.starts_with(".git/") || n == ".git"),
        "{names:?}"
    );
    // No queda el temporal.
    let leftovers: Vec<_> = std::fs::read_dir(sb.out_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, vec!["export.zip".to_string()]);
}

#[tokio::test]
async fn f_38_1_tar_gz_con_prefijo_y_exclusiones() {
    let sb = Sandbox::new().await;
    let handler = ArchiveRefHandler::new(Arc::new(GitArchive::new(sb.git.clone())));
    let mut cmd = sb.archive_cmd("main", ArchiveFormatDto::TarGz);
    cmd.prefix = "app".into();
    cmd.excludes = vec!["target/".into(), "*.log".into()];
    let out = handler
        .handle(cmd, &Ctx::default())
        .await
        .expect("archivar");
    assert!(out.path.ends_with("export.tar.gz"));
    let names = targz_entries(&out.path);
    assert!(names.contains(&"app/README.md".to_string()), "{names:?}");
    assert!(names.contains(&"app/src/main.rs".to_string()), "{names:?}");
    assert!(
        names.iter().all(|n| n.starts_with("app/")),
        "todo bajo el prefijo: {names:?}"
    );
    assert!(!names.iter().any(|n| n.contains("target")), "{names:?}");
    assert!(!names.iter().any(|n| n.ends_with(".log")), "{names:?}");
    assert!(!names.iter().any(|n| n.contains(".git/")), "{names:?}");
}

#[tokio::test]
async fn f_38_1_archiva_un_tag_o_commit_y_no_pisa_sin_permiso() {
    let sb = Sandbox::new().await;
    sb.sh(&["tag", "v1.0"]).await;
    sb.write("nuevo.txt", "despues\n");
    sb.sh(&["add", "-A"]).await;
    sb.sh(&["commit", "-q", "-m", "segundo"]).await;
    let handler = ArchiveRefHandler::new(Arc::new(GitArchive::new(sb.git.clone())));
    let out = handler
        .handle(
            sb.archive_cmd("v1.0", ArchiveFormatDto::Zip),
            &Ctx::default(),
        )
        .await
        .expect("archivar tag");
    let names = zip_entries(&out.path);
    assert!(!names.contains(&"nuevo.txt".to_string()), "{names:?}");
    let e = handler
        .handle(
            sb.archive_cmd("v1.0", ArchiveFormatDto::Zip),
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "archive.exists");
    let mut overwrite = sb.archive_cmd("HEAD", ArchiveFormatDto::Zip);
    overwrite.overwrite = true;
    handler
        .handle(overwrite, &Ctx::default())
        .await
        .expect("sobrescribir");
    assert!(zip_entries(&out.path).contains(&"nuevo.txt".to_string()));
    let e = handler
        .handle(
            sb.archive_cmd("no-existe", ArchiveFormatDto::Zip),
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "archive.unknown-ref");
}

#[tokio::test]
async fn f_38_2_3_notas_reales_añadir_editar_ver_y_eliminar_sin_tocar_el_commit() {
    let sb = Sandbox::new().await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await;
    let notes = Arc::new(GitNotes::new(sb.git.clone()));
    let ctx = Ctx::default();
    let show = CommitNoteQueryHandler::new(notes.clone());
    let q = || VcCommitNote {
        repo: sb.root(),
        hash: head.clone(),
    };
    assert_eq!(show.handle(q(), &ctx).await.unwrap(), None);

    let set = SetCommitNoteHandler::new(notes.clone());
    set.handle(
        SetCommitNote {
            repo: sb.root(),
            hash: head.clone(),
            text: "Revisado por QA\n-- con «comillas» y $HOME".into(),
        },
        &ctx,
    )
    .await
    .expect("añadir nota");
    assert_eq!(
        show.handle(q(), &ctx).await.unwrap().as_deref(),
        Some("Revisado por QA\n-- con «comillas» y $HOME")
    );
    set.handle(
        SetCommitNote {
            repo: sb.root(),
            hash: head.clone(),
            text: "Editada".into(),
        },
        &ctx,
    )
    .await
    .expect("editar nota");
    assert_eq!(
        show.handle(q(), &ctx).await.unwrap().as_deref(),
        Some("Editada")
    );
    // La nota no crea commits en la rama y queda en el reflog de notas.
    assert_eq!(sb.sh(&["rev-parse", "HEAD"]).await, head);
    assert_eq!(sb.sh(&["rev-list", "--count", "HEAD"]).await, "1");
    let notes_log = sb.sh(&["log", "--oneline", "refs/notes/commits"]).await;
    assert_eq!(notes_log.lines().count(), 2, "{notes_log}");

    RemoveCommitNoteHandler::new(notes.clone())
        .handle(
            RemoveCommitNote {
                repo: sb.root(),
                hash: head.clone(),
            },
            &ctx,
        )
        .await
        .expect("eliminar");
    assert_eq!(show.handle(q(), &ctx).await.unwrap(), None);
    // Eliminar otra vez no falla.
    RemoveCommitNoteHandler::new(notes)
        .handle(
            RemoveCommitNote {
                repo: sb.root(),
                hash: head,
            },
            &ctx,
        )
        .await
        .expect("idempotente");
}

#[tokio::test]
async fn f_38_4_lista_los_commits_con_nota() {
    let sb = Sandbox::new().await;
    let notes = Arc::new(GitNotes::new(sb.git.clone()));
    let ctx = Ctx::default();
    let list = NotesQueryHandler::new(notes.clone());
    assert!(
        list.handle(VcNotes { repo: sb.root() }, &ctx)
            .await
            .unwrap()
            .is_empty(),
        "sin refs/notes/commits"
    );
    let first = sb.sh(&["rev-parse", "HEAD"]).await;
    sb.write("b.txt", "b\n");
    sb.sh(&["add", "-A"]).await;
    sb.sh(&["commit", "-q", "-m", "feat: segundo"]).await;
    let second = sb.sh(&["rev-parse", "HEAD"]).await;
    sb.write("c.txt", "c\n");
    sb.sh(&["add", "-A"]).await;
    sb.sh(&["commit", "-q", "-m", "sin nota"]).await;
    let set = SetCommitNoteHandler::new(notes.clone());
    for (hash, text) in [(&first, "nota uno"), (&second, "nota dos\nmultilínea")] {
        set.handle(
            SetCommitNote {
                repo: sb.root(),
                hash: hash.clone(),
                text: text.into(),
            },
            &ctx,
        )
        .await
        .unwrap();
    }
    let out = list
        .handle(VcNotes { repo: sb.root() }, &ctx)
        .await
        .unwrap();
    assert_eq!(out.len(), 2, "{out:?}");
    let by_hash = |h: &str| out.iter().find(|n| n.hash == h).expect("está");
    assert_eq!(by_hash(&second).note, "nota dos\nmultilínea");
    assert_eq!(by_hash(&second).summary, "feat: segundo");
    assert_eq!(by_hash(&first).note, "nota uno");
    assert_eq!(by_hash(&first).author_name, "Test");
}

#[tokio::test]
async fn f_38_5_publicar_notas_las_sube_al_remoto() {
    let sb = Sandbox::new().await;
    let remote = sb.base.join("remote.git");
    sb.sh(&["init", "-q", "--bare", &remote.to_string_lossy()])
        .await;
    sb.sh(&["remote", "add", "origin", &remote.to_string_lossy()])
        .await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await;
    let notes = Arc::new(GitNotes::new(sb.git.clone()));
    let ctx = Ctx::default();
    SetCommitNoteHandler::new(notes.clone())
        .handle(
            SetCommitNote {
                repo: sb.root(),
                hash: head,
                text: "publicada".into(),
            },
            &ctx,
        )
        .await
        .unwrap();
    PushNotesHandler::new(notes)
        .handle(
            PushNotes {
                repo: sb.root(),
                remote: "origin".into(),
            },
            &ctx,
        )
        .await
        .expect("push de notas");
    let local = sb.sh(&["rev-parse", "refs/notes/commits"]).await;
    let pushed = sb
        .git
        .exec(
            &remote.to_string_lossy(),
            &["rev-parse".to_string(), "refs/notes/commits".to_string()],
        )
        .await
        .expect("el remoto tiene las notas");
    assert_eq!(pushed.trim(), local);
}
