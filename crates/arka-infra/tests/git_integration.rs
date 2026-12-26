//! Integración con git real en carpetas temporales (port de `tests/integration/git-adapters.test.ts`).
//!
//! Cada test usa su propio directorio, una configuración global vacía (no depende de la máquina ni del CI)
//! y la identidad por variables de entorno o `git config` local.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use arka_contract::{
    FileChangeDto, FileState, HistoryFilterDto, IdentityProfileDto, LicenseKind, RepoOperation,
};
use arka_core::assistant::application::ports::RepoTextSource;
use arka_core::identity::application::ports::{GitIdentity, IdentityConfigGateway};
use arka_core::shared::Ctx;
use arka_core::version_control::application::ports::{
    BranchGateway, CommitHistoryReader, PatchApplication, PatchGateway, RemoteGateway,
    RepositoryMaintenanceReader, RepositoryMaintenanceWriter, WorkingTreeGateway, WorktreeGateway,
};
use arka_core::version_control::domain::{
    HunkSelection, PatchDirection, WorktreePathState, build_selection_patch, parse_file_diff,
};
use arka_core::workspace::application::ports::{
    CloneRequest, InitRequest, RepositoryFactory, RepositoryInspector,
};
use arka_infra::git_args;
use arka_infra::{
    GitBranches, GitHistoryReader, GitIdentityConfig, GitRemotes, GitRepoTextSource,
    GitRepositoryFactory, GitRepositoryInspector, GitRepositoryMaintenance, GitRunner,
    GitWorkingTree, GitWorktrees,
};
use tempfile::TempDir;

/// Ruta canónica en el formato que devuelve git (sin el prefijo `\\?\` de Windows).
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
            .prefix("arka-it-")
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

    /// `git init -b main` con identidad local (en CI puede no haber identidad global).
    async fn init(&self, cwd: &str) {
        self.sh(cwd, &["init", "-q", "-b", "main"]).await;
        self.sh(cwd, &["config", "user.name", "Test"]).await;
        self.sh(cwd, &["config", "user.email", "t@x.com"]).await;
    }

    async fn commit_file(&self, cwd: &str, file: &str, content: &str, message: &str) {
        write(cwd, file, content);
        self.sh(cwd, &["add", "--", file]).await;
        self.sh(cwd, &["commit", "-q", "-m", message]).await;
    }
}

fn write(dir: &str, file: &str, content: &str) {
    std::fs::write(Path::new(dir).join(file), content).expect("write");
}

fn change(path: &str, index: FileState, worktree: FileState) -> FileChangeDto {
    FileChangeDto {
        path: path.into(),
        original_path: None,
        index,
        worktree,
    }
}

fn summaries(log: &[arka_core::version_control::application::ports::LogEntry]) -> Vec<&str> {
    log.iter().map(|e| e.summary.as_str()).collect()
}

#[tokio::test]
async fn init_con_readme_gitignore_y_licencia_crea_commit_inicial() {
    let sb = Sandbox::new();
    let path = sb.path("nuevo");
    let factory = GitRepositoryFactory::new(sb.git.clone());
    factory
        .init(InitRequest {
            path: path.clone(),
            name: "nuevo".into(),
            initial_branch: "main".into(),
            gitignore_template: Some("Node".into()),
            license: Some(LicenseKind::Mit),
            with_readme: true,
            author_name: Some("Test".into()),
        })
        .await
        .expect("init");
    let log = GitHistoryReader::new(sb.git.clone())
        .log(&path, &HistoryFilterDto::default(), 10)
        .await
        .expect("log");
    assert_eq!(summaries(&log), vec!["chore: initial commit"]);
    assert_eq!(
        std::fs::read_to_string(Path::new(&path).join("README.md")).unwrap(),
        "# nuevo\n"
    );
    assert!(
        std::fs::read_to_string(Path::new(&path).join(".gitignore"))
            .unwrap()
            .contains("node_modules/")
    );
    assert!(
        std::fs::read_to_string(Path::new(&path).join("LICENSE"))
            .unwrap()
            .contains("Test")
    );

    let inspect = GitRepositoryInspector::new(sb.git.clone())
        .inspect(&path)
        .await
        .expect("inspect");
    assert!(inspect.is_repository);
    assert_eq!(inspect.root.as_deref(), Some(path.as_str()));

    let no_repo = GitRepositoryInspector::new(sb.git.clone())
        .inspect(&sb.path("no-existe"))
        .await
        .unwrap();
    assert!(!no_repo.is_repository);
    assert!(factory.path_exists(&path).await);
    assert!(!factory.path_exists(&sb.path("no-existe")).await);
}

#[tokio::test]
async fn init_sin_archivos_no_crea_commit_y_rechaza_ramas_con_guion() {
    let sb = Sandbox::new();
    let factory = GitRepositoryFactory::new(sb.git.clone());
    let req = InitRequest {
        path: sb.path("vacio"),
        name: "vacio".into(),
        initial_branch: "main".into(),
        gitignore_template: None,
        license: None,
        with_readme: false,
        author_name: None,
    };
    factory.init(req.clone()).await.expect("init");
    let log = GitHistoryReader::new(sb.git.clone())
        .log(&req.path, &HistoryFilterDto::default(), 10)
        .await
        .unwrap();
    assert!(log.is_empty());
    let e = factory
        .init(InitRequest {
            initial_branch: "--bare".into(),
            path: sb.path("otro"),
            ..req
        })
        .await
        .unwrap_err();
    assert_eq!(e.code, "vc.invalid-ref");
}

#[tokio::test]
async fn staging_commit_historial_local_vs_remoto_y_ramas() {
    let sb = Sandbox::new();
    let remote = sb.path("remote.git");
    let repo = sb.path("repo");
    sb.sh(sb.root(), &["init", "-q", "--bare", "-b", "main", &remote])
        .await;
    sb.sh(sb.root(), &["clone", "-q", &remote, &repo]).await;
    sb.sh(&repo, &["config", "user.name", "Test"]).await;
    sb.sh(&repo, &["config", "user.email", "t@x.com"]).await;

    let wt = GitWorkingTree::new(sb.git.clone());
    write(&repo, "a b.txt", "hola\n");
    let st = wt.status(&repo).await.unwrap();
    assert_eq!(
        st.files,
        vec![change(
            "a b.txt",
            FileState::Untracked,
            FileState::Untracked
        )]
    );

    wt.stage(&repo, &["a b.txt".into()]).await.unwrap();
    let c1 = wt
        .commit(&repo, "feat: primero\n\ncuerpo", false, false)
        .await
        .expect("commit 1");
    assert_eq!(c1.hash.len(), 40);

    let progress = Arc::new(Mutex::new(Vec::<String>::new()));
    let p = progress.clone();
    let remotes = GitRemotes::new(sb.git.clone());
    remotes
        .push(
            &repo,
            true,
            Some(Arc::new(move |l| p.lock().unwrap().push(l))),
        )
        .await
        .expect("push");
    assert!(
        !progress.lock().unwrap().is_empty(),
        "git --progress emite líneas por stderr"
    );

    write(&repo, "a b.txt", "adiós\n");
    wt.stage(&repo, &["a b.txt".into()]).await.unwrap();
    let c2 = wt
        .commit(&repo, "fix: segundo", false, false)
        .await
        .expect("commit 2");

    let st = wt.status(&repo).await.unwrap();
    assert_eq!(st.branch.as_deref(), Some("main"));
    assert_eq!(st.upstream.as_deref(), Some("origin/main"));
    assert_eq!((st.ahead, st.behind), (1, 0));
    assert!(st.files.is_empty());
    assert_eq!(st.operation, None);

    let reader = GitHistoryReader::new(sb.git.clone());
    let log = reader
        .log(&repo, &HistoryFilterDto::default(), 50)
        .await
        .unwrap();
    assert_eq!(summaries(&log), vec!["fix: segundo", "feat: primero"]);
    assert_eq!(log[0].hash, c2.hash);
    assert_eq!(log[0].parents, vec![c1.hash.clone()]);
    assert!(
        log[0].decoration.contains("HEAD -> main"),
        "{}",
        log[0].decoration
    );
    assert!(
        log[1].decoration.contains("origin/main"),
        "{}",
        log[1].decoration
    );
    // commits sin subir (base del marcador «unpushed»)
    assert_eq!(
        reader.rev_list(&repo, "origin/main..HEAD").await.unwrap(),
        vec![c2.hash.clone()]
    );
    assert!(
        reader
            .rev_list(&repo, "nada..HEAD")
            .await
            .unwrap()
            .is_empty()
    );

    let filtered = reader
        .log(
            &repo,
            &HistoryFilterDto {
                text: Some("SEGUNDO".into()),
                ..Default::default()
            },
            50,
        )
        .await
        .unwrap();
    assert_eq!(summaries(&filtered), vec!["fix: segundo"]);
    let by_path = reader
        .log(
            &repo,
            &HistoryFilterDto {
                path: Some("a b.txt".into()),
                ..Default::default()
            },
            1,
        )
        .await
        .unwrap();
    assert_eq!(summaries(&by_path), vec!["fix: segundo"]);
    let bad = reader
        .log(
            &repo,
            &HistoryFilterDto {
                branches: vec!["--all".into()],
                ..Default::default()
            },
            1,
        )
        .await;
    assert_eq!(bad.unwrap_err().code, "vc.invalid-ref");

    let detail = reader.commit_detail(&repo, "HEAD").await.unwrap();
    assert_eq!(detail.files.len(), 1);
    assert_eq!(
        (
            detail.files[0].status.as_str(),
            detail.files[0].path.as_str()
        ),
        ("M", "a b.txt")
    );
    assert_eq!(
        (detail.files[0].additions, detail.files[0].deletions),
        (1, 1)
    );
    let first = reader.commit_detail(&repo, &c1.hash).await.unwrap();
    assert_eq!(
        (first.summary.as_str(), first.body.as_str()),
        ("feat: primero", "cuerpo")
    );
    assert_eq!(
        reader.commit_detail(&repo, "-p").await.unwrap_err().code,
        "vc.invalid-ref"
    );

    let authors = reader.authors(&repo).await.unwrap();
    assert_eq!(
        (authors[0].email.as_str(), authors[0].commits),
        ("t@x.com", 2)
    );
    assert_eq!(reader.remote_names(&repo).await.unwrap(), vec!["origin"]);

    let branches = GitBranches::new(sb.git.clone());
    branches
        .create(&repo, "feature/x", "main", true)
        .await
        .expect("create");
    let list = branches.list(&repo).await.unwrap();
    assert_eq!(
        list.local
            .iter()
            .find(|b| b.is_current)
            .map(|b| b.short_name.as_str()),
        Some("feature/x")
    );
    let main = list
        .local
        .iter()
        .find(|b| b.short_name == "main")
        .expect("main");
    assert_eq!((main.ahead, main.behind, main.counterpart), (1, 0, true));
    assert_eq!(list.remotes.len(), 1);
    assert_eq!(list.remotes[0].name, "origin");
    branches.checkout(&repo, "main").await.expect("checkout");
    branches
        .delete(&repo, "feature/x", false)
        .await
        .expect("delete");
    assert_eq!(
        branches.checkout(&repo, "-f").await.unwrap_err().code,
        "vc.invalid-ref"
    );

    // rama no mergeada → requiere forzar
    branches.create(&repo, "tmp", "main", true).await.unwrap();
    sb.commit_file(&repo, "t.txt", "t\n", "tmp").await;
    branches.checkout(&repo, "main").await.unwrap();
    assert_eq!(
        branches.delete(&repo, "tmp", false).await.unwrap_err().code,
        "git.branch-not-merged"
    );
    branches
        .delete(&repo, "tmp", true)
        .await
        .expect("delete -D");

    // otro clon sube antes: el push se rechaza y tras pull se puede subir
    let other = sb.path("other");
    sb.sh(sb.root(), &["clone", "-q", &remote, &other]).await;
    sb.commit_file(&other, "otro.txt", "o\n", "feat: desde otro clon")
        .await;
    sb.sh(&other, &["push", "-q"]).await;
    assert_eq!(
        remotes.push(&repo, false, None).await.unwrap_err().code,
        "git.push-rejected"
    );
    remotes.fetch(&repo, false, None).await.expect("fetch");
    let st = wt.status(&repo).await.unwrap();
    assert_eq!((st.ahead, st.behind), (1, 1));
    // un remoto con commits que no están en local
    let log = reader
        .log(&repo, &HistoryFilterDto::default(), 50)
        .await
        .unwrap();
    assert!(summaries(&log).contains(&"feat: desde otro clon"));
    remotes
        .pull(&repo, true, false, None)
        .await
        .expect("pull --rebase");
    remotes
        .push(&repo, false, None)
        .await
        .expect("push tras pull");

    // checkout de una rama remota sin local crea la local que la sigue
    sb.sh(&other, &["switch", "-q", "-c", "solo-remota"]).await;
    sb.sh(&other, &["push", "-q", "-u", "origin", "solo-remota"])
        .await;
    // F-08.1: el fetch automático (desatendido) trae las ramas nuevas igual que el manual.
    remotes.fetch(&repo, true, None).await.unwrap();
    branches
        .checkout(&repo, "origin/solo-remota")
        .await
        .expect("checkout remota");
    let list = branches.list(&repo).await.unwrap();
    let current = list
        .local
        .iter()
        .find(|b| b.is_current)
        .expect("rama actual");
    assert_eq!(
        (current.short_name.as_str(), current.upstream.as_deref()),
        ("solo-remota", Some("origin/solo-remota"))
    );
}

