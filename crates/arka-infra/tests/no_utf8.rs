//! Archivos que no son UTF-8 (Latin-1…): el staging parcial y los parches se rechazan con un error
//! claro en vez de escribir `U+FFFD` en el índice, en el árbol o en el parche (F-04.2, F-04.3, F-36).

use std::path::PathBuf;
use std::sync::Arc;

use arka_contract::{ApplyDiffSelection, DiffApplyModeDto, HunkSelectionDto, VcFileDiff};
use arka_core::shared::{AppResult, Ctx, Handler};
use arka_core::version_control::application::ports::PatchFileGateway;
use arka_core::version_control::application::{ApplyDiffSelectionHandler, FileDiffQueryHandler};
use arka_infra::{GitPatches, GitRunner, GitWorkingTree};
use tempfile::TempDir;

const LATIN1: &[u8] = b"uno\ncaf\xe9\n";

struct Sandbox {
    _tmp: TempDir,
    dir: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-latin1-")
            .tempdir()
            .expect("tempdir");
        let global = tmp.path().join("gitconfig");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1");
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            dir,
            git,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        for (k, v) in [
            ("user.name", "Test"),
            ("user.email", "t@x.com"),
            ("core.autocrlf", "false"),
        ] {
            sb.sh(&["config", k, v]).await;
        }
        sb
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        self.git.exec(self.root(), &args).await.expect("git")
    }

    async fn commit(&self, content: &[u8]) {
        self.write(content);
        self.sh(&["add", "f.txt"]).await;
        self.sh(&["commit", "-q", "-m", "cambio"]).await;
    }

    fn write(&self, content: &[u8]) {
        std::fs::write(self.dir.join("f.txt"), content).expect("write");
    }

    fn read(&self) -> Vec<u8> {
        std::fs::read(self.dir.join("f.txt")).expect("read")
    }

    /// Aplica el primer hunk completo con el modo indicado.
    async fn apply(&self, mode: DiffApplyModeDto) -> AppResult<()> {
        let wt = Arc::new(GitWorkingTree::new(self.git.clone()));
        let diff = FileDiffQueryHandler::new(wt.clone())
            .handle(
                VcFileDiff {
                    repo: self.root().into(),
                    path: "f.txt".into(),
                    staged: false,
                },
                &Ctx::default(),
            )
            .await?;
        ApplyDiffSelectionHandler::new(wt.clone(), wt)
            .handle(
                ApplyDiffSelection {
                    repo: self.root().into(),
                    path: "f.txt".into(),
                    fingerprint: diff.fingerprint,
                    mode,
                    hunks: vec![HunkSelectionDto {
                        hunk: 0,
                        lines: vec![],
                    }],
                },
                &Ctx::default(),
            )
            .await
    }
}

#[tokio::test]
async fn f_04_2_preparar_lineas_latin1_se_rechaza_sin_tocar_el_indice() {
    let sb = Sandbox::new().await;
    sb.commit(b"uno\n").await;
    sb.write(LATIN1);
    let err = sb.apply(DiffApplyModeDto::Stage).await.unwrap_err();
    assert_eq!(err.code, "vc.diff-not-utf8");
    assert_eq!(sb.sh(&["diff", "--cached", "--name-only"]).await, "");
}

#[tokio::test]
async fn f_04_3_descartar_lineas_latin1_se_rechaza_sin_tocar_el_archivo() {
    let sb = Sandbox::new().await;
    sb.commit(LATIN1).await;
    sb.write(b"uno\n");
    let err = sb.apply(DiffApplyModeDto::Discard).await.unwrap_err();
    assert_eq!(err.code, "vc.diff-not-utf8");
    assert_eq!(sb.read(), b"uno\n");
}

#[tokio::test]
async fn f_36_1_exportar_un_parche_unico_latin1_se_rechaza_sin_crear_el_archivo() {
    let sb = Sandbox::new().await;
    sb.commit(b"uno\n").await;
    sb.commit(LATIN1).await;
    let patch = sb.dir.with_file_name("uno.patch");
    let err = GitPatches::new(sb.git.clone())
        .export_single(
            sb.root(),
            &["-1".into(), "HEAD".into()],
            patch.to_str().unwrap(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "git.not-utf8");
    assert!(!patch.exists());
}

#[tokio::test]
async fn f_36_1_un_caracter_de_reemplazo_legitimo_se_exporta() {
    let sb = Sandbox::new().await;
    sb.commit(b"uno\n").await;
    sb.commit("uno\n\u{FFFD}\n".as_bytes()).await;
    let patch = sb.dir.with_file_name("uno.patch");
    GitPatches::new(sb.git.clone())
        .export_single(
            sb.root(),
            &["-1".into(), "HEAD".into()],
            patch.to_str().unwrap(),
        )
        .await
        .expect("es UTF-8 válido");
    assert!(
        std::fs::read_to_string(&patch)
            .unwrap()
            .contains("+\u{FFFD}")
    );
}

#[tokio::test]
async fn f_36_2_importar_un_parche_latin1_se_rechaza() {
    let sb = Sandbox::new().await;
    let patch = sb.dir.with_file_name("latin1.patch");
    std::fs::write(&patch, b"+caf\xe9\n").unwrap();
    let err = GitPatches::new(sb.git.clone())
        .read_file(patch.to_str().unwrap())
        .await
        .unwrap_err();
    assert_eq!(err.code, "patch.not-utf8");
}
