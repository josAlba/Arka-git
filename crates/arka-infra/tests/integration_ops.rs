//! F-06: integración real con git para merge, rebase interactivo, cherry-pick, revert y reset.
//!
//! Cada test usa su propio repositorio temporal, configuración global vacía e identidad por
//! variables de entorno (igual que `git_integration.rs`).

use std::path::{Path, PathBuf};

use arka_contract::{MergeStrategyDto, RebaseActionDto, RepoOperation, ResetKindDto};
use arka_core::shared::AppResult;
#[cfg(unix)]
use arka_core::shared::DomainError;
use arka_core::version_control::application::ports::{
    IntegrationGateway, OperationOutcome, WorkingTreeGateway,
};
use arka_core::version_control::domain::{
    MergeStrategy, RebaseAction, RebasePlan, RebaseStep, ResetKind,
};
use arka_infra::{GitIntegration, GitRunner, GitWorkingTree};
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
    dir: PathBuf,
    git: GitRunner,
}

impl Sandbox {
    async fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-f06-")
            .tempdir()
            .expect("tempdir");
        let dir = canonical(tmp.path());
        let global = dir.join(".gitconfig-global");
        std::fs::write(&global, "").expect("global config");
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        let dir_path = dir.join("w");
        std::fs::create_dir(&dir_path).expect("workdir");
        let sb = Self {
            _tmp: tmp,
            dir: dir_path,
            git,
        };
        sb.init().await;
        sb
    }

    async fn init(&self) {
        let args: Vec<String> = ["init", "-q", "-b", "main"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        self.git.exec(self.root(), &args).await.expect("init");
        for (k, v) in [("user.name", "Test"), ("user.email", "t@x.com")] {
            let args: Vec<String> = ["config", k, v].iter().map(|s| s.to_string()).collect();
            self.git.exec(self.root(), &args).await.expect("config");
        }
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    async fn sh(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(self.root(), &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn commit_file(&self, file: &str, content: &str, message: &str) {
        write(self.root(), file, content);
        self.sh(&["add", "--", file]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    fn integration(&self) -> GitIntegration {
        GitIntegration::new(self.git.clone())
    }

    fn working_tree(&self) -> GitWorkingTree {
        GitWorkingTree::new(self.git.clone())
    }

    async fn subjects(&self, range: &str) -> Vec<String> {
        let out = self.sh(&["log", "--format=%s", range, "--"]).await;
        out.lines().map(str::to_string).collect()
    }

    async fn branch(&self) -> String {
        self.sh(&["branch", "--show-current"])
            .await
            .trim()
            .to_string()
    }

    async fn file(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.join(file)).unwrap_or_default()
    }

    fn file_exists(&self, file: &str) -> bool {
        self.dir.join(file).exists()
    }
}

fn write(dir: &str, file: &str, content: &str) {
    std::fs::write(Path::new(dir).join(file), content).expect("write");
}

fn plan(steps: &[(&str, RebaseAction)]) -> RebasePlan {
    RebasePlan::new(
        steps
            .iter()
            .map(|(hash, action)| RebaseStep::new(*hash, *action))
            .collect(),
    )
    .expect("plan válido")
}

#[tokio::test]
async fn f_06_merge_preview_y_ff_only() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("feature.txt", "f", "feature").await;
    sb.sh(&["switch", "-q", "main"]).await;

    let integration = sb.integration();
    let preview = integration
        .merge_preview(sb.root(), "feature", "main")
        .await
        .expect("preview");
    assert_eq!(preview.commits.len(), 1);
    assert!(preview.fast_forward);
    assert!(!preview.already_up_to_date);
    assert!(preview.conflicted_files.is_empty());

    let out = integration
        .merge(
            sb.root(),
            "feature",
            "main",
            MergeStrategy::FfOnly,
            None,
            None,
        )
        .await
        .expect("merge");
    assert!(!out.in_progress, "{}", out.message);
    assert_eq!(sb.branch().await, "main");
    assert_eq!(sb.subjects("HEAD").await[0], "feature");
    assert!(sb.file_exists("feature.txt"));
}

#[tokio::test]
async fn f_06_merge_preview_detecta_conflictos_y_abortar_restaura() {
    let sb = Sandbox::new().await;
    sb.commit_file("a.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "feature", "feature").await;
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file("a.txt", "main", "main").await;

    let integration = sb.integration();
    let preview = integration
        .merge_preview(sb.root(), "feature", "main")
        .await
        .expect("preview");
    assert!(!preview.fast_forward);
    assert_eq!(preview.conflicted_files, ["a.txt"]);

    let out = integration
        .merge(
            sb.root(),
            "feature",
            "main",
            MergeStrategy::NoFf,
            None,
            None,
        )
        .await
        .expect("merge");
    assert!(out.in_progress);
    assert_eq!(out.operation, Some(RepoOperation::Merge));
    assert_eq!(out.conflicted_files, ["a.txt"]);

    let status = sb.working_tree().status(sb.root()).await.expect("status");
    assert_eq!(status.operation, Some(RepoOperation::Merge));
    assert!(status.files.iter().any(|f| f.path == "a.txt"));

    let aborted = integration.abort_operation(sb.root()).await.expect("abort");
    assert!(!aborted.in_progress);
    assert_eq!(sb.branch().await, "main");
    assert_eq!(sb.file("a.txt").await, "main");
    assert!(!sb.subjects("HEAD").await[0].contains("Merge"));
}

#[tokio::test]
async fn f_06_merge_squash_aplana_sin_commit() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("uno.txt", "1", "uno").await;
    sb.commit_file("dos.txt", "2", "dos").await;
    sb.sh(&["switch", "-q", "main"]).await;

    let integration = sb.integration();
    let out = integration
        .merge(
            sb.root(),
            "feature",
            "main",
            MergeStrategy::Squash,
            None,
            None,
        )
        .await
        .expect("merge squash");
    assert!(!out.in_progress, "{}", out.message);
    // Sin commit nuevo: HEAD sigue igual y los dos archivos están en el índice.
    assert_eq!(sb.subjects("HEAD").await[0], "base");
    let staged = sb.sh(&["diff", "--cached", "--name-only"]).await;
    assert!(
        staged.contains("uno.txt") && staged.contains("dos.txt"),
        "{staged}"
    );
}

#[tokio::test]
async fn f_06_rebase_reordena_drop_squash_reword_y_fixup() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "A", "A").await;
    sb.commit_file("b.txt", "B", "B").await;
    sb.commit_file("c.txt", "C", "C").await;
    sb.commit_file("d.txt", "D", "D").await;
    sb.commit_file("e.txt", "E", "E").await;
    let hashes: Vec<String> = sb
        .sh(&["rev-list", "--reverse", "main..feature"])
        .await
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(hashes.len(), 5);

    let integration = sb.integration();
    let preview = integration
        .rebase_preview(sb.root(), "main")
        .await
        .expect("preview");
    assert_eq!(
        preview
            .iter()
            .map(|c| c.summary.as_str())
            .collect::<Vec<_>>(),
        ["A", "B", "C", "D", "E"]
    );

    // B primero, A fuera, C se funde en B, D cambia de mensaje y E se funde en D.
    let mut steps = vec![
        RebaseStep::new(hashes[1].clone(), RebaseAction::Pick),
        RebaseStep::new(hashes[0].clone(), RebaseAction::Drop),
        RebaseStep::new(hashes[2].clone(), RebaseAction::Squash),
        RebaseStep::reword(hashes[3].clone(), "D reworded"),
        RebaseStep::new(hashes[4].clone(), RebaseAction::Fixup),
    ];
    let plan = RebasePlan::new(std::mem::take(&mut steps)).expect("plan");
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(!out.in_progress, "{}", out.message);
    assert_eq!(sb.branch().await, "feature");

    let subjects = sb.subjects("main..HEAD").await;
    assert_eq!(subjects, ["D reworded", "B"]);
    let squashed = sb.sh(&["log", "-1", "--format=%B", "HEAD~1"]).await;
    assert!(
        squashed.contains('B') && squashed.contains('C'),
        "{squashed}"
    );

    assert!(!sb.file_exists("a.txt"), "el commit A se descartó");
    for f in ["b.txt", "c.txt", "d.txt", "e.txt"] {
        assert!(sb.file_exists(f), "falta {f}");
    }
    let status = sb.working_tree().status(sb.root()).await.expect("status");
    assert_eq!(status.operation, None);
}

/// #367: el squash desde el grafo es un rebase sobre el padre del commit más antiguo (un hash,
/// no una rama): el primero con el mensaje combinado (reword) y el resto fixup; los de encima
/// se vuelven a aplicar.
#[tokio::test]
async fn i367_squash_desde_el_grafo_sobre_el_padre_con_reword_y_fixup() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "A", "A").await;
    sb.commit_file("b.txt", "B", "B").await;
    sb.commit_file("c.txt", "C", "C").await;
    sb.commit_file("d.txt", "D", "D").await;
    let hashes: Vec<String> = sb
        .sh(&["rev-list", "--reverse", "main..feature"])
        .await
        .lines()
        .map(str::to_string)
        .collect();
    let base = sb
        .sh(&["rev-parse", &format!("{}^", hashes[0])])
        .await
        .trim()
        .to_string();

    let integration = sb.integration();
    let preview = integration
        .rebase_preview(sb.root(), &base)
        .await
        .expect("preview");
    assert_eq!(preview.len(), 4);

    // A, B y C se combinan en uno con mensaje editado; D se vuelve a aplicar encima.
    let plan = RebasePlan::new(vec![
        RebaseStep::reword(hashes[0].clone(), "ABC combinados"),
        RebaseStep::new(hashes[1].clone(), RebaseAction::Fixup),
        RebaseStep::new(hashes[2].clone(), RebaseAction::Fixup),
        RebaseStep::new(hashes[3].clone(), RebaseAction::Pick),
    ])
    .expect("plan");
    let out = integration
        .rebase(sb.root(), &base, &plan, None, None)
        .await
        .expect("rebase");
    assert!(!out.in_progress, "{}", out.message);
    assert_eq!(sb.branch().await, "feature");
    assert_eq!(sb.subjects("main..HEAD").await, ["D", "ABC combinados"]);
    for f in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        assert!(sb.file_exists(f), "falta {f}");
    }
    // Se puede deshacer: el reflog de la rama conserva la punta anterior.
    let previous = sb.sh(&["rev-parse", "feature@{1}"]).await;
    assert_eq!(previous.trim(), hashes[3]);
}