#[tokio::test]
async fn f_08_gestiona_remotos_add_rename_set_url_y_remove() {
    let sb = Sandbox::new();
    let remote = sb.path("remote.git");
    let repo = sb.path("repo");
    sb.sh(sb.root(), &["init", "-q", "--bare", "-b", "main", &remote])
        .await;
    sb.sh(sb.root(), &["clone", "-q", &remote, &repo]).await;
    let remotes = GitRemotes::new(sb.git.clone());

    let list = remotes.list(&repo).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "origin");
    assert_eq!(list[0].fetch_url, remote);
    assert_eq!(list[0].push_url, remote);

    let second = sb.path("second.git");
    let second_push = format!("{second}-push");
    sb.sh(sb.root(), &["init", "-q", "--bare", "-b", "main", &second])
        .await;
    remotes
        .add(&repo, "upstream", &second, Some(&second_push))
        .await
        .expect("add");
    let list = remotes.list(&repo).await.unwrap();
    let up = list
        .iter()
        .find(|r| r.name == "upstream")
        .expect("upstream");
    assert_eq!(up.fetch_url, second);
    assert_eq!(up.push_url, second_push);

    remotes.rename(&repo, "upstream", "mirror").await.unwrap();
    let list = remotes.list(&repo).await.unwrap();
    assert!(list.iter().any(|r| r.name == "mirror"));
    assert!(!list.iter().any(|r| r.name == "upstream"));

    let second_fetch = format!("{second}-fetch");
    remotes
        .set_url(&repo, "mirror", &second_fetch, None)
        .await
        .unwrap();
    let list = remotes.list(&repo).await.unwrap();
    let mirror = list.iter().find(|r| r.name == "mirror").unwrap();
    assert_eq!(mirror.fetch_url, second_fetch);
    assert_eq!(mirror.push_url, second_fetch);

    remotes.remove(&repo, "mirror").await.unwrap();
    let list = remotes.list(&repo).await.unwrap();
    assert_eq!(
        list.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["origin"]
    );
}

#[tokio::test]
async fn f_08_previsualiza_y_fuerza_push_con_lease() {
    let sb = Sandbox::new();
    let remote = sb.path("remote.git");
    let repo = sb.path("repo");
    let other = sb.path("other");
    sb.sh(sb.root(), &["init", "-q", "--bare", "-b", "main", &remote])
        .await;
    sb.sh(sb.root(), &["clone", "-q", &remote, &repo]).await;
    sb.sh(&repo, &["config", "user.name", "Test"]).await;
    sb.sh(&repo, &["config", "user.email", "t@x.com"]).await;

    sb.commit_file(&repo, "a.txt", "local\n", "feat: base")
        .await;
    let remotes = GitRemotes::new(sb.git.clone());
    remotes.push(&repo, true, None).await.expect("push inicial");

    sb.sh(sb.root(), &["clone", "-q", &remote, &other]).await;
    sb.sh(&other, &["config", "user.name", "Test"]).await;
    sb.sh(&other, &["config", "user.email", "t@x.com"]).await;
    sb.commit_file(&other, "b.txt", "remoto\n", "feat: desde otro clon")
        .await;
    sb.sh(&other, &["push", "-q"]).await;

    // actualizar la referencia de seguimiento permite enseñar qué se perdería
    remotes.fetch(&repo, false, None).await.unwrap();
    sb.commit_file(&repo, "a.txt", "local 2\n", "fix: local diverge")
        .await;
    assert_eq!(
        remotes.push(&repo, false, None).await.unwrap_err().code,
        "git.push-rejected"
    );

    let preview = remotes
        .force_push_preview(&repo, Some("origin"), Some("main"))
        .await
        .expect("preview");
    assert_eq!(preview.remote, "origin");
    assert_eq!(preview.branch, "main");
    assert_eq!(preview.remote_ref, "refs/heads/main");
    assert!(!preview.fast_forward);
    assert_eq!(
        preview.remote_hash.as_deref(),
        Some(sb.sh(&other, &["rev-parse", "HEAD"]).await.trim())
    );
    assert_eq!(
        preview
            .lost_commits
            .iter()
            .map(|c| c.summary.as_str())
            .collect::<Vec<_>>(),
        ["feat: desde otro clon"]
    );

    // un lease con un hash que ya no coincide aborta sin tocar el remoto
    let lease_error = remotes
        .force_push(&repo, "origin", "main", Some(&"0".repeat(40)), None, None)
        .await
        .unwrap_err();
    assert_eq!(lease_error.code, "git.lease-failed");

    let progress = Arc::new(Mutex::new(Vec::<String>::new()));
    let p = progress.clone();
    remotes
        .force_push(
            &repo,
            "origin",
            "main",
            preview.remote_hash.as_deref(),
            Some(Arc::new(move |l| p.lock().unwrap().push(l))),
            None,
        )
        .await
        .expect("force push con lease");
    assert!(!progress.lock().unwrap().is_empty(), "git emite progreso");
    let local = sb.sh(&repo, &["rev-parse", "HEAD"]).await;
    let remote_head = sb.sh(&remote, &["rev-parse", "refs/heads/main"]).await;
    assert_eq!(remote_head.trim(), local.trim());
}

#[tokio::test]
async fn sin_upstream_y_fuera_de_un_repositorio() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    sb.commit_file(sb.root(), "f.txt", "1\n", "init").await;
    let remotes = GitRemotes::new(sb.git.clone());
    assert_eq!(
        remotes.push(sb.root(), true, None).await.unwrap_err().code,
        "git.no-remote"
    );
    let not_repo = sb.path("no-repo");
    std::fs::create_dir(&not_repo).unwrap();
    // evita que git suba hasta un repo padre
    let git = sb
        .git
        .clone()
        .with_env("GIT_CEILING_DIRECTORIES", sb.root());
    let e = GitWorkingTree::new(git)
        .status(&not_repo)
        .await
        .unwrap_err();
    assert_eq!(e.code, "git.not-a-repository");
}

