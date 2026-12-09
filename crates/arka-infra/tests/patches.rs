//! F-36: exportar parches en un repo temporal e importarlos en otro con `git am`/`git apply`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    PatchApplyModeDto, PatchRangeDto, PatchSourceDto, RepoOperation, VcApplyPatch, VcExportPatches,
    VcPatchExportPreview, VcPreviewPatch,
};
use arka_core::shared::{AppResult, Ctx, Handler};
use arka_core::version_control::application::ports::{IntegrationGateway, WorkingTreeGateway};
use arka_core::version_control::application::{
    ApplyPatchHandler, ExportPatchesHandler, PatchExportPreviewQueryHandler,
    PreviewPatchQueryHandler,
};
use arka_infra::{GitIntegration, GitPatches, GitRunner, GitWorkingTree};
use tempfile::TempDir;

fn canonical(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).expect("canonicalize");
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => c,
    }
}

/// Dos repos (`origen` y `destino`) con la misma base y una carpeta para los parches.
struct Sandbox {
    _tmp: TempDir,
    base: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-patches-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let global = base.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_COMMITTER_NAME", "Integrador")
            .with_env("GIT_COMMITTER_EMAIL", "int@x.com");
        for dir in ["origen", "destino", "parches"] {
            std::fs::create_dir(base.join(dir)).expect("mkdir");
        }
        let sb = Self {
            _tmp: tmp,
            base,
            git,
        };
        for repo in ["origen", "destino"] {
            sb.sh(repo, &["init", "-q", "-b", "main"]).await;
            sb.commit(repo, "Base", "a.txt", "uno\ndos\ntres\n", "inicial")
                .await;
        }
        sb
    }

    fn path(&self, name: &str) -> String {
        self.base.join(name).to_string_lossy().into_owned()
    }

    async fn sh(&self, repo: &str, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(&self.path(repo), &args).await {
            Ok(out) => out.trim().to_string(),
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn commit(&self, repo: &str, author: &str, file: &str, content: &str, message: &str) {
        std::fs::write(self.base.join(repo).join(file), content).expect("write");
        self.sh(repo, &["add", "--", file]).await;
        let who = format!(
            "{author} <{}@x.com>",
            author.split(' ').next().unwrap().to_lowercase()
        );
        let date = "--date=2026-12-01T10:00:00+01:00";
        self.sh(
            repo,
            &["commit", "-q", date, "--author", &who, "-m", message],
        )
        .await;
    }

    fn patches(&self) -> Arc<GitPatches> {
        Arc::new(GitPatches::new(self.git.clone()))
    }

    async fn export(&self, range: PatchRangeDto, single: bool) -> AppResult<Vec<String>> {
        ExportPatchesHandler::new(self.patches())
            .handle(
                VcExportPatches {
                    repo: self.path("origen"),
                    range,
                    out_dir: self.path("parches"),
                    single_file: single,
                    file_name: None,
                },
                &Ctx::default(),
            )
            .await
            .map(|dto| dto.files)
    }

    async fn apply(
        &self,
        source: PatchSourceDto,
        mode: PatchApplyModeDto,
    ) -> AppResult<arka_contract::OperationOutcomeDto> {
        ApplyPatchHandler::new(self.patches())
            .handle(
                VcApplyPatch {
                    repo: self.path("destino"),
                    source,
                    mode,
                },
                &Ctx::default(),
            )
            .await
    }

    async fn preview(&self, source: PatchSourceDto) -> arka_contract::PatchPreviewDto {
        PreviewPatchQueryHandler::new(self.patches())
            .handle(
                VcPreviewPatch {
                    repo: self.path("destino"),
                    source,
                },
                &Ctx::default(),
            )
            .await
            .expect("preview")
    }
}

#[tokio::test]
async fn f_36_exportar_un_commit_y_aplicarlo_con_am_en_otro_repo_conserva_el_autor() {
    let sb = Sandbox::new().await;
    sb.commit(
        "origen",
        "José López",
        "a.txt",
        "uno\nDOS\ntres\n",
        "feat: dos en mayúsculas",
    )
    .await;
    let files = sb
        .export(PatchRangeDto::Commit { rev: "HEAD".into() }, true)
        .await
        .expect("export");
    assert_eq!(files.len(), 1);
    assert!(
        files[0].ends_with("feat-dos-en-may-sculas.patch"),
        "{files:?}"
    );
    let source = PatchSourceDto::Files {
        paths: files.clone(),
    };

    let preview = sb.preview(source.clone()).await;
    assert!(preview.is_mailbox);
    assert!(preview.applies, "{:?}", preview.check_message);
    assert_eq!(preview.commits[0].author_name, "José López");
    assert_eq!(preview.commits[0].subject, "feat: dos en mayúsculas");
    assert_eq!(preview.files[0].path, "a.txt");
    assert_eq!(
        (preview.files[0].additions, preview.files[0].deletions),
        (1, 1)
    );

    let out = sb.apply(source, PatchApplyModeDto::Am).await.expect("am");
    assert!(!out.in_progress, "{}", out.message);
    let log = sb
        .sh("destino", &["log", "-1", "--format=%an <%ae>|%cn|%s"])
        .await;
    assert_eq!(
        log,
        "José López <josé@x.com>|Integrador|feat: dos en mayúsculas"
    );
    let content = std::fs::read_to_string(sb.base.join("destino/a.txt")).unwrap();
    assert_eq!(content, "uno\nDOS\ntres\n");

    // Un segundo export con el mismo nombre no pisa el archivo.
    let err = sb
        .export(PatchRangeDto::Commit { rev: "HEAD".into() }, true)
        .await
        .unwrap_err();
    assert_eq!(err.code, "patch.file-exists");
}

#[tokio::test]
async fn f_36_exportar_una_rama_como_serie_numerada_y_aplicarla_entera() {
    let sb = Sandbox::new().await;
    sb.sh("origen", &["switch", "-q", "-c", "feature/x"]).await;
    sb.commit("origen", "Ana", "b.txt", "be\n", "feat: b").await;
    sb.commit("origen", "Luis", "c.txt", "ce\n", "feat: c")
        .await;
    let range = PatchRangeDto::Range {
        from: "main".into(),
        to: "feature/x".into(),
    };
    let commits = PatchExportPreviewQueryHandler::new(sb.patches())
        .handle(
            VcPatchExportPreview {
                repo: sb.path("origen"),
                range: range.clone(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    let subjects: Vec<&str> = commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, vec!["feat: c", "feat: b"]);
    assert_eq!(commits[0].files[0].path, "c.txt");

    let files = sb.export(range, false).await.expect("series");
    assert_eq!(files.len(), 2);
    assert!(files[0].ends_with("0001-feat-b.patch"), "{files:?}");
    assert!(files[1].ends_with("0002-feat-c.patch"), "{files:?}");

    let source = PatchSourceDto::Files { paths: files };
    let preview = sb.preview(source.clone()).await;
    assert_eq!(preview.commits.len(), 2);
    assert!(preview.applies);
    let out = sb.apply(source, PatchApplyModeDto::Am).await.unwrap();
    assert!(!out.in_progress);
    let log = sb.sh("destino", &["log", "--format=%an:%s", "-2"]).await;
    assert_eq!(log, "Luis:feat: c\nAna:feat: b");
}

#[tokio::test]
async fn f_36_un_conflicto_en_am_deja_la_operacion_en_curso_y_se_puede_continuar() {
    let sb = Sandbox::new().await;
    sb.commit("origen", "Ana", "a.txt", "uno\nDOS\ntres\n", "feat: ana")
        .await;
    sb.commit(
        "destino",
        "Luis",
        "a.txt",
        "uno\nzwei\ntres\n",
        "feat: luis",
    )
    .await;
    let files = sb
        .export(PatchRangeDto::Commit { rev: "HEAD".into() }, true)
        .await
        .unwrap();
    let source = PatchSourceDto::Files { paths: files };

    let preview = sb.preview(source.clone()).await;
    assert!(!preview.applies);
    assert_eq!(preview.conflicting_files, vec!["a.txt"]);

    let out = sb.apply(source, PatchApplyModeDto::Am).await.unwrap();
    assert!(out.in_progress, "{}", out.message);
    assert_eq!(out.operation, Some(RepoOperation::Am));
    assert_eq!(out.conflicted_files, vec!["a.txt"]);
    let wt = GitWorkingTree::new(sb.git.clone());
    let status = wt.status(&sb.path("destino")).await.unwrap();
    assert_eq!(status.operation, Some(RepoOperation::Am));

    // Se resuelve como haría el editor de conflictos (F-07): contenido final + `git add`.
    std::fs::write(sb.base.join("destino/a.txt"), "uno\nDOS y zwei\ntres\n").unwrap();
    sb.sh("destino", &["add", "--", "a.txt"]).await;
    let integration = GitIntegration::new(sb.git.clone());
    let cont = integration
        .continue_operation(&sb.path("destino"))
        .await
        .unwrap();
    assert!(!cont.in_progress, "{}", cont.message);
    let log = sb.sh("destino", &["log", "-1", "--format=%an|%s"]).await;
    assert_eq!(log, "Ana|feat: ana");
    let status = wt.status(&sb.path("destino")).await.unwrap();
    assert_eq!(status.operation, None);
}

#[tokio::test]
async fn f_36_un_am_en_curso_se_puede_abortar_o_saltar() {
    let sb = Sandbox::new().await;
    sb.commit("origen", "Ana", "a.txt", "uno\nDOS\ntres\n", "feat: ana")
        .await;
    sb.commit(
        "destino",
        "Luis",
        "a.txt",
        "uno\nzwei\ntres\n",
        "feat: luis",
    )
    .await;
    let head = sb.sh("destino", &["rev-parse", "HEAD"]).await;
    let files = sb
        .export(PatchRangeDto::Commit { rev: "HEAD".into() }, true)
        .await
        .unwrap();
    let source = PatchSourceDto::Files { paths: files };
    let integration = GitIntegration::new(sb.git.clone());

    let out = sb
        .apply(source.clone(), PatchApplyModeDto::Am)
        .await
        .unwrap();
    assert!(out.in_progress);
    let aborted = integration
        .abort_operation(&sb.path("destino"))
        .await
        .unwrap();
    assert!(!aborted.in_progress, "{}", aborted.message);
    assert_eq!(sb.sh("destino", &["rev-parse", "HEAD"]).await, head);
    let content = std::fs::read_to_string(sb.base.join("destino/a.txt")).unwrap();
    assert_eq!(content, "uno\nzwei\ntres\n");

    let out = sb.apply(source, PatchApplyModeDto::Am).await.unwrap();
    assert!(out.in_progress);
    let skipped = integration
        .skip_operation(&sb.path("destino"))
        .await
        .unwrap();
    assert!(!skipped.in_progress, "{}", skipped.message);
    assert_eq!(sb.sh("destino", &["rev-parse", "HEAD"]).await, head);
}

#[tokio::test]
async fn f_36_pegar_un_diff_y_aplicarlo_solo_al_arbol_de_trabajo() {
    let sb = Sandbox::new().await;
    sb.commit("origen", "Ana", "a.txt", "uno\nDOS\ntres\n", "feat: ana")
        .await;
    let diff = sb.sh("origen", &["diff", "HEAD~1", "HEAD"]).await + "\n";
    let head = sb.sh("destino", &["rev-parse", "HEAD"]).await;
    let source = PatchSourceDto::Text { content: diff };

    let preview = sb.preview(source.clone()).await;
    assert!(!preview.is_mailbox);
    assert!(preview.applies);
    let err = sb
        .apply(source.clone(), PatchApplyModeDto::Am)
        .await
        .unwrap_err();
    assert_eq!(err.code, "patch.not-a-mailbox");

    let out = sb.apply(source, PatchApplyModeDto::Apply).await.unwrap();
    assert!(!out.in_progress);
    assert_eq!(sb.sh("destino", &["rev-parse", "HEAD"]).await, head);
    let status = sb.sh("destino", &["status", "--porcelain"]).await;
    assert_eq!(status, "M a.txt");
}

#[tokio::test]
async fn f_36_git_apply_no_toca_nada_si_el_parche_no_aplica() {
    let sb = Sandbox::new().await;
    sb.commit("origen", "Ana", "a.txt", "uno\nDOS\ntres\n", "feat: ana")
        .await;
    sb.commit(
        "destino",
        "Luis",
        "a.txt",
        "uno\nzwei\ntres\n",
        "feat: luis",
    )
    .await;
    let diff = sb.sh("origen", &["diff", "HEAD~1", "HEAD"]).await + "\n";
    let err = sb
        .apply(
            PatchSourceDto::Text { content: diff },
            PatchApplyModeDto::Apply,
        )
        .await
        .unwrap_err();
    assert!(!err.message.is_empty());
    assert_eq!(sb.sh("destino", &["status", "--porcelain"]).await, "");
}