/// #367: el progreso del rebase anuncia cada paso aplicado (`rebase-step i/n <hash>`) para
/// que el wizard marque el estado de cada commit; los drop no se anuncian.
#[tokio::test]
async fn i367_el_rebase_anuncia_cada_paso_en_el_progreso() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "A", "A").await;
    sb.commit_file("b.txt", "B", "B").await;
    sb.commit_file("c.txt", "C", "C").await;
    let hashes: Vec<String> = sb
        .sh(&["rev-list", "--reverse", "main..feature"])
        .await
        .lines()
        .map(str::to_string)
        .collect();
    let plan = RebasePlan::new(vec![
        RebaseStep::new(hashes[0].clone(), RebaseAction::Pick),
        RebaseStep::new(hashes[1].clone(), RebaseAction::Drop),
        RebaseStep::new(hashes[2].clone(), RebaseAction::Fixup),
    ])
    .expect("plan");
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = lines.clone();
    let out = sb
        .integration()
        .rebase(
            sb.root(),
            "main",
            &plan,
            Some(std::sync::Arc::new(move |l| sink.lock().unwrap().push(l))),
            None,
        )
        .await
        .expect("rebase");
    assert!(!out.in_progress, "{}", out.message);
    let steps: Vec<String> = lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.starts_with("rebase-step "))
        .cloned()
        .collect();
    assert_eq!(
        steps,
        [
            format!("rebase-step 1/3 {}", hashes[0]),
            format!("rebase-step 3/3 {}", hashes[2]),
        ]
    );
}