#[tokio::test]
async fn paginacion_con_skip_devuelve_el_mismo_orden_y_contenido() {
    let sb = Sandbox::new();
    let repo = sb.path("paginado");
    std::fs::create_dir_all(&repo).expect("dir");
    sb.init(&repo).await;
    for i in 0..40 {
        sb.commit_file(&repo, "a.txt", &format!("{i}\n"), &format!("c{i}"))
            .await;
    }
    let reader = GitHistoryReader::new(sb.git.clone());
    let all = reader
        .log(&repo, &HistoryFilterDto::default(), 100)
        .await
        .unwrap();
    assert_eq!(all.len(), 40);
    let hashes = |entries: &[arka_core::version_control::application::ports::LogEntry]| {
        entries.iter().map(|e| e.hash.clone()).collect::<Vec<_>>()
    };
    for (skip, limit) in [(0, 7), (7, 7), (14, 7), (35, 10), (39, 5), (40, 5)] {
        let page = reader
            .log_page(&repo, &HistoryFilterDto::default(), skip, limit)
            .await
            .unwrap();
        let start = (skip as usize).min(all.len());
        let end = start.saturating_add(limit as usize).min(all.len());
        assert_eq!(
            hashes(&page),
            hashes(&all[start..end]),
            "skip={skip} limit={limit}"
        );
    }
}

#[tokio::test]
async fn historial_vacio_en_un_repo_sin_commits() {
    let sb = Sandbox::new();
    sb.init(sb.root()).await;
    let log = GitHistoryReader::new(sb.git.clone())
        .log(sb.root(), &HistoryFilterDto::default(), 10)
        .await
        .unwrap();
    assert!(log.is_empty());
    let st = GitWorkingTree::new(sb.git.clone())
        .status(sb.root())
        .await
        .unwrap();
    assert_eq!(
        (st.branch.as_deref(), st.head.as_deref()),
        (Some("main"), None)
    );
}

#[tokio::test]
async fn descartar_cambios_y_unstage() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    write(dir, "f.txt", "2\n");
    write(dir, "nuevo.txt", "x\n");
    std::fs::create_dir(sb.dir.join("carpeta nueva")).unwrap();
    write(dir, "carpeta nueva/ñ.txt", "y\n");
    let wt = GitWorkingTree::new(sb.git.clone());
    wt.stage(dir, &["f.txt".into()]).await.unwrap();
    wt.unstage(dir, &["f.txt".into()]).await.unwrap();
    let st = wt.status(dir).await.unwrap();
    assert_eq!(
        st.files.iter().find(|f| f.path == "f.txt"),
        Some(&change("f.txt", FileState::Unmodified, FileState::Modified))
    );
    assert!(
        st.files.iter().any(|f| f.path == "carpeta nueva/ñ.txt"),
        "{:?}",
        st.files
    );

    wt.discard(
        dir,
        &["f.txt".into(), "nuevo.txt".into(), "carpeta nueva/".into()],
    )
    .await
    .expect("discard");
    assert!(wt.status(dir).await.unwrap().files.is_empty());
    assert_eq!(
        std::fs::read_to_string(sb.dir.join("f.txt")).unwrap(),
        "1\n"
    );

    let e = wt.discard(dir, &["../fuera".into()]).await.unwrap_err();
    assert_eq!(e.code, "vc.path-outside-repo");
}

/// Un worktree o repositorio anidado sin seguimiento no se borra (`git clean -f -d` lo salta):
/// el resto se descarta y el error lo dice en vez de dar por hecho que todo se ha descartado.
#[tokio::test]
async fn descartar_no_finge_exito_con_repositorios_anidados() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    sb.sh(dir, &["worktree", "add", "-q", "anidado", "-b", "otra"])
        .await;
    write(dir, "f.txt", "2\n");
    write(dir, "nuevo.txt", "x\n");
    let wt = GitWorkingTree::new(sb.git.clone());

    let e = wt
        .discard(
            dir,
            &["f.txt".into(), "nuevo.txt".into(), "anidado/".into()],
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "vc.discard-nested-repo");
    assert!(e.message.contains("anidado/"), "{}", e.message);

    assert_eq!(
        std::fs::read_to_string(sb.dir.join("f.txt")).unwrap(),
        "1\n"
    );
    assert!(!sb.dir.join("nuevo.txt").exists());
    assert!(
        sb.dir.join("anidado").join(".git").exists(),
        "el worktree sigue intacto"
    );
}

/// A1 (#412): las rutas del usuario son literales, no pathspecs glob. Descartar `[x]` no toca `x`.
#[tokio::test]
async fn audit_a1_descartar_y_preparar_tratan_las_rutas_como_literales() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "x", "x0\n", "init").await;
    sb.commit_file(dir, "[x]", "c0\n", "corchetes").await;
    write(dir, "x", "x1\n");
    write(dir, "[x]", "c1\n");
    write(dir, "y", "nuevo\n");
    write(dir, "[y]", "nuevo\n");
    let wt = GitWorkingTree::new(sb.git.clone());

    wt.stage(dir, &["[x]".into()]).await.expect("stage");
    let st = wt.status(dir).await.unwrap();
    assert_eq!(
        st.files.iter().find(|f| f.path == "x"),
        Some(&change("x", FileState::Unmodified, FileState::Modified)),
        "{:?}",
        st.files
    );
    wt.unstage(dir, &["[x]".into()]).await.expect("unstage");
    wt.stage(dir, &["x".into()]).await.expect("stage x");
    wt.unstage(dir, &["[x]".into()]).await.expect("unstage [x]");
    let st = wt.status(dir).await.unwrap();
    assert_eq!(
        st.files.iter().find(|f| f.path == "x"),
        Some(&change("x", FileState::Modified, FileState::Unmodified)),
        "unstage de [x] no debe sacar x del índice: {:?}",
        st.files
    );

    wt.discard(dir, &["[x]".into(), "[y]".into()])
        .await
        .expect("discard");
    assert_eq!(std::fs::read_to_string(sb.dir.join("[x]")).unwrap(), "c0\n");
    assert_eq!(std::fs::read_to_string(sb.dir.join("x")).unwrap(), "x1\n");
    assert!(!sb.dir.join("[y]").exists());
    assert!(sb.dir.join("y").exists(), "descartar [y] no borra y");
}

/// A1 (#412): con nombres que contienen `*` (no válidos en Windows), descartar `*.log` sin
/// seguimiento no borra `a.log` ni `b.log`, y revertir `t*` no revierte `t1`.
#[cfg(unix)]
#[tokio::test]
async fn audit_a1_descartar_asterisco_no_borra_lo_que_coincide_con_el_patron() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "t*", "e0\n", "init").await;
    sb.commit_file(dir, "t1", "u0\n", "t1").await;
    write(dir, "t*", "e1\n");
    write(dir, "t1", "u1\n");
    write(dir, "*.log", "log\n");
    write(dir, "a.log", "a\n");
    write(dir, "b.log", "b\n");
    let wt = GitWorkingTree::new(sb.git.clone());

    wt.stage(dir, &["t*".into()]).await.expect("stage");
    let st = wt.status(dir).await.unwrap();
    assert_eq!(
        st.files.iter().find(|f| f.path == "t1"),
        Some(&change("t1", FileState::Unmodified, FileState::Modified)),
        "{:?}",
        st.files
    );
    wt.unstage(dir, &["t*".into()]).await.expect("unstage");

    wt.discard(dir, &["*.log".into(), "t*".into()])
        .await
        .expect("discard");
    assert!(!sb.dir.join("*.log").exists());
    assert!(sb.dir.join("a.log").exists(), "a.log sigue");
    assert!(sb.dir.join("b.log").exists(), "b.log sigue");
    assert_eq!(std::fs::read_to_string(sb.dir.join("t*")).unwrap(), "e0\n");
    assert_eq!(std::fs::read_to_string(sb.dir.join("t1")).unwrap(), "u1\n");
}

/// Construye y aplica un patch parcial contra el adaptador real de git.
async fn apply_partial(
    wt: &GitWorkingTree,
    repo: &str,
    raw: &str,
    hunks: &[HunkSelection],
    direction: PatchDirection,
    application: PatchApplication,
) {
    let patch = build_selection_patch(&parse_file_diff(raw), hunks, direction).expect("patch");
    wt.apply(repo, &patch, application)
        .await
        .unwrap_or_else(|e| panic!("git apply: {e}\n{patch}"));
}

#[tokio::test]
async fn f_04_2_stage_de_una_linea_solo_toca_lo_marcado() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "a\nb\nc\nd\n", "init").await;
    write(dir, "f.txt", "A\nb\nc\nD\n");
    let wt = GitWorkingTree::new(sb.git.clone());

    let raw = wt.diff(dir, "f.txt", false).await.expect("diff");
    let file = parse_file_diff(&raw);
    // Primer cambio: -a +A. El segundo (-d +D) queda sin marcar.
    let selected: Vec<usize> = file.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text == "a" || l.text == "A")
        .map(|(i, _)| i)
        .collect();
    apply_partial(
        &wt,
        dir,
        &raw,
        &[HunkSelection {
            hunk: 0,
            lines: selected,
        }],
        PatchDirection::Forward,
        PatchApplication::Stage,
    )
    .await;

    let staged = wt.diff(dir, "f.txt", true).await.unwrap();
    assert!(staged.contains("+A"), "{staged}");
    assert!(!staged.contains("+D"), "{staged}");
    // El árbol de trabajo no se toca al preparar.
    assert_eq!(
        std::fs::read_to_string(sb.dir.join("f.txt")).unwrap(),
        "A\nb\nc\nD\n"
    );
}

