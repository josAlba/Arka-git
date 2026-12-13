//! `arka-bench`: mide las operaciones de Arka sobre repositorios reales.
//!
//! Cada escenario pasa por el mismo camino que la app (handlers de `arka-core` + adaptadores de
//! `arka-infra`) y se compara con los **mismos comandos de git** ejecutados en secuencia con
//! `std::process::Command`, sin parseo ni layout: la diferencia es el coste propio de Arka
//! (parseo, grafo, DTOs y concurrencia). Uso: `scripts/bench.sh` o `arka-bench --help`.

use std::future::Future;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arka_bench::{
    Options, ScenarioResult, Summary, markdown_table, parse_args, pick_biggest_commit,
};
use arka_contract::{HistoryFilterDto, VcCommitDetail, VcHistory, VcStatus};
use arka_core::memory::application::ports::BackgroundIndexer;
use arka_core::shared::{Ctx, Handler};
use arka_core::version_control::application::handlers::{
    CommitDetailQueryHandler, HistoryQueryHandler, StatusQueryHandler,
};
use arka_core::version_control::application::ports::{BranchGateway, TagGateway};
use arka_core::workspace::application::ports::RepositoryInspector;
use arka_infra::memory::{BlockingMemoryStore, MemoryIndexer, MemoryRepoSource, SqliteMemoryStore};
// Formatos reales de los adaptadores: la línea base pide a git exactamente lo mismo.
use arka_infra::git::parsers::{BRANCH_FORMAT, DETAIL_FORMAT, LOG_FORMAT, TAG_LIST_FORMAT};
use arka_infra::{
    GitBranches, GitHistoryReader, GitRepositoryInspector, GitRunner, GitTags, GitWorkingTree,
};

/// Tamaño de página del historial en la UI.
const PAGE: u32 = 100;

/// Desactiva el commit-graph por entorno (equivale a un clon recién hecho sin mantenimiento).
const NO_COMMIT_GRAPH: [(&str, &str); 3] = [
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "core.commitGraph"),
    ("GIT_CONFIG_VALUE_0", "false"),
];

/// Mismos argumentos y entorno que añade `GitRunner` a cada llamada.
fn git(repo: &str, args: &[&str]) -> String {
    git_env(repo, args, &[])
}

fn git_env(repo: &str, args: &[&str], env: &[(&str, &str)]) -> String {
    let out = Command::new("git")
        .args(["-c", "core.quotepath=false", "-c", "color.ui=false"])
        .args(args)
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .expect("no se pudo lanzar git");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Ejecuta en secuencia una lista de comandos de git (línea base).
fn run_baseline(repo: &str, cmds: &[Vec<String>], env: &[(&str, &str)]) {
    for c in cmds {
        let args: Vec<&str> = c.iter().map(String::as_str).collect();
        std::hint::black_box(git_env(repo, &args, env));
    }
}

fn cmds(list: &[&[&str]]) -> Vec<Vec<String>> {
    list.iter()
        .map(|c| c.iter().map(|s| s.to_string()).collect())
        .collect()
}

fn describe(cmds: &[Vec<String>]) -> String {
    cmds.iter()
        .map(|c| format!("git {}", c.join(" ")))
        .collect::<Vec<_>>()
        .join(" && ")
}

async fn time_async<F, Fut>(warmup: usize, runs: usize, mut f: F) -> Summary
where
    F: FnMut() -> Fut,
    Fut: Future<Output = ()>,
{
    for _ in 0..warmup {
        f().await;
    }
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        f().await;
        samples.push(t.elapsed());
    }
    Summary::from_samples(&samples).expect("al menos una medición")
}

fn time_sync(warmup: usize, runs: usize, mut f: impl FnMut()) -> Summary {
    for _ in 0..warmup {
        f();
    }
    let samples: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed()
        })
        .collect();
    Summary::from_samples(&samples).expect("al menos una medición")
}

struct Bench<'a> {
    opts: &'a Options,
    repo: String,
    name: String,
    results: Vec<ScenarioResult>,
}

