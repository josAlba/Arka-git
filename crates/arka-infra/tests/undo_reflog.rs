//! F-25: reflog, diario de operaciones y «Deshacer» sobre git real en carpetas temporales.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{
    Commit, DeleteBranch, ExpireReflog, RecoverState, ReflogActionDto, Reset, ResetKindDto,
    RestoreRef, UndoActionDto, UndoLastOperation, UndoWarningDto, VcLostCommits, VcRecoverPreview,
    VcRefDiff, VcReflog, VcReflogExpiry, VcResetPreview, VcUndoPreview,
};
use arka_core::shared::{Ctx, FixedClock, Handler, InMemoryDocumentStore};
use arka_core::version_control::application::ports::RefGateway;
use arka_core::version_control::application::{
    CommitHandler, DeleteBranchHandler, ExpireReflogHandler, JournaledHandler,
    LostCommitsQueryHandler, RecoverPreviewQueryHandler, RecoverStateHandler, RefDiffQueryHandler,
    ReflogExpiryQueryHandler, ReflogQueryHandler, ResetHandler, ResetPreviewQueryHandler,
    RestoreRefHandler, UndoLastOperationHandler, UndoPreviewHandler,
};
use arka_core::version_control::domain::OperationJournal;
use arka_infra::{
    GitBranches, GitHistoryReader, GitIntegration, GitRefCompare, GitRefs, GitRunner,
    GitWorkingTree,
};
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
            .prefix("arka-undo-")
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
            git,
        };
        sb.sh(&["init", "-q", "-b", "main"]).await;
        sb.commit_file("a.txt", "uno\n", "inicial").await;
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

    async fn commit_file(&self, file: &str, content: &str, message: &str) {
        std::fs::write(self.dir.join(file), content).expect("write");
        self.sh(&["add", "--", file]).await;
        self.sh(&["commit", "-q", "-m", message]).await;
    }

    async fn head(&self) -> String {
        self.sh(&["rev-parse", "HEAD"]).await
    }
}

fn journal() -> Arc<InMemoryDocumentStore<OperationJournal>> {
    Arc::new(InMemoryDocumentStore::new(OperationJournal::default()))
}

fn clock() -> Arc<FixedClock> {
    Arc::new(FixedClock::at("2026-12-08T10:00:00Z"))
}

#[tokio::test]
async fn f_25_el_reflog_real_se_lista_con_acciones() {
    let sb = Sandbox::new().await;
    sb.sh(&["checkout", "-q", "-b", "dev"]).await;
    sb.commit_file("b.txt", "b\n", "feat: b").await;
    sb.sh(&["checkout", "-q", "main"]).await;
    let refs = Arc::new(GitRefs::new(sb.git.clone()));
    let out = ReflogQueryHandler::new(refs)
        .handle(
            VcReflog {
                repo: sb.root(),
                reference: None,
                limit: Some(10),
            },
            &Ctx::default(),
        )
        .await
        .expect("reflog");
    let actions: Vec<_> = out.iter().map(|e| e.action).collect();
    assert_eq!(
        actions,
        vec![
            ReflogActionDto::Checkout,
            ReflogActionDto::Commit,
            ReflogActionDto::Checkout,
            ReflogActionDto::Commit
        ]
    );
    assert_eq!(out[0].selector, "HEAD@{0}");
    assert_eq!(out[1].message, "feat: b");
    assert!(out[0].date.starts_with("20"), "{}", out[0].date);
}