#[tokio::test]
async fn f_04_2_stage_de_un_hunk_y_respeto_al_no_newline() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n2\n3\n4\n5\n6\n7\n8\n9", "init")
        .await;
    write(dir, "f.txt", "1\nDOS\n3\n4\n5\n6\n7\n8\nNUEVE");
    let wt = GitWorkingTree::new(sb.git.clone());

    let raw = wt.diff(dir, "f.txt", false).await.expect("diff");
    let file = parse_file_diff(&raw);
    let second: Vec<usize> = file.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text == "9" || l.text == "NUEVE")
        .map(|(i, _)| i)
        .collect();
    apply_partial(
        &wt,
        dir,
        &raw,
        &[HunkSelection {
            hunk: 0,
            lines: second,
        }],
        PatchDirection::Forward,
        PatchApplication::Stage,
    )
    .await;

    let staged = wt.diff(dir, "f.txt", true).await.unwrap();
    assert!(staged.contains("+NUEVE"), "{staged}");
    assert!(!staged.contains("+DOS"), "{staged}");
    assert!(!staged.contains("+DOS"), "no se prepara el primer hunk");
    // El marcador de fin de archivo se conserva en el patch aplicado.
    assert!(staged.contains("\\ No newline at end of file"), "{staged}");
}

#[tokio::test]
async fn f_04_2_unstage_de_una_linea_revierte_solo_lo_marcado() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "a\nb\nc\n", "init").await;
    write(dir, "f.txt", "A\nb\nC\n");
    let wt = GitWorkingTree::new(sb.git.clone());
    wt.stage(dir, &["f.txt".into()]).await.unwrap();

    let raw = wt.diff(dir, "f.txt", true).await.expect("staged diff");
    let file = parse_file_diff(&raw);
    let first: Vec<usize> = file.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text == "a" || l.text == "A")
        .map(|(i, _)| i)
        .collect();
    apply_partial(
        &wt,
        dir,
        &raw,
        &[HunkSelection {
            hunk: 0,
            lines: first,
        }],
        PatchDirection::Reverse,
        PatchApplication::Unstage,
    )
    .await;

    let staged = wt.diff(dir, "f.txt", true).await.unwrap();
    assert!(!staged.contains("+A"), "{staged}");
    assert!(staged.contains("+C"), "{staged}");
    assert_eq!(
        std::fs::read_to_string(sb.dir.join("f.txt")).unwrap(),
        "A\nb\nC\n"
    );
}

#[tokio::test]
async fn f_04_3_discard_por_linea_no_toca_lo_preparado() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "a\nb\nc\nd\n", "init").await;
    write(dir, "f.txt", "A\nb\nc\nD\n");
    let wt = GitWorkingTree::new(sb.git.clone());

    // Prepara el primer cambio con el mismo mecanismo que la UI.
    let raw = wt.diff(dir, "f.txt", false).await.unwrap();
    let file = parse_file_diff(&raw);
    let first: Vec<usize> = file.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text == "a" || l.text == "A")
        .map(|(i, _)| i)
        .collect();
    apply_partial(
        &wt,
        dir,
        &raw,
        &[HunkSelection {
            hunk: 0,
            lines: first,
        }],
        PatchDirection::Forward,
        PatchApplication::Stage,
    )
    .await;

    // Descarta el segundo cambio del árbol de trabajo.
    let raw = wt.diff(dir, "f.txt", false).await.unwrap();
    let file = parse_file_diff(&raw);
    let rest: Vec<usize> = file.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text == "d" || l.text == "D")
        .map(|(i, _)| i)
        .collect();
    apply_partial(
        &wt,
        dir,
        &raw,
        &[HunkSelection {
            hunk: 0,
            lines: rest,
        }],
        PatchDirection::Reverse,
        PatchApplication::Discard,
    )
    .await;

    assert_eq!(
        std::fs::read_to_string(sb.dir.join("f.txt")).unwrap(),
        "A\nb\nc\nd\n"
    );
    let staged = wt.diff(dir, "f.txt", true).await.unwrap();
    assert!(staged.contains("+A"), "{staged}");
    assert_eq!(wt.diff(dir, "f.txt", false).await.unwrap(), "");
}

#[tokio::test]
async fn f_04_2_archivo_nuevo_y_borrado_por_linea() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "viejo.txt", "uno\ndos\ntres\n", "init")
        .await;
    write(dir, "nuevo.txt", "n1\nn2\nn3\n");
    std::fs::remove_file(sb.dir.join("viejo.txt")).unwrap();
    let wt = GitWorkingTree::new(sb.git.clone());

    let raw = wt.diff(dir, "nuevo.txt", false).await.unwrap();
    let file = parse_file_diff(&raw);
    let middle: Vec<usize> = file.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text == "n2")
        .map(|(i, _)| i)
        .collect();
    apply_partial(
        &wt,
        dir,
        &raw,
        &[HunkSelection {
            hunk: 0,
            lines: middle,
        }],
        PatchDirection::Forward,
        PatchApplication::Stage,
    )
    .await;
    let staged = wt.diff(dir, "nuevo.txt", true).await.unwrap();
    assert!(staged.contains("+n2"), "{staged}");
    assert!(!staged.contains("+n1"), "{staged}");
    assert!(
        wt.diff(dir, "nuevo.txt", false)
            .await
            .unwrap()
            .contains("+n1")
    );

    let raw = wt.diff(dir, "viejo.txt", false).await.unwrap();
    let file = parse_file_diff(&raw);
    let second: Vec<usize> = file.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text == "dos")
        .map(|(i, _)| i)
        .collect();
    apply_partial(
        &wt,
        dir,
        &raw,
        &[HunkSelection {
            hunk: 0,
            lines: second,
        }],
        PatchDirection::Forward,
        PatchApplication::Stage,
    )
    .await;
    let staged = wt.diff(dir, "viejo.txt", true).await.unwrap();
    assert!(staged.contains("-dos"), "{staged}");
    assert!(!staged.contains("-uno"), "{staged}");
}

#[tokio::test]
async fn stash_guarda_y_pop_recupera_los_cambios() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    write(dir, "f.txt", "2\n");
    write(dir, "nuevo.txt", "x\n");
    let wt = GitWorkingTree::new(sb.git.clone());

    wt.stash(dir, Some("wip"), true).await.expect("stash");
    assert!(wt.status(dir).await.unwrap().files.is_empty());

    wt.stash_pop(dir).await.expect("stash pop");
    let st = wt.status(dir).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(sb.dir.join("f.txt")).unwrap(),
        "2\n"
    );
    assert!(
        st.files.iter().any(|f| f.path == "nuevo.txt"),
        "{:?}",
        st.files
    );
}

#[tokio::test]
async fn unstage_en_un_repo_sin_commits() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    write(dir, "a.txt", "a\n");
    let wt = GitWorkingTree::new(sb.git.clone());
    wt.stage(dir, &["a.txt".into()]).await.unwrap();
    assert_eq!(
        wt.status(dir).await.unwrap().files,
        vec![change("a.txt", FileState::Added, FileState::Unmodified)]
    );
    wt.unstage(dir, &["a.txt".into()]).await.unwrap();
    assert_eq!(
        wt.status(dir).await.unwrap().files,
        vec![change("a.txt", FileState::Untracked, FileState::Untracked)]
    );
}

#[tokio::test]
async fn diff_de_un_archivo_nuevo_sin_seguimiento_muestra_su_contenido() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    write(dir, "nuevo.txt", "hola\nmundo\n");
    let wt = GitWorkingTree::new(sb.git.clone());
    let d = wt.diff(dir, "nuevo.txt", false).await.expect("diff");
    assert!(d.contains("+hola"), "{d}");
    assert!(d.contains("+mundo"), "{d}");
    // staged de un archivo sin cambios en el índice: vacío, sin caer en --no-index
    assert_eq!(wt.diff(dir, "nuevo.txt", true).await.unwrap(), "");
    wt.stage(dir, &["nuevo.txt".into()]).await.unwrap();
    assert!(
        wt.diff(dir, "nuevo.txt", true)
            .await
            .unwrap()
            .contains("+hola")
    );
    assert!(wt.staged_diff(dir).await.unwrap().contains("+mundo"));
    assert_eq!(wt.unstaged_diff(dir).await.unwrap(), "");
}

#[tokio::test]
async fn detalle_de_un_merge_respecto_al_primer_padre() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "a.txt", "1\n", "base").await;
    sb.sh(dir, &["switch", "-q", "-c", "feature"]).await;
    sb.commit_file(dir, "login.ts", "x\ny\n", "login").await;
    sb.sh(dir, &["switch", "-q", "main"]).await;
    sb.sh(dir, &["merge", "-q", "--no-ff", "feature", "-m", "merge"])
        .await;
    let reader = GitHistoryReader::new(sb.git.clone());
    let detail = reader.commit_detail(dir, "HEAD").await.unwrap();
    assert_eq!(detail.parents.len(), 2);
    assert_eq!(detail.files.len(), 1);
    let f = &detail.files[0];
    assert_eq!(
        (f.status.as_str(), f.path.as_str(), f.additions, f.deletions),
        ("A", "login.ts", 2, 0)
    );
    let diff = reader
        .commit_file_diff(dir, "HEAD", "login.ts")
        .await
        .unwrap();
    assert!(diff.contains("+y"), "{diff}");

    use arka_contract::MergesFilter;
    let merges = reader
        .log(
            dir,
            &HistoryFilterDto {
                merges: MergesFilter::Only,
                ..Default::default()
            },
            10,
        )
        .await
        .unwrap();
    assert_eq!(summaries(&merges), vec!["merge"]);
    let no_merges = reader
        .log(
            dir,
            &HistoryFilterDto {
                merges: MergesFilter::Exclude,
                ..Default::default()
            },
            10,
        )
        .await
        .unwrap();
    assert_eq!(summaries(&no_merges), vec!["login", "base"]);
    let one = reader
        .log(
            dir,
            &HistoryFilterDto {
                hash: Some(detail.hash.clone()),
                ..Default::default()
            },
            10,
        )
        .await
        .unwrap();
    assert_eq!(summaries(&one), vec!["merge"]);
}