#[tokio::test]
async fn f_06_rebase_conflicto_continuar() {
    let sb = Sandbox::new().await;
    sb.commit_file("a.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "feature", "feature").await;
    let hash = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file("a.txt", "main", "main").await;
    sb.sh(&["switch", "-q", "feature"]).await;

    let integration = sb.integration();
    let plan = plan(&[(hash.as_str(), RebaseAction::Pick)]);
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(out.in_progress);
    assert_eq!(out.operation, Some(RepoOperation::Rebase));
    assert_eq!(out.conflicted_files, ["a.txt"]);
    let status = sb.working_tree().status(sb.root()).await.expect("status");
    assert_eq!(status.operation, Some(RepoOperation::Rebase));

    write(sb.root(), "a.txt", "resuelto");
    sb.sh(&["add", "a.txt"]).await;
    let cont = integration
        .continue_operation(sb.root())
        .await
        .expect("continue");
    assert!(!cont.in_progress, "{}", cont.message);
    assert_eq!(sb.branch().await, "feature");
    assert_eq!(sb.file("a.txt").await, "resuelto");
    assert_eq!(sb.subjects("main..HEAD").await, ["feature"]);
    assert_eq!(
        sb.working_tree()
            .status(sb.root())
            .await
            .expect("status")
            .operation,
        None
    );
}

/// #415 (auditoría, hallazgo 7): si la rama se mueve mientras el rebase está parado en un
/// conflicto, al continuar no se pisa (compare-and-swap con la punta original).
#[tokio::test]
async fn audit_415_el_rebase_no_pisa_una_rama_movida_durante_el_conflicto() {
    let sb = Sandbox::new().await;
    sb.commit_file("a.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "feature", "feature").await;
    let hash = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file("a.txt", "main", "main").await;
    sb.sh(&["switch", "-q", "feature"]).await;

    let integration = sb.integration();
    let plan = plan(&[(hash.as_str(), RebaseAction::Pick)]);
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(out.in_progress);

    // Otra herramienta mueve la rama mientras tanto.
    let base = sb.sh(&["rev-parse", "main~1"]).await.trim().to_string();
    sb.sh(&["update-ref", "refs/heads/feature", &base]).await;

    write(sb.root(), "a.txt", "resuelto");
    sb.sh(&["add", "a.txt"]).await;
    let err = integration
        .continue_operation(sb.root())
        .await
        .expect_err("la rama movida no se pisa");
    assert_eq!(err.code, "rebase.branch-moved", "{}", err.message);
    assert_eq!(
        sb.sh(&["rev-parse", "feature"]).await.trim(),
        base,
        "la rama conserva el valor que le dio la otra herramienta"
    );
    // El resultado del rebase sigue accesible en HEAD.
    assert_eq!(sb.subjects("main..HEAD").await, ["feature"]);
    // El estado de Arka se limpió: no queda un rebase «colgado».
    assert_eq!(
        sb.working_tree()
            .status(sb.root())
            .await
            .expect("status")
            .operation,
        None
    );
}

#[tokio::test]
async fn f_06_rebase_conflicto_abortar_y_saltar() {
    let sb = Sandbox::new().await;
    sb.commit_file("a.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "feature", "feature").await;
    let hash = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file("a.txt", "main", "main").await;
    sb.sh(&["switch", "-q", "feature"]).await;

    let integration = sb.integration();
    let plan = plan(&[(hash.as_str(), RebaseAction::Pick)]);
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(out.in_progress);

    let aborted = integration.abort_operation(sb.root()).await.expect("abort");
    assert!(!aborted.in_progress);
    assert_eq!(sb.branch().await, "feature");
    assert_eq!(sb.file("a.txt").await, "feature");
    assert_eq!(sb.subjects("main..HEAD").await, ["feature"]);

    // Otra vez, ahora saltando el commit en conflicto.
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(out.in_progress);
    let skipped = integration.skip_operation(sb.root()).await.expect("skip");
    assert!(!skipped.in_progress, "{}", skipped.message);
    assert_eq!(sb.branch().await, "feature");
    assert_eq!(sb.subjects("main..HEAD").await, Vec::<String>::new());
}

#[tokio::test]
async fn f_06_cherry_pick_y_revert() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("x.txt", "x", "X").await;
    let hash = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.sh(&["switch", "-q", "main"]).await;

    let integration = sb.integration();
    let out = integration
        .cherry_pick(sb.root(), std::slice::from_ref(&hash), false, None, None)
        .await
        .expect("cherry-pick");
    assert!(!out.in_progress);
    assert_eq!(sb.subjects("HEAD").await[0], "X");
    assert!(sb.file_exists("x.txt"));

    let out = integration
        .revert(sb.root(), &[hash], false, None, None, None)
        .await
        .expect("revert");
    assert!(!out.in_progress);
    assert!(sb.subjects("HEAD").await[0].starts_with("Revert \"X\""));
    assert!(!sb.file_exists("x.txt"));

    // Mensaje propio y revert sin commit.
    sb.commit_file("y.txt", "y", "Y").await;
    let y = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    integration
        .revert(
            sb.root(),
            &[y],
            false,
            Some("Revierte Y a mano"),
            None,
            None,
        )
        .await
        .expect("revert con mensaje");
    assert_eq!(sb.subjects("HEAD").await[0], "Revierte Y a mano");
    assert!(!sb.file_exists("y.txt"));

    sb.commit_file("z.txt", "z", "Z").await;
    let z = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    let out = integration
        .revert(sb.root(), &[z], true, None, None, None)
        .await
        .expect("revert sin commit");
    assert!(!out.in_progress);
    assert_eq!(sb.subjects("HEAD").await[0], "Z");
    let staged = sb.sh(&["diff", "--cached", "--name-status"]).await;
    assert!(staged.contains("z.txt"), "{staged}");
}

#[tokio::test]
async fn f_06_rebase_squash_con_conflicto_funde_en_el_anterior() {
    let sb = Sandbox::new().await;
    sb.commit_file("a.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "A", "A").await;
    let a = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.commit_file("a.txt", "B", "B").await;
    let b = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.sh(&["switch", "-q", "main"]).await;
    sb.commit_file("a.txt", "main", "main").await;
    sb.sh(&["switch", "-q", "feature"]).await;

    let integration = sb.integration();
    let plan = plan(&[
        (a.as_str(), RebaseAction::Pick),
        (b.as_str(), RebaseAction::Squash),
    ]);
    let out = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert!(out.in_progress, "{}", out.message);

    // Primer conflicto: el commit A.
    write(sb.root(), "a.txt", "A resuelto");
    sb.sh(&["add", "a.txt"]).await;
    let out = integration
        .continue_operation(sb.root())
        .await
        .expect("continue A");
    assert!(out.in_progress, "{}", out.message);

    // Segundo conflicto: el squash de B sobre el árbol resuelto.
    write(sb.root(), "a.txt", "B resuelto");
    sb.sh(&["add", "a.txt"]).await;
    let out = integration
        .continue_operation(sb.root())
        .await
        .expect("continue B");
    assert!(!out.in_progress, "{}", out.message);
    assert_eq!(sb.subjects("main..HEAD").await, ["A"]);
    assert_eq!(sb.file("a.txt").await, "B resuelto");
    let message = sb.sh(&["log", "-1", "--format=%B"]).await;
    assert!(message.contains('B'), "{message}");
}

#[tokio::test]
async fn f_06_reset_soft_mixed_y_hard() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.commit_file("b.txt", "b", "b").await;
    let integration = sb.integration();

    let out = integration
        .reset(sb.root(), "HEAD~1", ResetKind::Soft, None, None)
        .await
        .expect("soft");
    assert!(!out.in_progress);
    assert_eq!(sb.sh(&["log", "--format=%s"]).await.trim(), "base");
    assert!(
        sb.sh(&["diff", "--cached", "--name-only"])
            .await
            .contains("b.txt")
    );

    integration
        .reset(sb.root(), "HEAD", ResetKind::Mixed, None, None)
        .await
        .expect("mixed");
    let status = sb.sh(&["status", "--porcelain"]).await;
    assert!(status.contains("?? b.txt"), "{status}");

    sb.sh(&["add", "b.txt"]).await;
    sb.sh(&["commit", "-q", "-m", "b otra vez"]).await;
    integration
        .reset(sb.root(), "HEAD~1", ResetKind::Hard, None, None)
        .await
        .expect("hard");
    assert!(!sb.file_exists("b.txt"), "hard descarta el archivo");
    assert_eq!(sb.sh(&["status", "--porcelain"]).await.trim(), "");
}

#[tokio::test]
async fn f_06_las_estrategias_y_tipos_serializan_para_la_ui() {
    assert_eq!(
        serde_json::to_string(&MergeStrategyDto::FfOnly).unwrap(),
        r#""ff-only""#
    );
    assert_eq!(
        serde_json::to_string(&MergeStrategyDto::NoFf).unwrap(),
        r#""no-ff""#
    );
    assert_eq!(
        serde_json::to_string(&ResetKindDto::Hard).unwrap(),
        r#""hard""#
    );
    assert_eq!(
        serde_json::to_string(&RebaseActionDto::Squash).unwrap(),
        r#""squash""#
    );
}

/// Instala un hook `commit-msg` que rechaza cualquier mensaje.
#[cfg(unix)]
fn reject_commit_messages(sb: &Sandbox) {
    use std::os::unix::fs::PermissionsExt;
    let hook = sb.dir.join(".git/hooks/commit-msg");
    std::fs::write(&hook, "#!/bin/sh\necho 'mensaje rechazado' >&2\nexit 1\n").expect("hook");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}

/// Auditoría #413: el revert con mensaje propio respeta los hooks (sin `--no-verify` implícito).
#[cfg(unix)]
#[tokio::test]
async fn audit_413_revert_con_mensaje_respeta_los_hooks() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.commit_file("y.txt", "y", "Y").await;
    let y = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    reject_commit_messages(&sb);

    let err = sb
        .integration()
        .revert(sb.root(), &[y], false, Some("Revierte Y"), None, None)
        .await
        .expect_err("el hook debe bloquear el commit");
    assert_eq!(err.code, "git.hook-failed", "{err:?}");
    assert_eq!(sb.subjects("HEAD").await[0], "Y");
}

/// Auditoría #413: el reword del rebase interactivo respeta los hooks como `git rebase -i`; el
/// fixup (amend intermedio sin mensaje nuevo) no los ejecuta, igual que el secuenciador de git.
#[cfg(unix)]
#[tokio::test]
async fn audit_413_reword_respeta_los_hooks_y_fixup_no_los_ejecuta() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "A", "A").await;
    sb.commit_file("b.txt", "B", "B").await;
    let hashes: Vec<String> = sb
        .sh(&["rev-list", "--reverse", "main..feature"])
        .await
        .lines()
        .map(str::to_string)
        .collect();
    reject_commit_messages(&sb);
    let integration = sb.integration();

    let fixup = plan(&[
        (hashes[0].as_str(), RebaseAction::Pick),
        (hashes[1].as_str(), RebaseAction::Fixup),
    ]);
    let out = integration
        .rebase(sb.root(), "main", &fixup, None, None)
        .await
        .expect("fixup sin hooks");
    assert!(!out.in_progress, "{}", out.message);
    assert_eq!(sb.subjects("main..HEAD").await, ["A"]);

    let head = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    let reword = RebasePlan::new(vec![RebaseStep::reword(head, "A reworded")]).expect("plan");
    let err = integration
        .rebase(sb.root(), "main", &reword, None, None)
        .await
        .expect_err("el hook debe bloquear el reword");
    assert_eq!(err.code, "git.hook-failed", "{err:?}");
}

