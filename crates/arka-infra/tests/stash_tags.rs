//! F-09/F-10: integración real de stash y tags sobre git en carpetas temporales.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arka_contract::{Stash, StashPop};
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::ports::{
    StashGateway, TagGateway, WorkingTreeGateway,
};
use arka_core::version_control::application::{StashHandler, StashPopHandler};
use arka_core::version_control::domain::TagName;
use arka_infra::{GitRunner, GitStashes, GitTags, GitWorkingTree};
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
    fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-stash-tags-")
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
        Self {
            _tmp: tmp,
            dir: dir_path,
            git,
        }
    }

    fn root(&self) -> &str {
        self.dir.to_str().expect("utf8")
    }

    fn path(&self, child: &str) -> String {
        self.dir.join(child).to_string_lossy().into_owned()
    }

    async fn sh(&self, cwd: &str, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(cwd, &args).await {
            Ok(out) => out,
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    async fn init(&self, cwd: &str) {
        self.sh(cwd, &["init", "-q", "-b", "main"]).await;
        self.sh(cwd, &["config", "user.name", "Test"]).await;
        self.sh(cwd, &["config", "user.email", "t@x.com"]).await;
    }

    async fn commit_file(&self, file: &str, content: &str, message: &str) {
        write(self.root(), file, content);
        self.sh(self.root(), &["add", "--", file]).await;
        self.sh(self.root(), &["commit", "-q", "-m", message]).await;
    }
}

fn write(dir: &str, file: &str, content: &str) {
    std::fs::write(Path::new(dir).join(file), content).expect("write");
}

fn read(dir: &str, file: &str) -> String {
    std::fs::read_to_string(Path::new(dir).join(file)).expect("read")
}

#[tokio::test]
async fn f_09_crear_listar_diff_aplicar_pop_y_drop() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let wt = GitWorkingTree::new(sb.git.clone());
    let stashes = GitStashes::new(sb.git.clone());

    let head = sb.sh(repo, &["rev-parse", "HEAD"]).await.trim().to_string();
    write(repo, "a.txt", "uno\ndos\n");
    write(repo, "nuevo.txt", "sin seguimiento\n");
    wt.stash(repo, Some("wip"), true).await.expect("stash");
    assert_eq!(read(repo, "a.txt"), "uno\n");
    assert!(!Path::new(repo).join("nuevo.txt").exists());

    let list = stashes.list(repo).await.expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].index, 0);
    assert_eq!(list[0].message, "wip");
    assert_eq!(list[0].branch.as_deref(), Some("main"));
    assert!(!list[0].commit.is_empty());
    // #364: el stash se coloca en el grafo sobre el commit en el que se creó.
    assert_eq!(list[0].base.as_deref(), Some(head.as_str()));

    let diff = stashes.diff(repo, 0).await.expect("diff");
    assert!(diff.contains("+dos"), "{diff}");

    let out = stashes.apply(repo, 0).await.expect("apply");
    assert!(!out.in_progress, "{:?}", out.conflicted_files);
    assert_eq!(read(repo, "a.txt"), "uno\ndos\n");
    assert_eq!(read(repo, "nuevo.txt"), "sin seguimiento\n");
    assert_eq!(stashes.list(repo).await.unwrap().len(), 1);

    stashes.discard(repo, 0).await.expect("drop");
    assert!(stashes.list(repo).await.unwrap().is_empty());

    // pop aplica y elimina de la pila
    sb.sh(repo, &["checkout", "--", "a.txt"]).await;
    sb.sh(repo, &["clean", "-fd"]).await;
    write(repo, "a.txt", "uno\ntres\n");
    wt.stash(repo, Some("pop"), false).await.expect("stash 2");
    let out = stashes.pop(repo, 0).await.expect("pop");
    assert!(!out.in_progress);
    assert_eq!(read(repo, "a.txt"), "uno\ntres\n");
    assert!(stashes.list(repo).await.unwrap().is_empty());
}