#[tokio::test]
async fn f_02_3_el_detalle_de_un_merge_puede_elegir_el_segundo_padre() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "a.txt", "base\n", "base").await;
    sb.sh(dir, &["switch", "-q", "-c", "feature"]).await;
    sb.commit_file(dir, "login.ts", "x\ny\n", "login").await;
    sb.sh(dir, &["switch", "-q", "main"]).await;
    sb.commit_file(dir, "readme.md", "docs\n", "docs").await;
    sb.sh(dir, &["merge", "-q", "--no-ff", "feature", "-m", "merge"])
        .await;
    let reader = GitHistoryReader::new(sb.git.clone());
    let first = reader.commit_detail(dir, "HEAD").await.unwrap();
    assert_eq!(first.parents.len(), 2);
    assert_eq!(
        first
            .files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        vec!["login.ts"],
        "por defecto se compara con el primer padre"
    );

    let second = reader
        .commit_detail_at(dir, "HEAD", Some(&first.parents[1]))
        .await
        .unwrap();
    assert_eq!(
        second
            .files
            .iter()
            .map(|f| (f.status.as_str(), f.path.as_str()))
            .collect::<Vec<_>>(),
        vec![("A", "readme.md")],
        "contra el segundo padre aparece lo que aportó la rama principal"
    );
    let diff = reader
        .commit_file_diff_at(dir, "HEAD", "readme.md", Some(&first.parents[1]))
        .await
        .unwrap();
    assert!(diff.contains("+docs"), "{diff}");
    assert_eq!(
        reader
            .commit_detail_at(dir, "HEAD", Some("-p"))
            .await
            .unwrap_err()
            .code,
        "vc.invalid-ref"
    );
}

#[tokio::test]
async fn detecta_merge_en_curso_y_conflictos() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "c.txt", "base\n", "base").await;
    sb.sh(dir, &["switch", "-q", "-c", "otra"]).await;
    sb.commit_file(dir, "c.txt", "otra\n", "otra").await;
    sb.sh(dir, &["switch", "-q", "main"]).await;
    sb.commit_file(dir, "c.txt", "main\n", "main").await;
    let args = git_args!["merge", "otra"];
    let e = sb.git.exec(dir, &args).await.unwrap_err();
    assert_eq!(e.code, "git.conflict");
    let st = GitWorkingTree::new(sb.git.clone())
        .status(dir)
        .await
        .unwrap();
    assert_eq!(st.operation, Some(RepoOperation::Merge));
    assert_eq!(
        st.files,
        vec![change(
            "c.txt",
            FileState::Conflicted,
            FileState::Conflicted
        )]
    );
}

#[tokio::test]
async fn aplicar_perfil_escribe_la_identidad_local() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.sh(dir, &["init", "-q", "-b", "main"]).await;
    sb.sh(
        dir,
        &["remote", "add", "origin", "git@github.com:empresa/app.git"],
    )
    .await;
    let id = GitIdentityConfig::new(sb.git.clone());
    let mut profile = IdentityProfileDto {
        id: "1".into(),
        label: "Trabajo".into(),
        user_name: "Ana".into(),
        email: "ana@empresa.com".into(),
        signing_key: Some("ABC123".into()),
        signing_format: Some(arka_contract::SigningFormat::Ssh),
        sign_by_default: true,
        color: 0,
    };
    id.write_local(dir, &profile).await.expect("write");
    let read = id.read(dir).await.unwrap();
    assert_eq!(
        read.local,
        GitIdentity {
            user_name: Some("Ana".into()),
            email: Some("ana@empresa.com".into()),
            signing_key: Some("ABC123".into()),
            signing_format: Some(arka_contract::SigningFormat::Ssh),
            sign_by_default: true,
        }
    );
    assert_eq!(
        read.global,
        GitIdentity::default(),
        "la configuración global de la sandbox está vacía"
    );
    assert_eq!(
        sb.sh(dir, &["config", "--local", "gpg.format"])
            .await
            .trim(),
        "ssh"
    );
    assert_eq!(
        sb.sh(dir, &["config", "--local", "commit.gpgsign"])
            .await
            .trim(),
        "true"
    );

    profile.signing_key = None;
    id.write_local(dir, &profile)
        .await
        .expect("write sin firma");
    assert_eq!(
        sb.sh(dir, &["config", "--local", "commit.gpgsign"])
            .await
            .trim(),
        "false"
    );
    let unset = sb
        .git
        .try_exec(
            dir,
            &git_args!["config", "--local", "--get", "user.signingkey"],
        )
        .await;
    assert_eq!(unset, None);
    assert_eq!(
        id.remote_urls(dir).await.unwrap(),
        vec!["git@github.com:empresa/app.git"]
    );
}

#[tokio::test]
async fn f_20_1_aplicar_como_global_escribe_la_configuracion_sandbox() {
    let sb = Sandbox::new();
    let id = GitIdentityConfig::new(sb.git.clone());
    let mut profile = IdentityProfileDto {
        id: "1".into(),
        label: "Trabajo".into(),
        user_name: "Ana Global".into(),
        email: "ana@global.test".into(),
        signing_key: Some("GPG-KEY".into()),
        signing_format: Some(arka_contract::SigningFormat::Gpg),
        sign_by_default: true,
        color: 3,
    };
    id.write_global(&profile).await.expect("write global");
    assert_eq!(
        sb.sh(sb.root(), &["config", "--global", "user.name"])
            .await
            .trim(),
        "Ana Global"
    );
    assert_eq!(
        sb.sh(sb.root(), &["config", "--global", "user.email"])
            .await
            .trim(),
        "ana@global.test"
    );
    assert_eq!(
        sb.sh(sb.root(), &["config", "--global", "gpg.format"])
            .await
            .trim(),
        "openpgp"
    );
    assert_eq!(
        sb.sh(sb.root(), &["config", "--global", "commit.gpgsign"])
            .await
            .trim(),
        "true"
    );
    let read = id.read_global().await.unwrap();
    assert_eq!(
        read,
        GitIdentity {
            user_name: Some("Ana Global".into()),
            email: Some("ana@global.test".into()),
            signing_key: Some("GPG-KEY".into()),
            signing_format: Some(arka_contract::SigningFormat::Gpg),
            sign_by_default: true,
        }
    );

    // Quitar la firma limpia la clave global y desactiva la firma por defecto.
    profile.signing_key = None;
    profile.sign_by_default = false;
    id.write_global(&profile).await.expect("write sin firma");
    assert_eq!(
        sb.sh(sb.root(), &["config", "--global", "commit.gpgsign"])
            .await
            .trim(),
        "false"
    );
    assert_eq!(
        id.read_global().await.unwrap().signing_key,
        None,
        "user.signingkey se elimina de la config global sandbox"
    );
}

#[tokio::test]
async fn snapshot_de_proyecto() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    write(dir, "g.txt", "1\n");
    let s = GitRepositoryInspector::new(sb.git.clone())
        .snapshot(dir)
        .await
        .unwrap();
    assert!(s.exists);
    assert_eq!(s.branch.as_deref(), Some("main"));
    assert_eq!(s.dirty_count, 1);
    assert_eq!(
        s.last_commit.as_ref().map(|c| c.summary.as_str()),
        Some("init")
    );
    assert_eq!(
        s.last_commit.as_ref().map(|c| c.author.as_str()),
        Some("Test")
    );
    assert_eq!(s.recent_activity.len(), 84);
    assert_eq!(s.recent_activity.last(), Some(&1));
    assert_eq!(s.name, "w");

    let missing = GitRepositoryInspector::new(sb.git.clone())
        .snapshot(&sb.path("no-existe"))
        .await
        .unwrap();
    assert!(!missing.exists);
    assert_eq!(
        (missing.name.as_str(), missing.recent_activity.len()),
        ("no-existe", 84)
    );
}

#[tokio::test]
async fn clonar_emite_progreso_y_respeta_la_cancelacion() {
    let sb = Sandbox::new();
    let origin = sb.path("origin");
    std::fs::create_dir(&origin).unwrap();
    sb.init(&origin).await;
    sb.commit_file(&origin, "ñandú ✨.txt", "1\n", "init").await;
    sb.sh(&origin, &["branch", "dev"]).await;

    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let l = lines.clone();
    let ctx = Ctx::with_sink(Arc::new(move |x| l.lock().unwrap().push(x)));
    let factory = GitRepositoryFactory::new(sb.git.clone());
    let target = factory.join_path(sb.root(), "clon");
    let req = CloneRequest {
        url: origin.clone(),
        path: target.clone(),
        branch: Some("dev".into()),
        depth: None,
        skip_lfs: false,
        ..Default::default()
    };
    factory.clone_repo(req.clone(), &ctx).await.expect("clone");
    assert!(
        lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("Cloning into")),
        "{:?}",
        lines.lock().unwrap()
    );
    let st = GitWorkingTree::new(sb.git.clone())
        .status(&target)
        .await
        .unwrap();
    assert_eq!(st.branch.as_deref(), Some("dev"));
    assert!(Path::new(&target).join("ñandú ✨.txt").exists());

    let e = factory
        .clone_repo(req.clone(), &Ctx::default())
        .await
        .unwrap_err();
    assert_eq!(e.code, "git.already-exists");

    let cancelled = Ctx::default();
    cancelled.cancel();
    let e = factory
        .clone_repo(
            CloneRequest {
                path: sb.path("otro"),
                ..req.clone()
            },
            &cancelled,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "git.cancelled");
    let e = factory
        .clone_repo(
            CloneRequest {
                path: sb.path("x"),
                branch: Some("-x".into()),
                ..req
            },
            &Ctx::default(),
        )
        .await;
    assert_eq!(e.unwrap_err().code, "vc.invalid-ref");
}

