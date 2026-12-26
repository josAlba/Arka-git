//! La configuración global del usuario no puede cambiar lo que Arka parsea: prefijos de diff, diff
//! externo, textconv, firmas en `git log`, colores y columnas se neutralizan en `GitRunner`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use arka_contract::{
    ApplyDiffSelection, DiffApplyModeDto, FileDiffDto, HistoryFilterDto, HunkSelectionDto,
    VcFileDiff,
};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::ports::{
    CommitHistoryReader, PatchFileGateway, StashReader, WorktreeReader,
};
use arka_core::version_control::application::{ApplyDiffSelectionHandler, FileDiffQueryHandler};
use arka_infra::{
    GitHistoryReader, GitPatches, GitRunner, GitStashes, GitWorkingTree, GitWorktrees,
};
use tempfile::TempDir;

/// Todo lo que un usuario puede tener en `~/.gitconfig` y rompería a un parser.
const HOSTIL: &str = "\
[diff]
\tnoprefix = true
\tmnemonicPrefix = true
\texternal = arka-diff-externo-inexistente
\tsuppressBlankEmpty = true
\tsubmodule = log
\tsrcPrefix = viejo/
\tdstPrefix = nuevo/
[diff \"mayus\"]
\ttextconv = arka-textconv-inexistente
[format]
\tnoprefix = true
[log]
\tshowSignature = true
[color]
\tui = always
\tdiff = always
\tstatus = always
\tbranch = always
[column]
\tui = always
\tbranch = always
";

struct Sandbox {
    _tmp: TempDir,
    base: PathBuf,
    dir: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-hostil-")
            .tempdir()
            .expect("tempdir");
        let base = tmp.path().to_path_buf();
        let global = base.join("gitconfig");
        std::fs::write(&global, HOSTIL).expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1");
        let dir = base.join("w");
        std::fs::create_dir_all(dir.join("src")).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            base,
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

    fn write(&self, file: &str, content: &str) {
        std::fs::write(self.dir.join(file), content).expect("write");
    }

    async fn commit_all(&self, message: &str) {
        self.sh(&["add", "-A"]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    async fn diff(&self, path: &str) -> FileDiffDto {
        FileDiffQueryHandler::new(Arc::new(GitWorkingTree::new(self.git.clone())))
            .handle(
                VcFileDiff {
                    repo: self.root().into(),
                    path: path.into(),
                    staged: false,
                },
                &Ctx::default(),
            )
            .await
            .expect("diff")
    }

    async fn stage_first_hunk(&self, path: &str) {
        let fingerprint = self.diff(path).await.fingerprint;
        let wt = Arc::new(GitWorkingTree::new(self.git.clone()));
        ApplyDiffSelectionHandler::new(wt.clone(), wt)
            .handle(
                ApplyDiffSelection {
                    repo: self.root().into(),
                    path: path.into(),
                    fingerprint,
                    mode: DiffApplyModeDto::Stage,
                    hunks: vec![HunkSelectionDto {
                        hunk: 0,
                        lines: vec![],
                    }],
                },
                &Ctx::default(),
            )
            .await
            .expect("stage parcial");
    }
}

#[tokio::test]
async fn f_04_2_el_stage_parcial_no_cae_en_otro_archivo_con_noprefix() {
    let sb = Sandbox::new().await;
    // Mismo contenido en `a` y `src/a`: con `diff.noprefix`, `git apply` quitaría `src/`.
    sb.write("a", "1\n\n3\n");
    sb.write("src/a", "1\n\n3\n");
    sb.commit_all("base").await;
    sb.write("src/a", "1\n\ntres\n");

    let diff = sb.diff("src/a").await;
    assert_eq!(diff.hunks.len(), 1);
    // La línea vacía de contexto también cuenta (`diff.suppressBlankEmpty`).
    assert_eq!(diff.hunks[0].lines.len(), 4);

    sb.stage_first_hunk("src/a").await;
    assert_eq!(
        sb.sh(&["diff", "--cached", "--name-only"]).await.trim(),
        "src/a"
    );
    assert_eq!(sb.sh(&["show", ":src/a"]).await, "1\n\ntres\n");
}

#[tokio::test]
async fn f_04_2_el_diff_seleccionable_ignora_textconv() {
    let sb = Sandbox::new().await;
    sb.write(".gitattributes", "*.txt diff=mayus\n");
    sb.write("x.txt", "uno\n");
    sb.commit_all("base").await;
    sb.write("x.txt", "dos\n");
    assert_eq!(sb.diff("x.txt").await.hunks[0].lines[1].text, "dos");
}

#[tokio::test]
async fn f_09_el_diff_de_un_stash_ignora_el_diff_externo() {
    let sb = Sandbox::new().await;
    sb.write("a", "1\n");
    sb.commit_all("base").await;
    sb.write("a", "2\n");
    sb.sh(&["stash", "push", "-q"]).await;
    let diff = GitStashes::new(sb.git.clone())
        .diff(sb.root(), 0)
        .await
        .expect("diff del stash");
    assert!(diff.starts_with("diff --git a/a b/a\n"), "{diff}");
}

#[tokio::test]
async fn f_05_las_ramas_integradas_se_reconocen_con_color_y_columnas() {
    let sb = Sandbox::new().await;
    sb.write("a", "1\n");
    sb.commit_all("base").await;
    sb.sh(&["branch", "vieja"]).await;
    sb.sh(&["branch", "otra"]).await;
    assert!(
        GitWorktrees::new(sb.git.clone())
            .is_branch_merged(sb.root(), "vieja")
            .await
            .expect("merged")
    );
}

#[tokio::test]
async fn f_36_1_el_parche_exportado_lleva_prefijos() {
    let sb = Sandbox::new().await;
    sb.write("src/a", "1\n");
    sb.commit_all("base").await;
    sb.write("src/a", "2\n");
    sb.commit_all("cambio").await;
    let patch = sb.base.join("uno.patch");
    GitPatches::new(sb.git.clone())
        .export_single(
            sb.root(),
            &["-1".into(), "HEAD".into()],
            patch.to_str().expect("utf8"),
        )
        .await
        .expect("export");
    let text = std::fs::read_to_string(&patch).expect("read");
    assert!(text.contains("\n--- a/src/a\n+++ b/src/a\n"), "{text}");
}

/// Firma con SSH (sin agente ni llavero): `git log` antepondría la verificación a cada commit.
#[tokio::test]
async fn f_02_1_el_historial_de_commits_firmados_conserva_el_hash() {
    let sb = Sandbox::new().await;
    let key = sb.base.join("clave");
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("ssh-keygen no está instalado; se omite el test.");
        return;
    }
    let public = std::fs::read_to_string(key.with_extension("pub")).expect("pub");
    let allowed = sb.base.join("allowed");
    std::fs::write(&allowed, format!("t@x.com {public}")).expect("allowed");
    let path = |p: &Path| p.to_string_lossy().into_owned();
    for (k, v) in [
        ("gpg.format", "ssh".to_string()),
        ("user.signingkey", path(&key)),
        ("gpg.ssh.allowedSignersFile", path(&allowed)),
        ("commit.gpgsign", "true".to_string()),
    ] {
        sb.sh(&["config", k, &v]).await;
    }
    sb.write("a", "1\n");
    sb.commit_all("firmado").await;
    let head = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();

    let history = GitHistoryReader::new(sb.git.clone());
    let log = history
        .log(sb.root(), &HistoryFilterDto::default(), 10)
        .await
        .expect("log");
    assert_eq!(log[0].hash, head);
    let detail = history
        .commit_detail(sb.root(), &head)
        .await
        .expect("detalle");
    assert_eq!(detail.hash, head);
}