// ─────────────── Matriz del rebase interactivo ───────────────
//
// {pick, reword, squash, fixup} × {conflicto, vacío, merge, hook que falla} × {continuar, saltar,
// abortar}. `feature` = A (a.txt), B (choca con main) y C (c.txt): el paso con la acción es B.

const ACTIONS: [RebaseAction; 4] = [
    RebaseAction::Pick,
    RebaseAction::Reword,
    RebaseAction::Squash,
    RebaseAction::Fixup,
];

struct Matrix {
    sb: Sandbox,
    tip: String,
    hashes: Vec<String>,
}

impl Matrix {
    /// `main_x` es el contenido de `x.txt` en `main`; B lo cambia de «base» a «feature».
    async fn new(main_x: &str) -> Self {
        let sb = Sandbox::new().await;
        sb.commit_file("x.txt", "base\n", "base").await;
        sb.sh(&["switch", "-q", "-c", "feature"]).await;
        sb.commit_file("a.txt", "a\n", "A").await;
        sb.commit_file("x.txt", "feature\n", "B").await;
        sb.commit_file("c.txt", "c\n", "C").await;
        sb.sh(&["switch", "-q", "main"]).await;
        sb.commit_file("x.txt", main_x, "main").await;
        sb.sh(&["switch", "-q", "feature"]).await;
        let hashes: Vec<String> = sb
            .sh(&["rev-list", "--reverse", "main..feature"])
            .await
            .lines()
            .map(str::to_string)
            .collect();
        let tip = hashes[2].clone();
        Self { sb, tip, hashes }
    }