#[tokio::test]
async fn texto_del_repositorio_para_la_ia() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "código.rs", "fn main() {}\n", "feat: código")
        .await;
    let text = GitRepoTextSource::new(sb.git.clone());
    assert_eq!(
        text.file_content(dir, "código.rs").await.unwrap(),
        "fn main() {}\n"
    );
    assert_eq!(
        text.file_content(dir, "../fuera.txt")
            .await
            .unwrap_err()
            .code,
        "vc.path-outside-repo"
    );
    assert_eq!(
        text.file_content(dir, "no-existe.rs")
            .await
            .unwrap_err()
            .code,
        "vc.file-not-found"
    );
    let patch = text.commit_patch(dir, "HEAD").await.unwrap();
    assert!(
        patch.contains("feat: código") && patch.contains("+fn main() {}"),
        "{patch}"
    );
    assert_eq!(
        text.commit_patch(dir, "--output=x").await.unwrap_err().code,
        "vc.invalid-ref"
    );
    write(dir, "código.rs", "fn main() { println!(\"hola\"); }\n");
    assert!(text.unstaged_diff(dir).await.unwrap().contains("println"));
    assert_eq!(text.staged_diff(dir).await.unwrap(), "");
    write(dir, "nuevo.rs", "// nuevo\n");
    let status = text.working_tree_status(dir).await.unwrap();
    assert!(status.starts_with("## "), "{status}");
    assert!(
        status.contains(" M código.rs") || status.contains(" M \"c"),
        "{status}"
    );
    assert!(status.contains("?? nuevo.rs"), "{status}");
    // Un directorio sin ignorar (p. ej. `node_modules/`) sale como una sola línea, no archivo a archivo.
    std::fs::create_dir_all(Path::new(dir).join("node_modules/pkg")).unwrap();
    write(dir, "node_modules/pkg/index.js", "x\n");
    write(dir, "node_modules/pkg/util.js", "y\n");
    let status = text.working_tree_status(dir).await.unwrap();
    assert!(
        status.contains("?? node_modules/\n") || status.ends_with("?? node_modules/"),
        "{status}"
    );
    assert!(!status.contains("index.js"), "{status}");
}

#[tokio::test]
async fn f_12_7_contexto_del_repositorio_para_chat_ramas_commits_y_conflictos() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "a.txt", "base\n", "init").await;
    sb.sh(dir, &["branch", "feature/x"]).await;
    sb.sh(dir, &["switch", "-q", "feature/x"]).await;
    sb.commit_file(dir, "a.txt", "base\nfeature\n", "feat: rama")
        .await;
    sb.sh(dir, &["switch", "-q", "main"]).await;
    sb.commit_file(dir, "a.txt", "base\nmain\n", "fix: main")
        .await;

    let text = GitRepoTextSource::new(sb.git.clone());
    assert_eq!(text.current_branch(dir).await.unwrap(), "main");
    let commits = text.recent_commits(dir).await.unwrap();
    assert!(
        commits.contains("fix: main") && commits.contains("init"),
        "{commits}"
    );
    sb.sh(dir, &["switch", "-q", "feature/x"]).await;
    assert!(
        text.recent_commits(dir)
            .await
            .unwrap()
            .contains("feat: rama")
    );
    sb.sh(dir, &["switch", "-q", "main"]).await;
    let diff = text.branch_diff(dir, "main", "feature/x").await.unwrap();
    assert!(diff.contains("+feature"), "{diff}");
    assert_eq!(
        text.branch_diff(dir, "--salida", "feature/x")
            .await
            .unwrap_err()
            .code,
        "vc.invalid-ref"
    );
    assert!(text.conflicted_files(dir).await.unwrap().is_empty());

    // F-12.4: solo los commits de feature/x respecto a main, con hash corto.
    let range = text
        .commits_between(dir, "main", "feature/x")
        .await
        .unwrap();
    assert!(range.iter().any(|c| c.contains("feat: rama")), "{range:?}");
    assert!(!range.iter().any(|c| c.contains("fix: main")), "{range:?}");
    assert_eq!(
        text.commits_between(dir, "--x", "feature/x")
            .await
            .unwrap_err()
            .code,
        "vc.invalid-ref"
    );

    // F-12.3: mensaje, autor, fecha y archivos del commit.
    let meta = text.commit_context(dir, "feature/x").await.unwrap();
    assert_eq!(meta.summary, "feat: rama");
    assert!(!meta.author.is_empty() && !meta.date.is_empty());
    assert!(
        meta.files.iter().any(|f| f.contains("a.txt")),
        "{:?}",
        meta.files
    );
    assert_eq!(
        text.commit_context(dir, "--output=x")
            .await
            .unwrap_err()
            .code,
        "vc.invalid-ref"
    );

    // Un merge que choca deja el archivo sin resolver: el chat lo adjunta con sus marcadores.
    let _ = sb.git.exec(dir, &git_args!["merge", "feature/x"]).await;
    assert_eq!(
        text.conflicted_files(dir).await.unwrap(),
        vec!["a.txt".to_string()]
    );
    let content = text.file_content(dir, "a.txt").await.unwrap();
    assert!(
        content.contains("<<<<<<<") && content.contains(">>>>>>>"),
        "{content}"
    );
}

/// #370: crear rama y worktree es una sola operación (`worktree add -b`). Si el worktree
/// falla, git deja la rama creada: el adaptador la borra para no dejarla huérfana.
#[tokio::test]
async fn i370_rama_nueva_en_worktree_sin_rama_huerfana_si_falla() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    let wt = GitWorktrees::new(sb.git.clone());
    let branch_exists = |name: &'static str| {
        let git = sb.git.clone();
        let dir = dir.to_string();
        async move {
            git.exec(&dir, &git_args!["branch", "--list", name])
                .await
                .unwrap()
                .trim()
                .ends_with(name)
        }
    };

    // Carpeta ocupada: falla y no queda la rama.
    let occupied = sb.path("app.worktrees/ocupada");
    std::fs::create_dir_all(&occupied).unwrap();
    write(&occupied, "a.txt", "x\n");
    assert!(
        wt.add(dir, &occupied, "main", Some("feature/x"))
            .await
            .is_err()
    );
    assert!(!branch_exists("feature/x").await, "rama huérfana");

    // Una rama que ya existía no se borra aunque el worktree falle.
    sb.sh(dir, &["branch", "feature/previa"]).await;
    assert!(
        wt.add(dir, &occupied, "main", Some("feature/previa"))
            .await
            .is_err()
    );
    assert!(branch_exists("feature/previa").await);

    // Bien: rama y worktree en una sola operación; el principal sigue en main.
    let path = sb.path("app.worktrees/feature-x");
    wt.add(dir, &path, "main", Some("feature/x"))
        .await
        .expect("rama nueva en worktree");
    let list = wt.list(dir).await.unwrap();
    assert_eq!(list[0].branch.as_deref(), Some("main"));
    assert!(
        list.iter()
            .any(|w| w.branch.as_deref() == Some("feature/x"))
    );
}