impl Bench<'_> {
    async fn scenario<F, Fut>(&mut self, scenario: &str, baseline: Vec<Vec<String>>, f: F)
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = ()>,
    {
        self.scenario_env(scenario, baseline, &[], f).await
    }

    /// Como `scenario`, con variables de entorno extra para la línea base de git.
    async fn scenario_env<F, Fut>(
        &mut self,
        scenario: &str,
        baseline: Vec<Vec<String>>,
        env: &[(&str, &str)],
        f: F,
    ) where
        F: FnMut() -> Fut,
        Fut: Future<Output = ()>,
    {
        let (w, n) = (self.opts.warmup, self.opts.iterations);
        let arka = time_async(w, n, f).await;
        let git = (!baseline.is_empty())
            .then(|| time_sync(w, n, || run_baseline(&self.repo, &baseline, env)));
        self.push(scenario, describe(&baseline), Some(arka), git);
    }

    fn push(
        &mut self,
        scenario: &str,
        baseline_cmd: String,
        arka: Option<Summary>,
        git: Option<Summary>,
    ) {
        eprintln!(
            "  {:<40} Arka {:>10}   git {:>10}",
            scenario,
            arka.as_ref()
                .map_or("—".to_string(), |a| arka_bench::format_ms(a.median_ms)),
            git.as_ref()
                .map_or("—".to_string(), |g| arka_bench::format_ms(g.median_ms))
        );
        self.results.push(ScenarioResult {
            repo: self.name.clone(),
            scenario: scenario.to_string(),
            baseline_cmd,
            arka,
            git,
        });
    }
}

fn repo_facts(repo: &str) -> serde_json::Value {
    let count = |args: &[&str]| git(repo, args).lines().count();
    serde_json::json!({
        "commits": git(repo, &["rev-list", "--count", "--all"]).trim().parse::<u64>().unwrap_or(0),
        "tracked_files": count(&["ls-files"]),
        "branches": count(&["for-each-ref", "refs/heads", "refs/remotes"]),
        "tags": count(&["for-each-ref", "refs/tags"]),
        "head": git(repo, &["rev-parse", "HEAD"]).trim(),
    })
}