    fn plan(&self, action: RebaseAction) -> RebasePlan {
        let b = match action {
            RebaseAction::Reword => RebaseStep::reword(self.hashes[1].as_str(), "B nuevo"),
            other => RebaseStep::new(self.hashes[1].as_str(), other),
        };
        RebasePlan::new(vec![
            RebaseStep::new(self.hashes[0].as_str(), RebaseAction::Pick),
            b,
            RebaseStep::new(self.hashes[2].as_str(), RebaseAction::Pick),
        ])
        .expect("plan")
    }

    async fn rebase(&self, action: RebaseAction) -> AppResult<OperationOutcome> {
        self.sb
            .integration()
            .rebase(self.sb.root(), "main", &self.plan(action), None, None)
            .await
    }

    async fn resolve(&self, content: &str) {
        write(self.sb.root(), "x.txt", content);
        self.sb.sh(&["add", "--", "x.txt"]).await;
    }

    /// El rebase terminó: rama activa, árbol limpio, sin operación, y C sigue estando.
    async fn assert_finished(&self, subjects: &[&str], context: &str) {
        let sb = &self.sb;
        assert_eq!(sb.branch().await, "feature", "{context}");
        assert_eq!(sb.subjects("main..HEAD").await, subjects, "{context}");
        assert_eq!(sb.sh(&["status", "--porcelain"]).await, "", "{context}");
        assert_eq!(sb.sh(&["show", "HEAD:a.txt"]).await, "a\n", "{context}");
        assert_eq!(sb.sh(&["show", "HEAD:c.txt"]).await, "c\n", "{context}");
        let status = sb.working_tree().status(sb.root()).await.expect("status");
        assert_eq!(status.operation, None, "{context}");
    }