#[tokio::test]
async fn worktrees_listar_crear_bloquear_borrar_y_limpiar_huerfanos() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    sb.sh(dir, &["branch", "feature/x"]).await;

    let wt = GitWorktrees::new(sb.git.clone());
    let list = wt.list(dir).await.expect("list");
    assert_eq!(list.len(), 1);
    assert!(list[0].is_main);
    assert_eq!(list[0].branch.as_deref(), Some("main"));

    let missing = sb.path("app.worktrees/feature-x");
    assert_eq!(
        wt.path_state(&missing).await.unwrap(),
        WorktreePathState::Missing
    );
    let empty = sb.path("vacia");
    std::fs::create_dir(&empty).unwrap();
    assert_eq!(
        wt.path_state(&empty).await.unwrap(),
        WorktreePathState::Empty
    );
    write(&empty, "a.txt", "x\n");
    assert_eq!(
        wt.path_state(&empty).await.unwrap(),
        WorktreePathState::Occupied
    );
    assert_eq!(
        wt.add(dir, &empty, "main", None).await.unwrap_err().code,
        "git.already-exists"
    );

    wt.add(dir, &missing, "feature/x", None)
        .await
        .expect("add rama existente");
    let list = wt.list(dir).await.unwrap();
    assert_eq!(list.len(), 2);
    // git puede devolver la ruta con `/` aunque el sandbox use `\`; Path las equipara.
    assert_eq!(
        std::path::Path::new(&list[1].path),
        std::path::Path::new(&missing)
    );
    assert_eq!(list[1].branch.as_deref(), Some("feature/x"));
    assert!(!list[1].is_main && !list[1].is_detached);

    // rama nueva desde main
    let nueva = sb.path("app.worktrees/feature-nueva");
    wt.add(dir, &nueva, "main", Some("feature/nueva"))
        .await
        .expect("add rama nueva");
    let list = wt.list(dir).await.unwrap();
    assert!(
        list.iter()
            .any(|w| w.branch.as_deref() == Some("feature/nueva"))
    );

    // lock/unlock con motivo
    wt.lock(dir, &missing, Some("en pruebas"))
        .await
        .expect("lock");
    let locked = wt
        .list(dir)
        .await
        .unwrap()
        .into_iter()
        .find(|w| std::path::Path::new(&w.path) == std::path::Path::new(&missing))
        .unwrap();
    assert!(locked.is_locked);
    assert_eq!(locked.lock_reason.as_deref(), Some("en pruebas"));
    wt.unlock(dir, &missing).await.expect("unlock");
    assert!(
        !wt.list(dir)
            .await
            .unwrap()
            .into_iter()
            .find(|w| std::path::Path::new(&w.path) == std::path::Path::new(&missing))
            .unwrap()
            .is_locked
    );

    // dirty: sin force git lo rechaza; con force se elimina
    write(&missing, "sucio.txt", "x\n");
    assert_eq!(
        wt.remove(dir, &missing, false).await.unwrap_err().code,
        "git.failed"
    );
    wt.remove(dir, &missing, true).await.expect("remove force");

    // ramas mergeadas (la rama nueva no tiene commits propios)
    assert!(wt.is_branch_merged(dir, "feature/nueva").await.unwrap());
    wt.remove(dir, &nueva, false).await.expect("remove limpio");
    let branched = sb.path("app.worktrees/otra");
    wt.add(dir, &branched, "feature/nueva", None)
        .await
        .expect("add otra");
    write(&branched, "c.txt", "c\n");
    sb.sh(&branched, &["add", "--", "c.txt"]).await;
    sb.sh(&branched, &["commit", "-q", "-m", "avance"]).await;
    assert!(!wt.is_branch_merged(dir, "feature/nueva").await.unwrap());

    // huérfano: desaparece la carpeta del worktree y prune lo limpia
    std::fs::remove_dir_all(&branched).unwrap();
    let huerfano = wt
        .list(dir)
        .await
        .unwrap()
        .into_iter()
        .find(|w| std::path::Path::new(&w.path) == std::path::Path::new(&branched))
        .unwrap();
    assert!(huerfano.is_prunable, "{huerfano:?}");
    wt.prune(dir).await.expect("prune");
    let after = wt.list(dir).await.unwrap();
    assert!(
        after
            .iter()
            .all(|w| std::path::Path::new(&w.path) != std::path::Path::new(&branched))
    );
    assert_eq!(
        std::path::Path::new(&after[0].path),
        std::path::Path::new(&dir)
    );
}

#[tokio::test]
async fn autores_y_fechas_de_commit() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "a.txt", "1\n", "uno").await;
    let ana = sb
        .git
        .clone()
        .with_env("GIT_AUTHOR_NAME", "Ana")
        .with_env("GIT_AUTHOR_EMAIL", "ANA@x.com");
    write(dir, "a.txt", "2\n");
    ana.exec(dir, &git_args!["commit", "-q", "-am", "dos"])
        .await
        .unwrap();
    let ana2 = sb
        .git
        .clone()
        .with_env("GIT_AUTHOR_NAME", "Ana")
        .with_env("GIT_AUTHOR_EMAIL", "ana@x.com");
    write(dir, "a.txt", "3\n");
    ana2.exec(dir, &git_args!["commit", "-q", "-am", "tres"])
        .await
        .unwrap();

    let reader = GitHistoryReader::new(sb.git.clone());
    let authors = reader.authors(dir).await.unwrap();
    let a: Vec<_> = authors
        .iter()
        .map(|a| (a.name.as_str(), a.commits))
        .collect();
    assert_eq!(
        a,
        vec![("Ana", 2), ("Test", 1)],
        "agrupa por email sin distinguir mayúsculas"
    );

    let since = (chrono::Local::now() - chrono::Duration::days(7))
        .format("%Y-%m-%d")
        .to_string();
    let dates = reader.commit_dates(dir, Some("ana"), &since).await.unwrap();
    assert_eq!(dates.len(), 2);
    assert_eq!(
        dates[0].date,
        chrono::Local::now().format("%Y-%m-%d").to_string()
    );
}

#[tokio::test]
async fn f_17_1_size_coherente_y_gc_reduce_objetos_sueltos() {
    let sb = Sandbox::new();
    let repo = sb.path("optimizar");
    std::fs::create_dir(&repo).expect("repo dir");
    sb.init(&repo).await;

    let maintenance = GitRepositoryMaintenance::new(sb.git.clone());
    let empty = maintenance.size(&repo).await.expect("size vacío");
    assert_eq!(empty.total_bytes(), 0);
    assert_eq!(empty.loose_objects, 0);
    assert_eq!(empty.packs, 0);

    for i in 0..20 {
        sb.commit_file(
            &repo,
            &format!("f{i}.txt"),
            &format!("contenido {i}\n"),
            &format!("c{i}"),
        )
        .await;
    }

    let before = maintenance.size(&repo).await.expect("size antes");
    assert!(
        before.loose_objects > 0,
        "git deja objetos sueltos tras commitear"
    );
    assert!(before.total_bytes() > 0);

    let progress = Arc::new(Mutex::new(Vec::<String>::new()));
    let p = progress.clone();
    maintenance
        .optimize(
            &repo,
            false,
            Some(Arc::new(move |line| p.lock().unwrap().push(line))),
            None,
        )
        .await
        .expect("gc");
    assert!(
        !progress.lock().unwrap().is_empty(),
        "el comando reporta progreso"
    );

    let after = maintenance.size(&repo).await.expect("size después");
    assert_eq!(after.loose_objects, 0, "gc empaqueta todos los sueltos");
    assert!(after.in_pack > 0);
    assert!(
        after.total_bytes() <= before.total_bytes(),
        "gc no debe hacer crecer el repositorio"
    );

    maintenance
        .optimize(&repo, true, None, None)
        .await
        .expect("gc --aggressive");
    let aggressive = maintenance.size(&repo).await.expect("size agresivo");
    assert!(aggressive.total_bytes() <= after.total_bytes());

    let e = maintenance.size(sb.root()).await.unwrap_err();
    assert_eq!(e.code, "git.not-a-repository");
}

#[tokio::test]
async fn f_17_2_salud_detecta_ramas_remotas_obsoletas_y_worktrees_huerfanos() {
    let sb = Sandbox::new();
    let bare = sb.path("remoto.git");
    std::fs::create_dir(&bare).expect("bare");
    sb.sh(&bare, &["init", "-q", "--bare", "-b", "main"]).await;

    let repo = sb.path("salud");
    std::fs::create_dir(&repo).expect("repo");
    sb.init(&repo).await;
    sb.sh(&repo, &["remote", "add", "origin", &bare]).await;
    sb.commit_file(&repo, "a.txt", "1\n", "inicial").await;
    sb.sh(&repo, &["push", "-q", "origin", "main"]).await;

    // Rama que existió en el remoto y se borró fuera de este clon.
    sb.sh(&repo, &["checkout", "-q", "-b", "vieja"]).await;
    sb.commit_file(&repo, "b.txt", "2\n", "rama vieja").await;
    sb.sh(&repo, &["push", "-q", "-u", "origin", "vieja"]).await;
    sb.sh(&repo, &["checkout", "-q", "main"]).await;
    sb.sh(&bare, &["branch", "-D", "vieja"]).await;

    // Worktree huérfano: se crea y se borra su carpeta.
    let huerfano = sb.path("wt-huerfano");
    sb.sh(
        &repo,
        &["worktree", "add", "-q", "-b", "temporal", &huerfano, "main"],
    )
    .await;
    std::fs::remove_dir_all(&huerfano).expect("borrar carpeta del worktree");

    let maintenance = GitRepositoryMaintenance::new(sb.git.clone());
    assert_eq!(maintenance.remotes(&repo).await.unwrap(), ["origin"]);
    let stale = maintenance
        .stale_remote_branches(&repo)
        .await
        .expect("dry-run");
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert_eq!(stale[0].remote, "origin");
    assert_eq!(stale[0].branch, "vieja");
    assert_eq!(stale[0].full_name, "origin/vieja");

    let worktrees = GitWorktrees::new(sb.git.clone());
    let list = worktrees.list(&repo).await.expect("list worktrees");
    assert!(
        list.iter()
            .any(|w| w.is_prunable
                && std::path::Path::new(&w.path) == std::path::Path::new(&huerfano)),
        "{list:?}"
    );

    // `--dry-run` no toca las referencias; prune sí las elimina.
    let refs = sb
        .sh(
            &repo,
            &["for-each-ref", "--format=%(refname)", "refs/remotes"],
        )
        .await;
    assert!(refs.contains("refs/remotes/origin/vieja"), "{refs}");
    maintenance
        .prune_remote(&repo, "origin", None, None)
        .await
        .expect("prune remoto");
    assert!(
        maintenance
            .stale_remote_branches(&repo)
            .await
            .unwrap()
            .is_empty()
    );
    let refs = sb
        .sh(
            &repo,
            &["for-each-ref", "--format=%(refname)", "refs/remotes"],
        )
        .await;
    assert!(!refs.contains("refs/remotes/origin/vieja"), "{refs}");

    worktrees.prune(&repo).await.expect("prune worktrees");
    assert!(
        worktrees
            .list(&repo)
            .await
            .unwrap()
            .iter()
            .all(|w| !w.is_prunable)
    );
}