#[tokio::test]
async fn f_25_deshacer_un_commit_hecho_desde_arka_devuelve_los_cambios_al_indice() {
    let sb = Sandbox::new().await;
    let before = sb.head().await;
    let refs = Arc::new(GitRefs::new(sb.git.clone()));
    let wt = Arc::new(GitWorkingTree::new(sb.git.clone()));
    let store = journal();
    std::fs::write(sb.dir.join("a.txt"), "uno\ndos\n").unwrap();
    sb.sh(&["add", "a.txt"]).await;
    JournaledHandler::new(
        CommitHandler::new(wt.clone()),
        refs.clone(),
        store.clone(),
        clock(),
    )
    .handle(
        Commit {
            repo: sb.root(),
            summary: "feat: dos".into(),
            body: String::new(),
            amend: false,
            no_verify: false,
        },
        &Ctx::default(),
    )
    .await
    .expect("commit");
    assert_ne!(sb.head().await, before);

    let plan = UndoPreviewHandler::new(refs.clone(), wt.clone(), store.clone())
        .handle(VcUndoPreview { repo: sb.root() }, &Ctx::default())
        .await
        .expect("preview");
    assert_eq!(plan.action, Some(UndoActionDto::ResetSoft));
    let id = plan.entry.expect("entrada").id;

    UndoLastOperationHandler::new(
        refs.clone(),
        wt.clone(),
        Arc::new(GitBranches::new(sb.git.clone())),
        store.clone(),
    )
    .handle(
        UndoLastOperation {
            repo: sb.root(),
            entry_id: id,
        },
        &Ctx::default(),
    )
    .await
    .expect("undo");
    assert_eq!(sb.head().await, before);
    // `--soft`: el cambio sigue preparado.
    assert_eq!(sb.sh(&["diff", "--cached", "--name-only"]).await, "a.txt");
}

