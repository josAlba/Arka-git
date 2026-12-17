//! #415 (auditoría, hallazgo 4): los parsers de rutas usan `-z` y no recortan ni entrecomillan.
//!
//! Rutas con espacios al inicio/fin, comillas, tildes y salto de línea sobre git real: comparar
//! refs (F-30), prever conflictos de merge (F-06), listar conflictos para el chat (F-12) y los
//! cambios que ve la memoria (F-21). Solo en Unix: Windows no admite `"` ni `\n` en un nombre.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::VcCompareRefs;
use arka_core::assistant::application::ports::RepoTextSource;
use arka_core::memory::application::ports::RepoSource;
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::CompareRefsQueryHandler;
use arka_core::version_control::application::ports::IntegrationGateway;
use arka_infra::memory::MemoryRepoSource;
use arka_infra::{GitIntegration, GitRefCompare, GitRepoTextSource, GitRunner};
use tempfile::TempDir;

const RAROS: [&str; 4] = [
    " lead.txt ",
    "comillas \"x\".txt",
    "tildes ñá.txt",
    "salto\nlinea.txt",
];

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn raros() -> Vec<String> {
    sorted(RAROS.iter().map(|s| s.to_string()).collect())
}

struct Sandbox {
    _tmp: TempDir,
    dir: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-rutas-")
            .tempdir()
            .expect("tempdir");
        let base = std::fs::canonicalize(tmp.path()).expect("canonicalize");
        let global = base.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1");
        let dir = base.join("w");
        std::fs::create_dir(&dir).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            dir,
            git,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.sh(&["config", "user.name", "Test"]).await;
        sb.sh(&["config", "user.email", "t@x.com"]).await;
        sb.write("base.txt", "base\n");
        sb.sh(&["add", "-A"]).await;
        sb.sh(&["commit", "-q", "-m", "inicial"]).await;
        sb
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    fn write(&self, file: &str, content: &str) {
        std::fs::write(Path::new(&self.dir).join(file), content).expect("write");
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(self.root(), &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn commit_all(&self, content: &str, message: &str) {
        for f in RAROS {
            self.write(f, content);
        }
        self.sh(&["add", "-A"]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    /// `main` y `feature` cambian las mismas rutas raras de forma distinta.
    async fn diverge(&self) {
        self.commit_all("comun\n", "rutas raras").await;
        self.sh(&["switch", "-q", "-c", "feature"]).await;
        self.commit_all("feature\n", "feature").await;
        self.sh(&["switch", "-q", "main"]).await;
        self.commit_all("main\n", "main").await;
    }
}

#[tokio::test]
async fn audit_415_comparar_refs_conserva_las_rutas_de_cada_commit() {
    let sb = Sandbox::new().await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_all("x\n", "feat: rutas raras").await;
    let handler = CompareRefsQueryHandler::new(Arc::new(GitRefCompare::new(sb.git.clone())));
    let dto = handler
        .handle(
            VcCompareRefs {
                repo: sb.root().to_string(),
                base: "main".into(),
                compared: "feature".into(),
            },
            &Ctx::default(),
        )
        .await
        .expect("compare");
    assert_eq!(dto.ahead_commits.len(), 1);
    assert_eq!(dto.ahead_commits[0].summary, "feat: rutas raras");
    assert_eq!(sorted(dto.ahead_commits[0].files.clone()), raros());
}

#[tokio::test]
async fn audit_415_merge_preview_y_conflictos_con_rutas_raras() {
    let sb = Sandbox::new().await;
    sb.diverge().await;
    let preview = GitIntegration::new(sb.git.clone())
        .merge_preview(sb.root(), "feature", "main")
        .await
        .expect("preview");
    assert_eq!(sorted(preview.conflicted_files), raros());

    let _ = sb
        .git
        .exec(sb.root(), &["merge".to_string(), "feature".to_string()])
        .await;
    let text = GitRepoTextSource::new(sb.git.clone());
    assert_eq!(
        sorted(text.conflicted_files(sb.root()).await.expect("conflicts")),
        raros()
    );
}

#[tokio::test]
async fn audit_415_la_memoria_ve_los_cambios_con_rutas_raras() {
    let sb = Sandbox::new().await;
    sb.commit_all("uno\n", "rutas raras").await;
    for f in RAROS {
        sb.write(f, "dos\n");
    }
    let source = MemoryRepoSource::new(sb.git.clone(), "/home/ana");
    assert_eq!(
        sorted(source.changed_paths(sb.root(), false).await.expect("diff")),
        raros()
    );
    sb.sh(&["add", "-A"]).await;
    assert_eq!(
        sorted(source.changed_paths(sb.root(), true).await.expect("diff")),
        raros()
    );
}