    async fn assert_aborted(&self, context: &str) {
        let sb = &self.sb;
        sb.integration()
            .abort_operation(sb.root())
            .await
            .unwrap_or_else(|e| panic!("{context}: abortar: {e}"));
        let head = sb.sh(&["rev-parse", "HEAD"]).await;
        assert_eq!(head.trim(), self.tip, "{context}");
        self.assert_finished(&["C", "B", "A"], context).await;
    }
}

#[tokio::test]
async fn f_06_matriz_rebase_conflicto_continuar() {
    for action in ACTIONS {
        let context = format!("{action:?}");
        let m = Matrix::new("main\n").await;
        let out = m.rebase(action).await.expect("rebase");
        assert_eq!(out.conflicted_files, ["x.txt"], "{context}");

        // Continuar sin resolver no avanza ni pierde nada.
        let again = m.sb.integration().continue_operation(m.sb.root()).await;
        assert_eq!(
            again.expect("sigue").conflicted_files,
            ["x.txt"],
            "{context}"
        );

        m.resolve("resuelto\n").await;
        let out =
            m.sb.integration()
                .continue_operation(m.sb.root())
                .await
                .unwrap_or_else(|e| panic!("{context}: {e}"));
        assert!(!out.in_progress, "{context}: {}", out.message);
        let subjects: &[&str] = match action {
            RebaseAction::Pick => &["C", "B", "A"],
            RebaseAction::Reword => &["C", "B nuevo", "A"],
            _ => &["C", "A"],
        };
        m.assert_finished(subjects, &context).await;
        assert_eq!(m.sb.file("x.txt").await, "resuelto\n", "{context}");
    }
}

#[tokio::test]
async fn f_06_matriz_rebase_conflicto_saltar_solo_omite_ese_commit() {
    for action in ACTIONS {
        let context = format!("{action:?}");
        let m = Matrix::new("main\n").await;
        assert!(m.rebase(action).await.expect("rebase").in_progress);
        let out =
            m.sb.integration()
                .skip_operation(m.sb.root())
                .await
                .unwrap_or_else(|e| panic!("{context}: {e}"));
        assert!(!out.in_progress, "{context}: {}", out.message);
        m.assert_finished(&["C", "A"], &context).await;
        assert_eq!(m.sb.file("x.txt").await, "main\n", "{context}");
    }
}

#[tokio::test]
async fn f_06_matriz_rebase_conflicto_abortar_restaura_la_rama() {
    for action in ACTIONS {
        for resolved in [false, true] {
            let context = format!("{action:?}, resuelto: {resolved}");
            let m = Matrix::new("main\n").await;
            assert!(m.rebase(action).await.expect("rebase").in_progress);
            if resolved {
                m.resolve("resuelto\n").await;
            }
            m.assert_aborted(&context).await;
        }
    }
}