#[tokio::test]
async fn f_09_aplicar_sobre_el_mismo_cambio_produce_conflicto() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "base\n", "inicial").await;
    let repo = sb.root();
    let wt = GitWorkingTree::new(sb.git.clone());
    let stashes = GitStashes::new(sb.git.clone());

    write(repo, "a.txt", "stash\n");
    wt.stash(repo, Some("conflicto"), false).await.unwrap();
    write(repo, "a.txt", "local\n");
    sb.sh(repo, &["add", "a.txt"]).await;
    sb.sh(repo, &["commit", "-q", "-m", "local"]).await;

    let out = stashes.apply(repo, 0).await.expect("apply con conflicto");
    assert!(out.in_progress);
    assert_eq!(out.conflicted_files, ["a.txt"]);
}

#[tokio::test]
async fn f_06_stash_en_repo_limpio_no_crea_nada_ni_devuelve_exito() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let wt = GitWorkingTree::new(sb.git.clone());
    let stashes = GitStashes::new(sb.git.clone());
    let handler = StashHandler::new(Arc::new(wt));

    let e = handler
        .handle(
            Stash {
                repo: repo.into(),
                message: Some("wip".into()),
                include_untracked: true,
            },
            &Ctx::default(),
        )
        .await
        .expect_err("un árbol limpio no puede crear un stash");
    assert_eq!(e.code, "git.nothing-to-stash");
    assert!(stashes.list(repo).await.unwrap().is_empty());
}

#[tokio::test]
async fn f_06_stash_con_cambios_con_seguimiento_si_crea_el_stash() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let stashes = GitStashes::new(sb.git.clone());
    let handler = StashHandler::new(Arc::new(GitWorkingTree::new(sb.git.clone())));

    write(repo, "a.txt", "uno\ndos\n");
    handler
        .handle(
            Stash {
                repo: repo.into(),
                message: Some("wip".into()),
                include_untracked: false,
            },
            &Ctx::default(),
        )
        .await
        .expect("stash con cambios");
    assert_eq!(read(repo, "a.txt"), "uno\n");
    assert_eq!(stashes.list(repo).await.unwrap().len(), 1);
}

#[tokio::test]
async fn f_06_stash_solo_untracked_respeta_include_untracked() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let stashes = GitStashes::new(sb.git.clone());
    let handler = StashHandler::new(Arc::new(GitWorkingTree::new(sb.git.clone())));

    write(repo, "nuevo.txt", "sin seguimiento\n");
    let e = handler
        .handle(
            Stash {
                repo: repo.into(),
                message: None,
                include_untracked: false,
            },
            &Ctx::default(),
        )
        .await
        .expect_err("sin -u los untracked no se guardan");
    assert_eq!(e.code, "git.nothing-to-stash");
    assert!(stashes.list(repo).await.unwrap().is_empty());
    assert!(Path::new(repo).join("nuevo.txt").exists());

    handler
        .handle(
            Stash {
                repo: repo.into(),
                message: None,
                include_untracked: true,
            },
            &Ctx::default(),
        )
        .await
        .expect("stash con untracked e -u");
    assert!(!Path::new(repo).join("nuevo.txt").exists());
    assert_eq!(stashes.list(repo).await.unwrap().len(), 1);
}

#[tokio::test]
async fn f_09_pop_sin_stashes_devuelve_un_error_claro() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let stashes = Arc::new(GitStashes::new(sb.git.clone()));
    let handler = StashPopHandler::new(stashes);

    let e = handler
        .handle(
            StashPop {
                repo: repo.into(),
                index: None,
            },
            &Ctx::default(),
        )
        .await
        .expect_err("no hay stashes que recuperar");
    assert_eq!(e.code, "stash.none");
}