async fn bench_repo(opts: &Options, repo: &str) -> (Vec<ScenarioResult>, serde_json::Value) {
    let name = Path::new(repo)
        .file_name()
        .map_or(repo.to_string(), |n| n.to_string_lossy().into_owned());
    let facts = repo_facts(repo);
    eprintln!("== {name} ({facts})");
    let runner = GitRunner::new();
    let reader = Arc::new(GitHistoryReader::new(runner.clone()));
    let mut b = Bench {
        opts,
        repo: repo.to_string(),
        name,
        results: Vec::new(),
    };
    let ctx = &Ctx::default();

    // 1. Abrir repositorio: inspección + instantánea de la tarjeta (rama, sucios, actividad).
    let inspector = &GitRepositoryInspector::new(runner.clone());
    b.scenario(
        "Abrir repo (inspect + snapshot)",
        cmds(&[
            &["rev-parse", "--show-toplevel"],
            &[
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                "--untracked-files=normal",
            ],
            &["log", "-1", "--format=%s%x1f%aI%x1f%an"],
            &[
                "log",
                "--all",
                "--since=84.days",
                "--format=%ad",
                "--date=format-local:%Y-%m-%d",
            ],
        ]),
        || async move {
            inspector.inspect(repo).await.expect("inspect");
            std::hint::black_box(inspector.snapshot(repo).await.expect("snapshot"));
        },
    )
    .await;

    // 2. Historial: primera página del grafo (handler nuevo = sin caché, como al abrir).
    let log_cmd = |skip: u32, count: u32| -> Vec<String> {
        let mut c: Vec<String> = [
            "log",
            "--topo-order",
            &format!("--format={LOG_FORMAT}"),
            &format!("--max-count={count}"),
            "--decorate=short",
            "--decorate-refs-exclude=refs/stash",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        if skip > 0 {
            c.push(format!("--skip={skip}"));
        }
        c.extend(["--branches", "--remotes", "--tags", "HEAD", "--"].map(String::from));
        c
    };
    let marks = cmds(&[
        &["remote"],
        &["rev-list", "@{upstream}..HEAD", "--"],
        &["rev-list", "HEAD..@{upstream}", "--"],
    ]);
    let mut first = vec![log_cmd(0, PAGE + 1)];
    first.extend(marks);
    // Igual, pero sin commit-graph (clon recién hecho, sin `gc`/mantenimiento): `--topo-order`
    // tiene que recorrer toda la historia antes de emitir la primera fila.
    let cold = Arc::new(GitHistoryReader::new({
        let mut r = GitRunner::new();
        for (k, v) in NO_COMMIT_GRAPH {
            r = r.with_env(k, v);
        }
        r
    }));
    b.scenario_env(
        "Historial: 1.ª página sin commit-graph",
        first.clone(),
        &NO_COMMIT_GRAPH,
        || {
            let reader = cold.clone();
            async move {
                let h = HistoryQueryHandler::new(reader);
                let page = h
                    .handle(
                        VcHistory {
                            repo: repo.into(),
                            filter: HistoryFilterDto::default(),
                            skip: 0,
                            limit: PAGE,
                        },
                        ctx,
                    )
                    .await
                    .expect("history");
                std::hint::black_box(page);
            }
        },
    )
    .await;
    b.scenario(
        "Historial: 1.ª página (100 commits + grafo)",
        first.clone(),
        || {
            let reader = reader.clone();
            async move {
                let h = HistoryQueryHandler::new(reader);
                let page = h
                    .handle(
                        VcHistory {
                            repo: repo.into(),
                            filter: HistoryFilterDto::default(),
                            skip: 0,
                            limit: PAGE,
                        },
                        ctx,
                    )
                    .await
                    .expect("history");
                std::hint::black_box(page);
            }
        },
    )
    .await;

    // 3. Historial: scroll hasta N commits de 100 en 100 (caché de prefijo de F-02.1).
    let n = opts.history_commits;
    // Línea base: las mismas páginas que pide el handler (la 1.ª lee una fila de sonda y las
    // siguientes continúan tras ella con `--skip`).
    let mut scroll = first.clone();
    scroll.extend((1..n.div_ceil(PAGE)).map(|k| log_cmd(k * PAGE + 1, PAGE)));
    b.scenario(&format!("Historial: scroll a {n} commits"), scroll, || {
        let reader = reader.clone();
        async move {
            let h = HistoryQueryHandler::new(reader);
            let mut skip = 0;
            while skip < n {
                let page = h
                    .handle(
                        VcHistory {
                            repo: repo.into(),
                            filter: HistoryFilterDto::default(),
                            skip,
                            limit: PAGE,
                        },
                        ctx,
                    )
                    .await
                    .expect("history page");
                skip += PAGE;
                if !page.has_more {
                    break;
                }
            }
        }
    })
    .await;

    // Referencia informativa: los N commits de una sola vez con git (sin paginar).
    let at_once = vec![log_cmd(0, n)];
    let once = time_sync(opts.warmup, opts.iterations, || {
        run_baseline(repo, &at_once, &[])
    });
    b.push(
        &format!("Ref.: `git log` {n} commits de una vez"),
        describe(&at_once),
        None,
        Some(once),
    );

    // Referencia informativa: la misma 1.ª página partiendo solo de HEAD. Con tags antiguos,
    // `--topo-order` desde `--tags` obliga a recorrer casi toda la historia.
    let head_only = cmds(&[&[
        "log",
        "--topo-order",
        &format!("--format={LOG_FORMAT}"),
        "--max-count=101",
        "--decorate=short",
        "HEAD",
        "--",
    ]]);
    let head = time_sync(opts.warmup, opts.iterations, || {
        run_baseline(repo, &head_only, &[])
    });
    b.push(
        "Ref.: `git log --topo-order` 100 filas solo desde HEAD",
        describe(&head_only),
        None,
        Some(head),
    );

    // Referencia informativa: el grafo ASCII del propio git para las mismas 100 filas.
    let git_graph = cmds(&[&[
        "log",
        "--graph",
        "--oneline",
        "--decorate",
        "-n",
        "100",
        "--branches",
        "--remotes",
        "--tags",
        "HEAD",
    ]]);
    let graph = time_sync(opts.warmup, opts.iterations, || {
        run_baseline(repo, &git_graph, &[])
    });
    b.push(
        "Ref.: `git log --graph` 100 filas",
        describe(&git_graph),
        None,
        Some(graph),
    );

    // 4. Status del árbol de trabajo (todos los no rastreados, como la vista Cambios).
    let status = &StatusQueryHandler::new(Arc::new(GitWorkingTree::new(runner.clone())));
    b.scenario(
        "Status (árbol completo)",
        cmds(&[
            &[
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                "--untracked-files=all",
            ],
            &["rev-parse", "--absolute-git-dir"],
        ]),
        || async move {
            std::hint::black_box(
                status
                    .handle(VcStatus { repo: repo.into() }, ctx)
                    .await
                    .expect("status"),
            );
        },
    )
    .await;

    // 5. Detalle (archivos + numstat) del commit con más archivos entre los 2000 últimos.
    let log = git(
        repo,
        &[
            "log",
            "-n",
            "2000",
            "--no-merges",
            "--format=%x1e%H",
            "--name-only",
            "--no-renames",
            "HEAD",
        ],
    );
    if let Some((hash, files)) = pick_biggest_commit(&log) {
        let detail = &CommitDetailQueryHandler::new(reader.clone());
        let short: String = hash.chars().take(10).collect();
        let base = [
            "diff-tree",
            "--no-commit-id",
            "-r",
            "-M",
            "--root",
            "-z",
            "--diff-merges=first-parent",
        ];
        let with = |flag: &str| -> Vec<String> {
            base.iter()
                .copied()
                .chain([flag, hash.as_str()])
                .map(str::to_string)
                .collect()
        };
        let baseline = vec![
            cmds(&[&[
                "show",
                "-s",
                &format!("--format={DETAIL_FORMAT}"),
                &hash,
                "--",
            ]])
            .remove(0),
            with("--name-status"),
            with("--numstat"),
        ];
        let hash_ref = &hash;
        b.scenario(
            &format!("Diff de commit grande ({short}, {files} archivos)"),
            baseline,
            || async move {
                std::hint::black_box(
                    detail
                        .handle(
                            VcCommitDetail {
                                repo: repo.into(),
                                hash: hash_ref.clone(),
                                parent: None,
                            },
                            ctx,
                        )
                        .await
                        .expect("commit detail"),
                );
            },
        )
        .await;
    }

    // 6. Ramas (locales + remotas) y tags.
    let branches = &GitBranches::new(runner.clone());
    let tags = &GitTags::new(runner.clone());
    b.scenario(
        "Ramas + tags",
        cmds(&[
            &["remote", "-v"],
            &[
                "for-each-ref",
                &format!("--format={BRANCH_FORMAT}"),
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
            &[
                "for-each-ref",
                &format!("--format={TAG_LIST_FORMAT}"),
                "refs/tags",
            ],
        ]),
        || async move {
            std::hint::black_box(branches.list(repo).await.expect("branches"));
            std::hint::black_box(tags.list(repo).await.expect("tags"));
        },
    )
    .await;

    // 7. Memoria (F-21): indexación completa en un almacén vacío e incremental tras ella.
    if !opts.skip_memory {
        bench_memory(&mut b, &runner).await;
    }
    (b.results, facts)
}

/// Espera a que termine la indexación en segundo plano y devuelve el mensaje final.
///
/// Se espera a que el hilo suelte el job (`busy`), no solo a `running == false`: el progreso ya
/// pasa a «idle» al publicar la instantánea, antes de cerrar la ejecución, y un `start` en ese
/// hueco se ignoraría.
async fn wait_index(indexer: &MemoryIndexer, repo: &str) -> String {
    loop {
        if !indexer.busy(repo)
            && let Some(p) = indexer.progress(repo)
        {
            assert_ne!(p.phase, "error", "indexación fallida: {:?}", p.message);
            return p.message.unwrap_or_default();
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn bench_memory(b: &mut Bench<'_>, runner: &GitRunner) {
    let repo = b.repo.clone();
    let home = std::env::var("HOME").unwrap_or_default();
    let runs = b.opts.memory_iterations;
    let (mut full, mut noop, mut one) = (Vec::new(), Vec::new(), Vec::new());
    let mut message = String::new();
    // Un .rs rastreado para simular la edición de un archivo en el incremental.
    let touched = git(&repo, &["ls-files", "*.rs"])
        .lines()
        .next()
        .map(str::to_string);
    for _ in 0..runs {
        // El índice de un repo grande ocupa GB: va junto a los clones y no en /tmp (tmpfs).
        let parent = Path::new(&repo).parent().unwrap_or(Path::new("."));
        let data = tempfile::Builder::new()
            .prefix(".arka-bench-memoria-")
            .tempdir_in(parent)
            .expect("tempdir");
        let store = SqliteMemoryStore::new(data.path(), home.clone()).expect("sqlite");
        let indexer = MemoryIndexer::new(
            Arc::new(BlockingMemoryStore::new(Arc::new(store))),
            Arc::new(MemoryRepoSource::new(runner.clone(), home.clone())),
            home.clone(),
        );
        let t = Instant::now();
        indexer.start(&repo, false).expect("start");
        message = wait_index(&indexer, &repo).await;
        full.push(t.elapsed());

        let t = Instant::now();
        indexer.start(&repo, true).expect("start");
        wait_index(&indexer, &repo).await;
        noop.push(t.elapsed());

        if let Some(file) = &touched {
            let path = Path::new(&repo).join(file);
            let original = std::fs::read(&path).expect("leer archivo");
            let mut edited = original.clone();
            edited.extend_from_slice(b"\n// arka-bench\n");
            std::fs::write(&path, &edited).expect("editar archivo");
            let t = Instant::now();
            indexer.start(&repo, true).expect("start");
            wait_index(&indexer, &repo).await;
            one.push(t.elapsed());
            std::fs::write(&path, &original).expect("restaurar archivo");
        }
    }
    eprintln!("  memoria: {message}");
    let none = String::new;
    let s = |v: &[Duration]| Summary::from_samples(v);
    if let Some(sum) = s(&full) {
        b.push(
            &format!("Memoria: indexación completa ({message})"),
            none(),
            Some(sum),
            None,
        );
    }
    if let Some(sum) = s(&noop) {
        b.push("Memoria: incremental sin cambios", none(), Some(sum), None);
    }
    if let Some(sum) = s(&one) {
        b.push(
            "Memoria: incremental, 1 archivo editado",
            none(),
            Some(sum),
            None,
        );
    }
}

#[tokio::main]
async fn main() {
    let opts = match parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };
    let mut all = Vec::new();
    let mut repos = serde_json::Map::new();
    for repo in &opts.repos {
        let (results, facts) = bench_repo(&opts, repo).await;
        // Por nombre y no por ruta: el JSON se publica y no debe llevar rutas locales.
        let name = Path::new(repo)
            .file_name()
            .map_or(repo.clone(), |n| n.to_string_lossy().into_owned());
        repos.insert(name, facts);
        all.extend(results);
    }
    println!("{}", markdown_table(&all));
    if let Some(path) = &opts.json {
        let doc = serde_json::json!({
            "iterations": opts.iterations,
            "warmup": opts.warmup,
            "history_commits": opts.history_commits,
            "memory_iterations": opts.memory_iterations,
            "git_version": git(".", &["--version"]).trim(),
            "repos": repos,
            "results": all,
        });
        std::fs::write(path, serde_json::to_string_pretty(&doc).expect("json"))
            .expect("escribir JSON");
    }
}