/// `main` ya trae el cambio de B: queda vacío y se omite, sin parar ni renombrar a A.
#[tokio::test]
async fn f_06_matriz_rebase_omite_los_commits_que_ya_estan_en_la_base() {
    for action in ACTIONS {
        let context = format!("{action:?}");
        let m = Matrix::new("feature\n").await;
        let out = m
            .rebase(action)
            .await
            .unwrap_or_else(|e| panic!("{context}: {e}"));
        assert!(!out.in_progress, "{context}: {}", out.message);
        m.assert_finished(&["C", "A"], &context).await;
    }
}

/// Resolver el conflicto dejándolo como la base también vacía el commit.
#[tokio::test]
async fn f_06_matriz_rebase_resolver_sin_cambios_omite_el_commit() {
    for action in ACTIONS {
        let context = format!("{action:?}");
        let m = Matrix::new("main\n").await;
        assert!(m.rebase(action).await.expect("rebase").in_progress);
        m.resolve("main\n").await;
        let out =
            m.sb.integration()
                .continue_operation(m.sb.root())
                .await
                .unwrap_or_else(|e| panic!("{context}: {e}"));
        assert!(!out.in_progress, "{context}: {}", out.message);
        m.assert_finished(&["C", "A"], &context).await;
    }
}

/// Un commit vacío a propósito se conserva, también si se le cambia el mensaje.
#[tokio::test]
async fn f_06_rebase_conserva_los_commits_vacios_a_proposito() {
    let sb = Sandbox::new().await;
    sb.commit_file("x.txt", "base\n", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.sh(&["commit", "-q", "--allow-empty", "-m", "vacio"])
        .await;
    let hash = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    let plan = RebasePlan::new(vec![RebaseStep::reword(hash, "vacio nuevo")]).expect("plan");
    sb.integration()
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect("rebase");
    assert_eq!(sb.subjects("main..HEAD").await, ["vacio nuevo"]);
}

/// Si el primer commit del grupo se omite, el fixup no puede fundirse en un commit de la base.
#[tokio::test]
async fn f_06_rebase_un_fixup_sin_su_commit_anterior_no_reescribe_la_base() {
    for action in [RebaseAction::Squash, RebaseAction::Fixup] {
        let context = format!("{action:?}");
        let m = Matrix::new("feature\n").await;
        let main = m.sb.sh(&["rev-parse", "main"]).await;
        let plan = plan(&[
            (m.hashes[1].as_str(), RebaseAction::Pick),
            (m.hashes[0].as_str(), action),
            (m.hashes[2].as_str(), action),
        ]);
        let out =
            m.sb.integration()
                .rebase(m.sb.root(), "main", &plan, None, None)
                .await
                .unwrap_or_else(|e| panic!("{context}: {e}"));
        assert!(!out.in_progress, "{context}");
        m.assert_finished(&["A"], &context).await;
        assert_eq!(m.sb.sh(&["rev-parse", "HEAD^"]).await, main, "{context}");
    }
}

#[tokio::test]
async fn f_06_matriz_rebase_rechaza_los_merges_antes_de_empezar() {
    for action in ACTIONS {
        let context = format!("{action:?}");
        let sb = Sandbox::new().await;
        sb.commit_file("x.txt", "base\n", "base").await;
        sb.sh(&["branch", "otra"]).await;
        sb.sh(&["switch", "-q", "-c", "feature"]).await;
        sb.commit_file("a.txt", "a\n", "A").await;
        sb.sh(&["switch", "-q", "otra"]).await;
        sb.commit_file("o.txt", "o\n", "O").await;
        sb.sh(&["switch", "-q", "feature"]).await;
        sb.sh(&["merge", "-q", "--no-ff", "-m", "M", "otra"]).await;
        let merge = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
        let a = sb.sh(&["rev-parse", "HEAD^1"]).await.trim().to_string();

        // La previsualización aplana la historia como `git rebase`: sin merges.
        let preview = sb
            .integration()
            .rebase_preview(sb.root(), "main")
            .await
            .expect("preview");
        let mut summaries: Vec<_> = preview.iter().map(|c| c.summary.as_str()).collect();
        summaries.sort_unstable();
        assert_eq!(summaries, ["A", "O"], "{context}");

        let step = match action {
            RebaseAction::Reword => RebaseStep::reword(merge.as_str(), "M nuevo"),
            other => RebaseStep::new(merge.as_str(), other),
        };
        let plan =
            RebasePlan::new(vec![RebaseStep::new(a, RebaseAction::Pick), step]).expect("plan");
        let err = sb
            .integration()
            .rebase(sb.root(), "main", &plan, None, None)
            .await
            .expect_err("merge");
        assert_eq!(err.code, "rebase.merge-commit", "{context}");
        assert_eq!(sb.branch().await, "feature", "{context}");
        assert_eq!(
            sb.sh(&["rev-parse", "HEAD"]).await.trim(),
            merge,
            "{context}"
        );
        let status = sb.working_tree().status(sb.root()).await.expect("status");
        assert_eq!(status.operation, None, "{context}");
    }
}

/// `git commit` identifica el hook; `cherry-pick --continue` solo da su salida.
#[cfg(unix)]
fn is_hook_error(err: &DomainError) -> bool {
    err.code == "git.hook-failed" || err.message.contains("mensaje rechazado")
}

/// Un hook que rechaza el mensaje: se ve su error, y corregido el hook se puede continuar.
#[cfg(unix)]
#[tokio::test]
async fn f_06_matriz_rebase_hook_que_falla() {
    for action in ACTIONS {
        for next in ["continuar", "saltar", "abortar"] {
            let context = format!("{action:?}, {next}");
            // Pick y fixup solo pasan por los hooks al continuar tras un conflicto.
            let m = Matrix::new("base\n\n").await;
            reject_commit_messages(&m.sb);
            let hook = m.sb.dir.join(".git/hooks/commit-msg");
            let result = m.rebase(action).await;
            let in_progress = match &result {
                Ok(out) => out.in_progress,
                Err(_) => true,
            };
            assert!(in_progress, "{context}");
            if result.is_ok() {
                m.resolve("feature\n").await;
                let retry = m.sb.integration().continue_operation(m.sb.root()).await;
                if action == RebaseAction::Fixup {
                    // El fixup conserva un mensaje ya validado: no ejecuta hooks.
                    retry.expect("fixup");
                    m.assert_finished(&["C", "A"], &context).await;
                    continue;
                }
                let err = retry.expect_err("el hook bloquea el commit");
                assert!(is_hook_error(&err), "{context}: {err:?}");
            }
            match next {
                "abortar" => {
                    std::fs::remove_file(&hook).expect("hook");
                    m.assert_aborted(&context).await;
                }
                "saltar" => {
                    std::fs::remove_file(&hook).expect("hook");
                    m.sb.integration()
                        .skip_operation(m.sb.root())
                        .await
                        .unwrap_or_else(|e| panic!("{context}: {e}"));
                    // Como `git rebase --skip`: si el commit ya estaba hecho, conserva su mensaje.
                    let subjects = m.sb.subjects("main..HEAD").await;
                    if action == RebaseAction::Reword && subjects.len() == 3 {
                        m.assert_finished(&["C", "B", "A"], &context).await;
                    } else {
                        m.assert_finished(&["C", "A"], &context).await;
                    }
                }
                _ => {
                    // Reintentar con el hook puesto vuelve a mostrar su error, no «en curso».
                    let err =
                        m.sb.integration()
                            .continue_operation(m.sb.root())
                            .await
                            .expect_err("sigue bloqueado");
                    assert!(is_hook_error(&err), "{context}: {err:?}");
                    std::fs::remove_file(&hook).expect("hook");
                    m.sb.integration()
                        .continue_operation(m.sb.root())
                        .await
                        .unwrap_or_else(|e| panic!("{context}: {e}"));
                    let subjects: &[&str] = match action {
                        RebaseAction::Pick => &["C", "B", "A"],
                        RebaseAction::Reword => &["C", "B nuevo", "A"],
                        _ => &["C", "A"],
                    };
                    m.assert_finished(subjects, &context).await;
                }
            }
        }
    }
}

/// Un reword sin conflicto cuyo hook falla: el commit ya está aplicado y solo falta el mensaje.
#[cfg(unix)]
#[tokio::test]
async fn f_06_rebase_reword_con_hook_que_falla_se_puede_reintentar() {
    let sb = Sandbox::new().await;
    sb.commit_file("base.txt", "base", "base").await;
    sb.sh(&["switch", "-q", "-c", "feature"]).await;
    sb.commit_file("a.txt", "A", "A").await;
    let a = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    sb.commit_file("b.txt", "B", "B").await;
    let b = sb.sh(&["rev-parse", "HEAD"]).await.trim().to_string();
    reject_commit_messages(&sb);
    let plan = RebasePlan::new(vec![
        RebaseStep::reword(a, "A nuevo"),
        RebaseStep::new(b, RebaseAction::Pick),
    ])
    .expect("plan");
    let integration = sb.integration();
    let err = integration
        .rebase(sb.root(), "main", &plan, None, None)
        .await
        .expect_err("hook");
    assert_eq!(err.code, "git.hook-failed");
    let err = integration
        .continue_operation(sb.root())
        .await
        .expect_err("sigue bloqueado");
    assert_eq!(err.code, "git.hook-failed");

    std::fs::remove_file(sb.dir.join(".git/hooks/commit-msg")).expect("hook");
    let out = integration
        .continue_operation(sb.root())
        .await
        .expect("continuar");
    assert!(!out.in_progress, "{}", out.message);
    assert_eq!(sb.subjects("main..HEAD").await, ["B", "A nuevo"]);
}