#[tokio::test]
async fn f_17_3_fsck_limpio_dangling_y_objeto_corrupto() {
    let sb = Sandbox::new();
    let repo = sb.root();
    sb.init(repo).await;
    sb.commit_file(repo, "a.txt", "1\n", "inicial").await;

    let maintenance = GitRepositoryMaintenance::new(sb.git.clone());
    let clean = maintenance
        .fsck(repo, None, None)
        .await
        .expect("fsck limpio");
    assert!(clean.ok(), "{clean:?}");
    assert!(clean.dangling.is_empty());
    assert!(clean.broken.is_empty());

    // Blob escrito pero no referenciado: fsck lo marca como dangling sin invalidar el repo.
    write(repo, "suelto.txt", "contenido suelto\n");
    let hash = sb
        .sh(repo, &["hash-object", "-w", "suelto.txt"])
        .await
        .trim()
        .to_string();
    let with_dangling = maintenance
        .fsck(repo, None, None)
        .await
        .expect("fsck dangling");
    assert!(with_dangling.ok(), "{with_dangling:?}");
    assert!(
        with_dangling.dangling.iter().any(|f| f.hash == hash),
        "{with_dangling:?}"
    );

    // Corromper el objeto suelto: fsck debe informar del problema, no devolver un error opaco.
    let object = std::path::Path::new(repo)
        .join(".git")
        .join("objects")
        .join(&hash[..2])
        .join(&hash[2..]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&object, std::fs::Permissions::from_mode(0o644))
            .expect("hacer escribible el objeto");
    }
    #[cfg(not(unix))]
    // En Windows solo existe el atributo de solo lectura: quitarlo es exactamente lo que hace falta.
    #[allow(clippy::permissions_set_readonly_false)]
    {
        let mut permissions = std::fs::metadata(&object)
            .expect("metadata del objeto")
            .permissions();
        permissions.set_readonly(false);
        std::fs::set_permissions(&object, permissions).expect("hacer escribible el objeto");
    }
    std::fs::write(&object, b"basura").expect("corromper objeto");
    let broken = maintenance.fsck(repo, None, None).await.expect("fsck roto");
    assert!(!broken.ok(), "{broken:?}");
    assert!(
        !broken.errors.is_empty() || !broken.broken.is_empty(),
        "{broken:?}"
    );
}

#[tokio::test]
async fn f_17_4_estado_y_ejecucion_del_mantenimiento() {
    let sb = Sandbox::new();
    let repo = sb.root();
    sb.init(repo).await;
    sb.commit_file(repo, "a.txt", "1\n", "inicial").await;

    let maintenance = GitRepositoryMaintenance::new(sb.git.clone());
    let status = maintenance
        .maintenance_status(repo)
        .await
        .expect("maintenance status");
    assert!(status.supported, "git moderno soporta maintenance");
    assert!(!status.enabled, "el sandbox no registra el repo");
    assert!(status.tasks.is_empty(), "{status:?}");

    // Con claves `maintenance.*` en la configuración, `git config --get-regexp` sale con 0.
    sb.sh(repo, &["config", "maintenance.auto", "false"]).await;
    sb.sh(repo, &["config", "maintenance.gc.schedule", "weekly"])
        .await;
    let configured = maintenance
        .maintenance_status(repo)
        .await
        .expect("maintenance status con configuración");
    assert!(!configured.enabled);
    assert_eq!(configured.tasks.len(), 1, "{configured:?}");

    let progress = Arc::new(Mutex::new(Vec::<String>::new()));
    let p = progress.clone();
    maintenance
        .maintenance_run(
            repo,
            Some(Arc::new(move |line| p.lock().unwrap().push(line))),
            None,
        )
        .await
        .expect("maintenance run");
}

/// Carpetas `.arka-trash-*` que quedan junto a `dir` (borrado diferido de #400).
fn trash_beside(dir: &str) -> Vec<String> {
    let parent = Path::new(dir).parent().expect("parent");
    std::fs::read_dir(parent)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(".arka-trash-"))
                .collect()
        })
        .unwrap_or_default()
}

/// #400: con miles de archivos ignorados (`node_modules/`, `target/`) `git worktree remove`
/// los borra uno a uno y la app parecía colgada. El worktree desaparece al instante (se aparta
/// la carpeta con un rename) y los archivos se borran después, sin bloquear la operación.
#[tokio::test]
async fn i400_eliminar_worktree_pesado_es_inmediato_y_limpia_la_carpeta_despues() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, ".gitignore", "node_modules/\n", "init")
        .await;
    let wt = GitWorktrees::new(sb.git.clone());
    let path = sb.path("app.worktrees/pesado");
    wt.add(dir, &path, "main", Some("feature/pesado"))
        .await
        .expect("add");
    for i in 0..50 {
        let d = Path::new(&path).join(format!("node_modules/pkg{i}"));
        std::fs::create_dir_all(&d).unwrap();
        for j in 0..20 {
            std::fs::write(d.join(format!("f{j}.js")), "x").unwrap();
        }
    }

    wt.remove(dir, &path, false).await.expect("remove limpio");

    assert!(!Path::new(&path).exists(), "la ruta queda libre al volver");
    assert!(
        wt.list(dir)
            .await
            .unwrap()
            .iter()
            .all(|w| Path::new(&w.path) != Path::new(&path))
    );
    // El borrado diferido termina y no deja basura junto al worktree.
    for _ in 0..100 {
        if trash_beside(&path).is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(trash_beside(&path), Vec::<String>::new());
    // La ruta se puede reutilizar enseguida.
    wt.add(dir, &path, "main", Some("feature/reuso"))
        .await
        .expect("reusar ruta");
}

/// #400: el atajo no se salta las reglas de git: un worktree bloqueado no se elimina y su
/// carpeta vuelve a su sitio intacta.
#[tokio::test]
async fn i400_si_git_rechaza_el_borrado_la_carpeta_vuelve_intacta() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    let wt = GitWorktrees::new(sb.git.clone());
    let path = sb.path("app.worktrees/bloqueado");
    wt.add(dir, &path, "main", Some("feature/b"))
        .await
        .expect("add");
    write(&path, "notas.txt", "importante\n");
    wt.lock(dir, &path, Some("no tocar")).await.expect("lock");

    assert!(wt.remove(dir, &path, true).await.is_err());

    assert_eq!(
        std::fs::read_to_string(Path::new(&path).join("notas.txt")).unwrap(),
        "importante\n"
    );
    assert!(trash_beside(&path).is_empty());
    assert!(
        wt.list(dir)
            .await
            .unwrap()
            .iter()
            .any(|w| Path::new(&w.path) == Path::new(&path) && w.is_locked)
    );
}

/// #400: sin `force`, un worktree con archivos sin seguimiento sigue rechazándose (como git).
#[tokio::test]
async fn i400_sin_force_no_se_aparta_un_worktree_con_cambios() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    sb.commit_file(dir, "f.txt", "1\n", "init").await;
    let wt = GitWorktrees::new(sb.git.clone());
    let path = sb.path("app.worktrees/sucio");
    wt.add(dir, &path, "main", Some("feature/s"))
        .await
        .expect("add");
    write(&path, "nuevo.txt", "sin commit\n");

    assert_eq!(
        wt.remove(dir, &path, false).await.unwrap_err().code,
        "git.failed"
    );
    assert!(Path::new(&path).join("nuevo.txt").exists());
    assert!(trash_beside(&path).is_empty());
}

/// En una rama huérfana HEAD no existe todavía: se ve el historial de las demás ramas.
#[tokio::test]
async fn f_02_1_en_una_rama_huerfana_se_ve_el_resto_del_historial() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    let reader = GitHistoryReader::new(sb.git.clone());
    let filter = HistoryFilterDto::default();
    assert!(reader.log(dir, &filter, 10).await.unwrap().is_empty());

    write(dir, "a.txt", "1\n");
    sb.sh(dir, &["add", "a.txt"]).await;
    sb.sh(dir, &["commit", "-q", "-m", "uno"]).await;
    sb.sh(dir, &["checkout", "-q", "--orphan", "nueva"]).await;
    let log = reader.log(dir, &filter, 10).await.unwrap();
    assert_eq!(log.len(), 1);
}

/// Un archivo renombrado se enseña como renombrado, no como nuevo entero.
#[tokio::test]
async fn f_02_4_el_diff_de_un_archivo_renombrado_parte_del_original() {
    let sb = Sandbox::new();
    let dir = sb.root();
    sb.init(dir).await;
    let body: String = (1..=20).map(|n| format!("linea {n}\n")).collect();
    write(dir, "viejo.txt", &body);
    sb.sh(dir, &["add", "-A"]).await;
    sb.sh(dir, &["commit", "-q", "-m", "uno"]).await;
    sb.sh(dir, &["mv", "viejo.txt", "nuevo.txt"]).await;
    write(dir, "nuevo.txt", &format!("{body}final\n"));
    write(dir, "otro.txt", "otro\n");
    sb.sh(dir, &["add", "-A"]).await;
    sb.sh(dir, &["commit", "-q", "-m", "dos"]).await;

    let reader = GitHistoryReader::new(sb.git.clone());
    let shown = reader
        .commit_file_diff(dir, "HEAD", "nuevo.txt")
        .await
        .unwrap();
    let against = reader
        .commit_file_diff_at(dir, "HEAD", "nuevo.txt", Some("HEAD~1"))
        .await
        .unwrap();
    for diff in [shown, against] {
        assert!(diff.contains("rename from viejo.txt"), "{diff}");
        assert!(diff.contains("+final"), "{diff}");
        assert!(!diff.contains("+linea 1\n"), "{diff}");
        assert!(!diff.contains("otro"), "{diff}");
    }
    // Uno realmente nuevo sigue siéndolo.
    let new = reader
        .commit_file_diff(dir, "HEAD", "otro.txt")
        .await
        .unwrap();
    assert!(new.contains("new file mode"), "{new}");
}