#[tokio::test]
async fn f_25_deshacer_un_borrado_de_rama_la_recrea_en_su_ultimo_hash() {
    let sb = Sandbox::new().await;
    sb.sh(&["checkout", "-q", "-b", "feature/x"]).await;
    sb.commit_file("x.txt", "x\n", "feat: x").await;
    let tip = sb.head().await;
    sb.sh(&["checkout", "-q", "main"]).await;
    let refs = Arc::new(GitRefs::new(sb.git.clone()));
    let wt = Arc::new(GitWorkingTree::new(sb.git.clone()));
    let branches = Arc::new(GitBranches::new(sb.git.clone()));
    let store = journal();
    JournaledHandler::new(
        DeleteBranchHandler::new(branches.clone()),
        refs.clone(),
        store.clone(),
        clock(),
    )
    .handle(
        DeleteBranch {
            repo: sb.root(),
            name: "feature/x".into(),
            force: true,
        },
        &Ctx::default(),
    )
    .await
    .expect("delete");
    assert_eq!(
        refs.snapshot(&sb.root(), Some("feature/x"))
            .await
            .unwrap()
            .tracked,
        None
    );

    let plan = UndoPreviewHandler::new(refs.clone(), wt.clone(), store.clone())
        .handle(VcUndoPreview { repo: sb.root() }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(plan.action, Some(UndoActionDto::RecreateBranch));
    UndoLastOperationHandler::new(refs.clone(), wt, branches, store)
        .handle(
            UndoLastOperation {
                repo: sb.root(),
                entry_id: plan.entry.unwrap().id,
            },
            &Ctx::default(),
        )
        .await
        .expect("undo");
    assert_eq!(
        refs.snapshot(&sb.root(), Some("feature/x"))
            .await
            .unwrap()
            .tracked
            .as_deref(),
        Some(tip.as_str())
    );
}

#[tokio::test]
async fn f_25_restaurar_head_con_keep_conserva_cambios_locales_y_avisa_al_deshacer() {
    let sb = Sandbox::new().await;
    let first = sb.head().await;
    sb.commit_file("b.txt", "b\n", "feat: b").await;
    let second = sb.head().await;
    let refs = Arc::new(GitRefs::new(sb.git.clone()));
    let wt = Arc::new(GitWorkingTree::new(sb.git.clone()));
    let store = journal();
    // Cambio local en un archivo que no difiere entre ambos commits: `--keep` lo conserva.
    std::fs::write(sb.dir.join("a.txt"), "uno\nlocal\n").unwrap();
    JournaledHandler::new(
        RestoreRefHandler::new(refs.clone(), wt.clone()),
        refs.clone(),
        store.clone(),
        clock(),
    )
    .handle(
        RestoreRef {
            repo: sb.root(),
            target: first.clone(),
            branch: None,
        },
        &Ctx::default(),
    )
    .await
    .expect("restore");
    assert_eq!(sb.head().await, first);
    assert_eq!(
        std::fs::read_to_string(sb.dir.join("a.txt")).unwrap(),
        "uno\nlocal\n"
    );

    let plan = UndoPreviewHandler::new(refs.clone(), wt.clone(), store.clone())
        .handle(VcUndoPreview { repo: sb.root() }, &Ctx::default())
        .await
        .unwrap();
    assert_eq!(plan.action, Some(UndoActionDto::ResetKeep));
    assert_eq!(plan.warnings, vec![UndoWarningDto::DirtyTree]);
    UndoLastOperationHandler::new(refs, wt, Arc::new(GitBranches::new(sb.git.clone())), store)
        .handle(
            UndoLastOperation {
                repo: sb.root(),
                entry_id: plan.entry.unwrap().id,
            },
            &Ctx::default(),
        )
        .await
        .expect("undo");
    assert_eq!(sb.head().await, second);
    assert_eq!(
        std::fs::read_to_string(sb.dir.join("a.txt")).unwrap(),
        "uno\nlocal\n"
    );
}

#[tokio::test]
async fn f_25_restaurar_otra_rama_la_mueve_sin_tocar_head() {
    let sb = Sandbox::new().await;
    let first = sb.head().await;
    sb.sh(&["branch", "dev"]).await;
    sb.commit_file("b.txt", "b\n", "feat: b").await;
    sb.sh(&["branch", "-f", "dev", "HEAD"]).await;
    let head = sb.head().await;
    let refs = Arc::new(GitRefs::new(sb.git.clone()));
    RestoreRefHandler::new(refs.clone(), Arc::new(GitWorkingTree::new(sb.git.clone())))
        .handle(
            RestoreRef {
                repo: sb.root(),
                target: first.clone(),
                branch: Some("dev".into()),
            },
            &Ctx::default(),
        )
        .await
        .expect("restore dev");
    assert_eq!(sb.head().await, head);
    assert_eq!(sb.sh(&["rev-parse", "dev"]).await, first);
}

/// F-25.3–F-25.5: diff de una entrada, commit perdido recuperable y limpieza del reflog.
#[tokio::test]
async fn f_25_diff_perdidos_y_limpieza_del_reflog_real() {
    let sb = Sandbox::new().await;
    let first = sb.head().await;
    sb.commit_file("b.txt", "perdido\n", "wip: se perderá")
        .await;
    let lost = sb.head().await;
    sb.sh(&["reset", "-q", "--hard", &first]).await;
    let refs = Arc::new(GitRefs::new(sb.git.clone()));

    // Diff entre HEAD y la entrada anterior al reset: añade b.txt.
    let diff = RefDiffQueryHandler::new(refs.clone())
        .handle(
            VcRefDiff {
                repo: sb.root(),
                target: "HEAD@{1}".into(),
                own_changes: false,
            },
            &Ctx::default(),
        )
        .await
        .expect("diff");
    assert!(diff.patch.contains("+++ b/b.txt"), "{}", diff.patch);
    assert!(diff.patch.contains("+perdido"));

    // El commit solo lo sostiene el reflog: fsck --no-reflogs lo da por perdido.
    let found = LostCommitsQueryHandler::new(refs.clone())
        .handle(VcLostCommits { repo: sb.root() }, &Ctx::default())
        .await
        .expect("lost");
    let item = found.iter().find(|c| c.hash == lost).expect("perdido");
    assert_eq!(item.summary, "wip: se perderá");
    assert_eq!(item.author_name, "Test");
    let own = RefDiffQueryHandler::new(refs.clone())
        .handle(
            VcRefDiff {
                repo: sb.root(),
                target: lost.clone(),
                own_changes: true,
            },
            &Ctx::default(),
        )
        .await
        .expect("show");
    assert!(own.patch.contains("+perdido"));

    // Recuperarlo creando una rama lo hace alcanzable de nuevo.
    sb.sh(&["branch", "rescate", &lost]).await;
    let after = LostCommitsQueryHandler::new(refs.clone())
        .handle(VcLostCommits { repo: sb.root() }, &Ctx::default())
        .await
        .expect("lost again");
    assert!(after.iter().all(|c| c.hash != lost));

    // Limpieza: sin confirmación no toca nada; con ella vacía el reflog.
    let expire = ExpireReflogHandler::new(refs.clone());
    let name = sb.dir.file_name().unwrap().to_string_lossy().into_owned();
    let e = expire
        .handle(
            ExpireReflog {
                repo: sb.root(),
                days: 0,
                confirm: "otro".into(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "reflog.confirm-mismatch");
    assert!(
        !refs
            .reflog(&sb.root(), "HEAD", 10)
            .await
            .unwrap()
            .is_empty()
    );
    expire
        .handle(
            ExpireReflog {
                repo: sb.root(),
                days: 0,
                confirm: name,
            },
            &Ctx::default(),
        )
        .await
        .expect("expire");
    assert!(
        refs.reflog(&sb.root(), "HEAD", 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn f_25_7_lee_la_caducidad_configurada_o_la_de_git() {
    let sb = Sandbox::new().await;
    let refs = Arc::new(GitRefs::new(sb.git.clone()));
    let h = ReflogExpiryQueryHandler::new(refs);
    let policy = h
        .handle(VcReflogExpiry { repo: sb.root() }, &Ctx::default())
        .await
        .expect("expiry");
    assert!(policy.reachable.is_default);
    assert_eq!(policy.reachable.days, Some(90));
    assert_eq!(policy.unreachable.days, Some(30));

    sb.sh(&["config", "gc.reflogExpire", "2.weeks"]).await;
    sb.sh(&["config", "gc.reflogExpireUnreachable", "never"])
        .await;
    let policy = h
        .handle(VcReflogExpiry { repo: sb.root() }, &Ctx::default())
        .await
        .expect("expiry");
    assert_eq!(policy.reachable.value, "2.weeks");
    assert_eq!(policy.reachable.days, Some(14));
    assert!(policy.unreachable.never);
}

#[tokio::test]
async fn f_25_8_recuperar_estado_con_rama_de_seguridad_sobre_git_real() {
    let sb = Sandbox::new().await;
    let base = sb.head().await;
    sb.commit_file("b.txt", "dos\n", "feat: b").await;
    sb.commit_file("a.txt", "uno\ncambio\n", "feat: a").await;
    let tip = sb.head().await;
    std::fs::write(sb.dir.join("a.txt"), "uno\ncambio\nsucio\n").unwrap();

    let compare = Arc::new(GitRefCompare::new(sb.git.clone()));
    let wt = Arc::new(GitWorkingTree::new(sb.git.clone()));
    let branches = Arc::new(GitBranches::new(sb.git.clone()));
    let preview = RecoverPreviewQueryHandler::new(
        compare,
        wt.clone(),
        branches.clone(),
        Arc::new(FixedClock::at("2026-12-09T15:30:00Z")),
    )
    .handle(
        VcRecoverPreview {
            repo: sb.root(),
            target: "HEAD~2".into(),
        },
        &Ctx::default(),
    )
    .await
    .expect("preview");
    assert_eq!(preview.target, base);
    assert_eq!(preview.head, tip);
    assert_eq!(
        preview
            .leaving
            .iter()
            .map(|c| c.summary.as_str())
            .collect::<Vec<_>>(),
        vec!["feat: a", "feat: b"]
    );
    assert!(preview.returning.is_empty());
    let mut files: Vec<_> = preview.files.iter().map(|f| f.path.as_str()).collect();
    files.sort_unstable();
    assert_eq!(files, vec!["a.txt", "b.txt"]);
    assert_eq!(preview.dirty, vec!["a.txt"]);
    assert_eq!(preview.suggested_backup, "backup/main-20261209-1530");

    // Soft: HEAD vuelve atrás, la rama de seguridad conserva los commits y nada se pierde.
    let integration = Arc::new(GitIntegration::new(sb.git.clone()));
    RecoverStateHandler::new(integration, wt, branches)
        .handle(
            RecoverState {
                repo: sb.root(),
                target: base.clone(),
                kind: ResetKindDto::Soft,
                backup_branch: Some(preview.suggested_backup.clone()),
            },
            &Ctx::default(),
        )
        .await
        .expect("recover");
    assert_eq!(sb.head().await, base);
    assert_eq!(
        sb.sh(&["rev-parse", "backup/main-20261209-1530"]).await,
        tip
    );
    let content = std::fs::read_to_string(sb.dir.join("a.txt")).unwrap();
    assert!(
        content.contains("sucio"),
        "soft conserva el árbol de trabajo"
    );
}

#[tokio::test]
async fn f_06_279_vista_previa_del_reset_sobre_git_real() {
    let sb = Sandbox::new().await;
    let base = sb.head().await;
    sb.commit_file("b.txt", "dos\n", "feat: b").await;
    std::fs::write(sb.dir.join("a.txt"), "uno\nsucio\n").unwrap();

    let preview = ResetPreviewQueryHandler::new(
        Arc::new(GitRefCompare::new(sb.git.clone())),
        Arc::new(GitHistoryReader::new(sb.git.clone())),
        Arc::new(GitWorkingTree::new(sb.git.clone())),
    )
    .handle(
        VcResetPreview {
            repo: sb.root(),
            target: "HEAD~1".into(),
        },
        &Ctx::default(),
    )
    .await
    .expect("preview");
    assert_eq!(preview.target, base);
    assert_eq!(preview.short_target, &base[..7]);
    assert_eq!(preview.target_summary, "inicial");
    assert_eq!(
        preview
            .leaving
            .iter()
            .map(|c| c.summary.as_str())
            .collect::<Vec<_>>(),
        vec!["feat: b"]
    );
    assert_eq!(preview.uncommitted, vec!["a.txt"]);
}

/// Deshacer un reset vuelve al punto de partida sin perder los cambios locales, sea del tipo que sea.
#[tokio::test]
async fn f_25_2_deshacer_un_reset_soft_mixed_o_hard_restaura_el_estado() {
    for (kind, flag) in [
        (ResetKindDto::Soft, "--soft"),
        (ResetKindDto::Mixed, "--mixed"),
        (ResetKindDto::Hard, "--keep"),
    ] {
        let sb = Sandbox::new().await;
        sb.commit_file("a.txt", "uno\ndos\n", "dos").await;
        let before = sb.head().await;
        let hard = kind == ResetKindDto::Hard;
        if !hard {
            std::fs::write(sb.dir.join("a.txt"), "uno\ndos\nlocal\n").unwrap();
        }
        let refs = Arc::new(GitRefs::new(sb.git.clone()));
        let wt = Arc::new(GitWorkingTree::new(sb.git.clone()));
        let store = journal();
        JournaledHandler::new(
            ResetHandler::new(Arc::new(GitIntegration::new(sb.git.clone())), wt.clone()),
            refs.clone(),
            store.clone(),
            clock(),
        )
        .handle(
            Reset {
                repo: sb.root(),
                target: "HEAD~1".into(),
                kind,
                expected_head: None,
            },
            &Ctx::default(),
        )
        .await
        .expect("reset");
        assert_ne!(sb.head().await, before);

        let plan = UndoPreviewHandler::new(refs.clone(), wt.clone(), store.clone())
            .handle(VcUndoPreview { repo: sb.root() }, &Ctx::default())
            .await
            .expect("preview");
        assert!(plan.command.unwrap().contains(flag), "{flag}");
        UndoLastOperationHandler::new(refs, wt, Arc::new(GitBranches::new(sb.git.clone())), store)
            .handle(
                UndoLastOperation {
                    repo: sb.root(),
                    entry_id: plan.entry.expect("entrada").id,
                },
                &Ctx::default(),
            )
            .await
            .unwrap_or_else(|e| panic!("{flag}: {e}"));
        assert_eq!(sb.head().await, before, "{flag}");
        assert_eq!(sb.sh(&["diff", "--cached"]).await, "", "{flag}");
        let content = std::fs::read_to_string(sb.dir.join("a.txt")).unwrap();
        let expected = if hard {
            "uno\ndos\n"
        } else {
            "uno\ndos\nlocal\n"
        };
        assert_eq!(content, expected, "{flag}");
    }
}