#[tokio::test]
async fn f_10_crea_lista_y_borra_tags_ligeros_y_anotados() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let tags = GitTags::new(sb.git.clone());

    tags.create(repo, "v1.0.0", "HEAD", None)
        .await
        .expect("tag ligero");
    tags.create(repo, "v2.0.0", "main", Some("versión 2"))
        .await
        .expect("tag anotado");

    let list = tags.list(repo).await.expect("list");
    let v1 = list.iter().find(|t| t.name == "v1.0.0").unwrap();
    assert!(!v1.annotated);
    assert_eq!(v1.message, None);
    let v2 = list.iter().find(|t| t.name == "v2.0.0").unwrap();
    assert!(v2.annotated);
    assert_eq!(v2.message.as_deref(), Some("versión 2"));
    assert!(list.iter().all(|t| !t.published));

    let e = TagName::new("-malo").unwrap_err();
    assert_eq!(e.code, "tag.invalid-name");

    tags.delete(repo, "v1.0.0", false).await.expect("delete");
    assert_eq!(tags.list(repo).await.unwrap().len(), 1);
}

#[tokio::test]
async fn f_10_push_y_borrado_remoto_sobre_un_bare() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let bare = sb.path("origin.git");
    sb.sh(
        &sb.dir.parent().unwrap().to_string_lossy(),
        &["init", "--bare", "-q", &bare],
    )
    .await;
    sb.sh(repo, &["remote", "add", "origin", &bare]).await;
    sb.sh(repo, &["push", "-q", "-u", "origin", "main"]).await;

    let commands = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = commands.clone();
    let tags = GitTags::new(sb.git.clone().with_audit(Arc::new(move |r| {
        log.lock().unwrap().push(r.args[0].clone())
    })));
    tags.create(repo, "v1.0.0", "HEAD", None).await.unwrap();
    tags.create(repo, "v2.0.0", "HEAD", Some("nota"))
        .await
        .unwrap();

    commands.lock().unwrap().clear();
    assert_eq!(tags.list(repo).await.unwrap().len(), 2);
    assert_eq!(*commands.lock().unwrap(), ["for-each-ref"]);
    let pushed = tags
        .push(repo, &["v1.0.0".into(), "v2.0.0".into()], None)
        .await
        .expect("push tags");
    assert_eq!(
        commands
            .lock()
            .unwrap()
            .iter()
            .filter(|c| *c == "push")
            .count(),
        1
    );
    assert_eq!(pushed.len(), 2);
    assert!(pushed.iter().all(|r| r.ok), "{pushed:?}");

    assert_eq!(
        tags.published_names(repo).await.unwrap(),
        ["v1.0.0", "v2.0.0"]
    );

    tags.delete(repo, "v1.0.0", true)
        .await
        .expect("delete remoto");
    let remote_tags = sb.sh(&bare, &["tag", "--list"]).await;
    assert!(!remote_tags.contains("v1.0.0"), "{remote_tags}");
    assert!(remote_tags.contains("v2.0.0"), "{remote_tags}");
    assert_eq!(tags.list(repo).await.unwrap().len(), 1);
}

#[tokio::test]
async fn f_10_push_sin_remoto_devuelve_error_claro() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    let repo = sb.root();
    let tags = GitTags::new(sb.git.clone());
    tags.create(repo, "v1.0.0", "HEAD", None).await.unwrap();
    let e = tags
        .push(repo, &["v1.0.0".into()], None)
        .await
        .expect_err("sin remoto");
    assert_eq!(e.code, "git.no-remote");
}

/// Con `tag.gpgSign` un tag ligero se convertiría en uno firmado y abriría un editor.
#[tokio::test]
async fn f_10_un_tag_ligero_no_se_firma_aunque_lo_pida_la_configuracion() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file("a.txt", "uno\n", "inicial").await;
    sb.sh(sb.root(), &["config", "tag.gpgSign", "true"]).await;
    sb.sh(sb.root(), &["config", "core.editor", "false"]).await;
    let tags = GitTags::new(sb.git.clone());
    tags.create(sb.root(), "v1", "HEAD", None)
        .await
        .expect("tag ligero");
    assert!(!tags.list(sb.root()).await.unwrap()[0].annotated);
}
