//! F-11: historial de archivo y blame contra repositorios reales temporales.

use std::path::{Path, PathBuf};

use arka_core::version_control::application::ports::FileHistoryReader;
use arka_infra::{GitHistoryReader, GitRunner};
use tempfile::TempDir;

fn canonical(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).expect("canonicalize");
    match c.to_string_lossy().strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => c,
    }
}

struct Sandbox {
    _tmp: TempDir,
    dir: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-f11-")
            .tempdir()
            .expect("tempdir");
        let dir = canonical(tmp.path());
        let global = dir.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Ana")
            .with_env("GIT_AUTHOR_EMAIL", "ana@x.com")
            .with_env("GIT_COMMITTER_NAME", "Ana")
            .with_env("GIT_COMMITTER_EMAIL", "ana@x.com");
        let work = dir.join("w");
        std::fs::create_dir(&work).expect("workdir");
        Self {
            _tmp: tmp,
            dir: work,
            git,
        }
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    async fn sh(&self, cwd: &str, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        self.git
            .exec(cwd, &args)
            .await
            .unwrap_or_else(|e| panic!("git {}: {e}", args.join(" ")))
    }

    async fn init(&self) {
        let root = self.root();
        self.sh(root, &["init", "-q", "-b", "main"]).await;
        self.sh(root, &["config", "user.name", "Ana"]).await;
        self.sh(root, &["config", "user.email", "ana@x.com"]).await;
    }

    async fn write_commit(&self, file: &str, content: &str, message: &str) {
        std::fs::write(self.dir.join(file), content).expect("write");
        self.sh(self.root(), &["add", "--", file]).await;
        self.sh(self.root(), &["commit", "-q", "-m", message]).await;
    }
}

#[tokio::test]
async fn f_11_historial_sigue_renombrados_con_espacios_y_unicode() {
    let sb = Sandbox::new();
    sb.init().await;
    sb.write_commit(
        "a b.txt",
        "linea1\nlinea2\nlinea3\nlinea4\n",
        "feat: inicial",
    )
    .await;
    sb.write_commit(
        "a b.txt",
        "linea1\nlinea2\nlinea3\nlinea4\nlinea5\n",
        "fix: cambia",
    )
    .await;
    sb.sh(sb.root(), &["mv", "--", "a b.txt", "renombrado ñ.txt"])
        .await;
    sb.write_commit(
        "renombrado ñ.txt",
        "linea1\nlinea2\nlinea3\nlinea4\nlinea5\nlinea6\n",
        "refactor: renombra",
    )
    .await;

    let reader = GitHistoryReader::new(sb.git.clone());
    let history = reader
        .file_history(sb.root(), "renombrado ñ.txt", 10)
        .await
        .expect("historial");
    let summaries: Vec<&str> = history.iter().map(|e| e.summary.as_str()).collect();
    assert_eq!(
        summaries,
        vec!["refactor: renombra", "fix: cambia", "feat: inicial"]
    );
    assert_eq!(history[0].status, "R");
    assert_eq!(history[0].path, "renombrado ñ.txt");
    assert_eq!(history[0].previous_path.as_deref(), Some("a b.txt"));
    assert_eq!(history[1].status, "M");
    assert_eq!(history[1].path, "a b.txt");
    assert_eq!(history[2].status, "A");
    assert_eq!(history[2].path, "a b.txt");
    assert_eq!(
        (
            history[0].author_name.as_str(),
            history[0].author_email.as_str()
        ),
        ("Ana", "ana@x.com")
    );
    assert!(history.iter().all(|e| !e.date.is_empty()));

    // paginación: el puerto devuelve como máximo lo pedido
    assert_eq!(
        reader
            .file_history(sb.root(), "renombrado ñ.txt", 2)
            .await
            .unwrap()
            .len(),
        2
    );
    // un archivo sin commits no rompe la consulta
    assert!(
        reader
            .file_history(sb.root(), "nuevo.txt", 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn f_11_blame_agrupa_lineas_tras_varios_commits() {
    let sb = Sandbox::new();
    sb.init().await;
    sb.write_commit("archivo.txt", "uno\ndos\ntres\n", "feat: inicial")
        .await;
    sb.write_commit("archivo.txt", "uno\nDOS\ntres\ncuatro\n", "fix: cambia")
        .await;

    let reader = GitHistoryReader::new(sb.git.clone());
    let report = reader.blame(sb.root(), "archivo.txt").await.expect("blame");
    assert!(!report.binary);
    assert_eq!(report.total_lines, 4);
    let lines: Vec<(u32, &str)> = report
        .groups
        .iter()
        .flat_map(|g| g.lines.iter().map(|l| (l.line_no, l.text.as_str())))
        .collect();
    assert_eq!(
        lines,
        vec![(1, "uno"), (2, "DOS"), (3, "tres"), (4, "cuatro")]
    );
    assert!(report.groups.len() >= 2);
    assert!(report.groups.iter().all(|g| {
        !g.commit.hash.is_empty()
            && g.commit.author_name == "Ana"
            && g.commit.author_email == "ana@x.com"
            && g.commit.date.starts_with("20")
    }));
}

#[tokio::test]
async fn f_11_blame_avisa_de_archivos_sin_seguimiento_y_binarios() {
    let sb = Sandbox::new();
    sb.init().await;
    sb.write_commit("base.txt", "base\n", "chore: base").await;
    std::fs::write(sb.dir.join("nuevo.txt"), "sin commit\n").expect("write untracked");

    let reader = GitHistoryReader::new(sb.git.clone());
    let e = reader
        .blame(sb.root(), "nuevo.txt")
        .await
        .expect_err("sin seguimiento");
    assert_eq!(e.code, "blame.untracked");
    assert!(e.message.contains("versionado"));

    std::fs::write(sb.dir.join("bin.dat"), [0u8, 1, 2, 3]).expect("write bin");
    sb.sh(sb.root(), &["add", "--", "bin.dat"]).await;
    sb.sh(sb.root(), &["commit", "-q", "-m", "chore: binario"])
        .await;
    let report = reader.blame(sb.root(), "bin.dat").await.expect("blame");
    assert!(report.binary);
    assert!(report.groups.is_empty());
    assert_eq!(report.total_lines, 0);
}
