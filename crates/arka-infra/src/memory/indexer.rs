//! F-21.3: indexación incremental en segundo plano, pausable y reanudable.
//!
//! El escritor publica una instantánea completa al final (nunca una revisión a medias). Si el
//! proceso se cierra, la instantánea anterior sigue siendo válida y la siguiente pasada reindexa
//! solo lo necesario.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arka_core::memory::application::ports::{
    BackgroundIndexer, MemoryStore, RepoSource, SourceFile,
};
use arka_core::memory::domain::rust::{SymbolRef, parse_markdown, parse_rust, resolve_refs};
use arka_core::memory::domain::types::{
    Confidence, Edge, EdgeKind, FileFingerprint, Gap, JobProgress, Node, Snapshot,
};
use arka_core::shared::ai::SecretsPolicy;
use arka_core::shared::{AppResult, DomainError};

use super::incremental::{ParseCache, content_hash};

/// Estado de indexación de un repositorio.
///
/// Nunca hay dos ejecuciones a la vez: `active` marca que un hilo está indexando y `cancel`
/// pertenece a esa ejecución; una petición durante la ejecución se encola en `rerun`.
struct Job {
    progress: JobProgress,
    cancel: Arc<AtomicBool>,
    active: bool,
    rerun: bool,
}

impl Job {
    fn new(repo: &str) -> Self {
        Self {
            progress: starting(repo),
            cancel: Arc::new(AtomicBool::new(false)),
            active: false,
            rerun: false,
        }
    }

    /// Prepara una ejecución nueva con su propio flag de cancelación: la pausa de una
    /// ejecución anterior no se pierde ni se hereda.
    fn begin(&mut self, repo: &str) {
        self.cancel = Arc::new(AtomicBool::new(false));
        self.active = true;
        self.rerun = false;
        self.progress = starting(repo);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

fn starting(repo: &str) -> JobProgress {
    JobProgress {
        repo: repo.into(),
        running: true,
        phase: "scanning".into(),
        progress: Some(1),
        message: Some("Preparando indexación".into()),
    }
}

/// Quién pide indexar: el usuario (arrancar/reanudar) o el vigía de archivos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    User,
    Watcher,
}

/// Silencio que espera el vigía antes de reindexar.
const WATCH_QUIET: Duration = Duration::from_millis(800);
/// Espera máxima del vigía sin eventos pendientes.
const WATCH_IDLE: Duration = Duration::from_secs(2);

/// F-21.3: debounce real. Dispara una vez cuando han pasado `quiet` sin eventos.
#[derive(Debug, Clone)]
struct Debouncer {
    quiet: Duration,
    last_event: Option<Instant>,
}

impl Debouncer {
    fn new(quiet: Duration) -> Self {
        Self {
            quiet,
            last_event: None,
        }
    }

    fn event(&mut self, now: Instant) {
        self.last_event = Some(now);
    }

    /// `true` una sola vez por ráfaga, cuando el silencio ya dura `quiet`.
    fn due(&mut self, now: Instant) -> bool {
        match self.last_event {
            Some(last) if now.saturating_duration_since(last) >= self.quiet => {
                self.last_event = None;
                true
            }
            _ => false,
        }
    }

    /// Cuánto esperar al siguiente evento antes de volver a comprobar.
    fn wait(&self, now: Instant) -> Duration {
        match self.last_event {
            Some(last) => self
                .quiet
                .saturating_sub(now.saturating_duration_since(last)),
            None => WATCH_IDLE,
        }
    }
}

/// F-21.33: aviso tras publicar una instantánea (p. ej. para revisar commits nuevos).
pub type IndexHook = Arc<dyn Fn(&str) + Send + Sync>;
type SharedHook = Arc<Mutex<Option<IndexHook>>>;
/// F-21.3: extracciones vigentes por repositorio (#324).
type SharedCaches = Arc<Mutex<HashMap<String, ParseCache>>>;

/// Coordinador de trabajos de indexación. Clonable y compartido por el contenedor.
pub struct MemoryIndexer {
    store: Arc<dyn MemoryStore>,
    source: Arc<dyn RepoSource>,
    home: String,
    jobs: Arc<Mutex<HashMap<String, Job>>>,
    watched: Mutex<BTreeSet<String>>,
    after_index: SharedHook,
    parsed: SharedCaches,
}

impl MemoryIndexer {
    pub fn new(
        store: Arc<dyn MemoryStore>,
        source: Arc<dyn RepoSource>,
        home: impl Into<String>,
    ) -> Self {
        Self {
            store,
            source,
            home: home.into(),
            jobs: Arc::new(Mutex::new(HashMap::new())),
            watched: Mutex::new(BTreeSet::new()),
            after_index: Arc::new(Mutex::new(None)),
            parsed: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// F-21.33: registra la acción que se ejecuta al terminar cada indexación correcta.
    pub fn set_after_index(&self, hook: IndexHook) {
        *self.after_index.lock().unwrap_or_else(|e| e.into_inner()) = Some(hook);
    }

    fn handle(&self) -> IndexerHandle {
        IndexerHandle {
            store: self.store.clone(),
            source: self.source.clone(),
            home: self.home.clone(),
            jobs: self.jobs.clone(),
            after_index: self.after_index.clone(),
            parsed: self.parsed.clone(),
        }
    }

    /// Reindexado pedido por un cambio en disco: se encola si ya hay uno en curso.
    pub fn reindex_on_change(&self, repo: &str) {
        self.handle().request(repo, Trigger::Watcher);
    }

    /// Hay un hilo indexando este repositorio (aunque esté terminando tras una pausa).
    pub fn busy(&self, repo: &str) -> bool {
        self.jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(repo)
            .is_some_and(|j| j.active)
    }

    /// Arranca un vigía con debounce que reindexa al cambiar archivos.
    fn watch_impl(&self, repo: &str) -> AppResult<()> {
        let path = std::path::PathBuf::from(repo);
        if !path.exists() {
            return Err(DomainError::new("memory.watch", "Ruta inexistente"));
        }
        {
            let mut watched = self.watched.lock().unwrap_or_else(|e| e.into_inner());
            if !watched.insert(repo.to_string()) {
                return Ok(());
            }
        }
        // #415: si el vigía no llega a crearse, el repo no queda marcado como vigilado (un
        // reintento posterior debe poder crearlo).
        let watcher = Self::create_watcher(&path).inspect_err(|_| {
            self.watched
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(repo);
        });
        let (mut watcher, rx) = watcher?;
        let repo = repo.to_string();
        let handle = self.handle();
        // notify puede informar rutas canónicas (p. ej. `/private/var` en macOS).
        let roots: Vec<std::path::PathBuf> = std::iter::once(path.clone())
            .chain(std::fs::canonicalize(&path).ok())
            .collect();
        let git = git_dir(&path);
        let gits: Vec<std::path::PathBuf> = std::iter::once(git.clone())
            .chain(std::fs::canonicalize(&git).ok())
            .collect();
        std::thread::spawn(move || {
            use notify::EventKind::{Create, Modify};
            use notify::{Watcher, event::ModifyKind};
            let mut debounce = Debouncer::new(WATCH_QUIET);
            loop {
                match rx.recv_timeout(debounce.wait(Instant::now())) {
                    Ok(event) => {
                        // Una carpeta nueva de primer nivel se vigila desde que aparece.
                        for p in &event.paths {
                            if matches!(event.kind, Create(_) | Modify(ModifyKind::Name(_)))
                                && p.parent().is_some_and(|dir| roots.iter().any(|r| r == dir))
                                && watched_dir(p)
                            {
                                let _ = watcher.watch(p, notify::RecursiveMode::Recursive);
                            }
                        }
                        if relevant_change(&roots, &gits, &event.paths) {
                            debounce.event(Instant::now());
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if debounce.due(Instant::now()) {
                    handle.request(&repo, Trigger::Watcher);
                }
            }
        });
        Ok(())
    }
}

impl MemoryIndexer {
    /// Crea el vigía de `path` ([`watch_targets`]) y el canal por el que llegan sus eventos.
    #[allow(clippy::type_complexity)]
    fn create_watcher(
        path: &std::path::Path,
    ) -> AppResult<(
        notify::RecommendedWatcher,
        std::sync::mpsc::Receiver<notify::Event>,
    )> {
        use notify::Watcher;
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            // Leer no es cambiar: en Linux llegan también las aperturas, y las del propio indexado
            // volverían a lanzarlo sin fin.
            if let Ok(event) = res
                && !matches!(event.kind, notify::EventKind::Access(_))
            {
                let _ = tx.send(event);
            }
        })
        .map_err(|e| DomainError::new("memory.watch", e.to_string()))?;
        for (i, (target, mode)) in watch_targets(path).into_iter().enumerate() {
            match watcher.watch(&target, mode) {
                // Una carpeta que desaparece entre medias no impide vigilar el resto.
                Err(_) if i > 0 && !target.exists() => {}
                result => result.map_err(|e| DomainError::new("memory.watch", e.to_string()))?,
            }
        }
        Ok((watcher, rx))
    }
}

/// F-21.33: carpeta de git del árbol de trabajo (`.git`, o la que apunta el archivo `.git` de un
/// worktree enlazado o un submódulo).
fn git_dir(root: &std::path::Path) -> std::path::PathBuf {
    let dot_git = root.join(".git");
    let linked = std::fs::read_to_string(&dot_git).ok().and_then(|text| {
        let target = text.strip_prefix("gitdir:")?.trim().to_string();
        Some(root.join(target))
    });
    linked.unwrap_or(dot_git)
}

/// Archivos de la carpeta de git que cambian cuando se mueve HEAD.
const HEAD_FILES: [&str; 2] = ["HEAD", "logs/HEAD"];

/// Carpeta de primer nivel que se vigila entera: las que el índice podría leer.
fn watched_dir(path: &std::path::Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    !name.starts_with('.')
        && !super::source::in_excluded_dir(&name)
        && path.symlink_metadata().is_ok_and(|m| m.is_dir())
}

/// Qué se vigila: la raíz, HEAD y cada carpeta que puede tener código. Las excluidas (`target/`,
/// `node_modules/`…) no gastan vigías del sistema, que en Linux son limitados y van por carpeta.
fn watch_targets(root: &std::path::Path) -> Vec<(std::path::PathBuf, notify::RecursiveMode)> {
    use notify::RecursiveMode::{NonRecursive, Recursive};
    let git = git_dir(root);
    let mut out = vec![(root.to_path_buf(), NonRecursive)];
    for dir in [git.join("logs"), git] {
        if dir.is_dir() {
            out.insert(1, (dir, NonRecursive));
        }
    }
    let mut dirs: Vec<_> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| watched_dir(p))
        .collect();
    dirs.sort();
    out.extend(dirs.into_iter().map(|p| (p, Recursive)));
    out
}

/// #415: un evento solo cuenta si toca algo que el índice podría ver; los cambios bajo `.git/`,
/// `target/`, `node_modules/`… (lo que excluye `list_files`) no reindexan. Un evento sin rutas
/// (p. ej. «reescanea») o fuera de las raíces conocidas se considera relevante.
fn relevant_change(
    roots: &[std::path::PathBuf],
    linked_git: &[std::path::PathBuf],
    paths: &[std::path::PathBuf],
) -> bool {
    if paths.is_empty() {
        return true;
    }
    let gits: Vec<std::path::PathBuf> = roots
        .iter()
        .map(|r| r.join(".git"))
        .chain(linked_git.iter().cloned())
        .collect();
    paths.iter().any(|p| {
        let in_git = gits.iter().find_map(|g| p.strip_prefix(g).ok());
        if let Some(rel) = in_git {
            return HEAD_FILES.iter().any(|f| rel == std::path::Path::new(f));
        }
        let Some(rel) = roots.iter().find_map(|r| p.strip_prefix(r).ok()) else {
            return true;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        !super::source::in_excluded_dir(&rel)
    })
}

/// Añade `Tests` inferidas para cada llamada desde un test, en una sola pasada (#325).
fn add_test_edges(nodes: &[Node], edges: &mut Vec<Edge>) {
    let tests: HashSet<&str> = nodes
        .iter()
        .filter(|n| n.kind.is_test())
        .map(|n| n.id.as_str())
        .collect();
    if tests.is_empty() {
        return;
    }
    let mut existing: HashSet<(&str, &str)> = edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Tests)
        .map(|e| (e.src.as_str(), e.dst.as_str()))
        .collect();
    let mut extra = Vec::new();
    for edge in edges.iter() {
        if edge.kind == EdgeKind::Calls
            && tests.contains(edge.src.as_str())
            && existing.insert((edge.src.as_str(), edge.dst.as_str()))
        {
            extra.push(Edge {
                src: edge.src.clone(),
                dst: edge.dst.clone(),
                kind: EdgeKind::Tests,
                confidence: Confidence::Inferred,
                weight: 2,
            });
        }
    }
    edges.extend(extra);
}

/// Hechos negativos por símbolo invocable, con los destinos de aristas indexados una vez (#325).
fn add_negative_facts(nodes: &[Node], edges: &[Edge], gaps: &mut Vec<Gap>) {
    let mut tested = HashSet::new();
    let mut consumed = HashSet::new();
    let mut documented = HashSet::new();
    for edge in edges {
        let dst = edge.dst.as_str();
        match edge.kind {
            EdgeKind::Tests => {
                tested.insert(dst);
            }
            EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Implements => {
                consumed.insert(dst);
            }
            EdgeKind::Documents => {
                documented.insert(dst);
            }
            _ => {}
        }
    }
    let mut count = 0;
    for node in nodes {
        if node.kind.is_test() || !node.kind.is_callable() {
            continue;
        }
        let id = node.id.as_str();
        let facts = [
            (tested.contains(id), "no tiene tests identificados"),
            (consumed.contains(id), "no tiene consumidores identificados"),
            (documented.contains(id), "no está documentado en ADR/README"),
        ];
        for (present, fact) in facts {
            if !present {
                gaps.push(Gap {
                    node: node.id.clone(),
                    fact: format!("`{}` {fact}", node.label),
                });
                count += 1;
            }
        }
        if count > 20_000 {
            break;
        }
    }
}

impl BackgroundIndexer for MemoryIndexer {
    fn start(&self, repo: &str, _incremental: bool) -> AppResult<()> {
        self.handle().request(repo, Trigger::User);
        Ok(())
    }

    fn pause(&self, repo: &str) -> AppResult<()> {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = jobs.get_mut(repo) {
            job.cancel.store(true, Ordering::SeqCst);
            job.rerun = false;
            job.progress.phase = "paused".into();
            job.progress.running = false;
            job.progress.message = Some("Pausada".into());
        }
        Ok(())
    }

    fn resume(&self, repo: &str) -> AppResult<()> {
        self.start(repo, true)
    }

    fn cancel(&self, repo: &str) -> AppResult<()> {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = jobs.get_mut(repo) {
            job.cancel.store(true, Ordering::SeqCst);
            job.rerun = false;
        }
        Ok(())
    }

    fn progress(&self, repo: &str) -> Option<JobProgress> {
        self.jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(repo)
            .map(|j| j.progress.clone())
    }

    fn running(&self, repo: &str) -> bool {
        self.progress(repo).map(|j| j.running).unwrap_or(false)
    }

    /// #338: sondea con `tokio::time::sleep` (no bloquea el worker) hasta 1 s.
    fn wait_stopped(&self, repo: &str) -> futures::future::BoxFuture<'static, ()> {
        let jobs = self.jobs.clone();
        let repo = repo.to_string();
        Box::pin(async move {
            let running = || {
                jobs.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&repo)
                    .is_some_and(|j| j.progress.running)
            };
            for _ in 0..50 {
                if !running() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
    }

    fn watch(&self, repo: &str) -> AppResult<()> {
        self.watch_impl(repo)
    }
}

/// Resultado de la fase de extracción.
#[derive(Default)]
struct Extracted {
    fingerprints: Vec<FileFingerprint>,
    nodes: Vec<Node>,
    refs: Vec<SymbolRef>,
    edges: Vec<Edge>,
}

/// Copia de los recursos compartidos para el hilo del indexador.
#[derive(Clone)]
struct IndexerHandle {
    store: Arc<dyn MemoryStore>,
    source: Arc<dyn RepoSource>,
    home: String,
    jobs: Arc<Mutex<HashMap<String, Job>>>,
    after_index: SharedHook,
    parsed: SharedCaches,
}

impl IndexerHandle {
    /// Arranca una ejecución, o la encola si ya hay una en curso para el repositorio.
    fn request(&self, repo: &str, trigger: Trigger) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        let job = jobs
            .entry(repo.to_string())
            .or_insert_with(|| Job::new(repo));
        if job.active {
            match trigger {
                // Reanudar mientras la ejecución pausada termina: se repite al acabar.
                Trigger::User if job.cancelled() => {
                    job.rerun = true;
                    job.progress = starting(repo);
                }
                Trigger::User => {}
                Trigger::Watcher => job.rerun |= !job.cancelled(),
            }
            return;
        }
        if trigger == Trigger::Watcher && job.progress.phase == "paused" {
            return;
        }
        job.begin(repo);
        drop(jobs);
        let handle = self.clone();
        let repo = repo.to_string();
        std::thread::spawn(move || handle.run_queue(repo));
    }

    /// Ejecuta y repite mientras haya peticiones encoladas; libera el repo al terminar.
    fn run_queue(&self, repo: String) {
        loop {
            self.run(repo.clone());
            let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = jobs.get_mut(&repo) else {
                return;
            };
            if !job.rerun {
                job.active = false;
                return;
            }
            job.begin(&repo);
        }
    }

    fn update(&self, repo: &str, phase: &str, progress: u8, message: Option<String>) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        // Una ejecución pausada no vuelve a marcar el job como en marcha.
        if let Some(job) = jobs.get_mut(repo).filter(|j| !j.cancelled()) {
            job.progress.phase = phase.into();
            job.progress.progress = Some(progress.min(100));
            job.progress.message = message;
            job.progress.running = phase != "idle" && phase != "error" && phase != "paused";
        }
    }

    fn finish(&self, repo: &str, phase: &str, message: Option<String>) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = jobs.get_mut(repo) {
            job.progress.phase = phase.into();
            job.progress.progress = Some(100);
            job.progress.message = message;
            job.progress.running = false;
        }
    }

    /// Flag de la ejecución en curso: como no hay dos a la vez, es siempre el de este hilo.
    fn cancelled(&self, repo: &str) -> bool {
        self.jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(repo)
            .map(|j| j.cancel.load(Ordering::SeqCst))
            .unwrap_or(true)
    }

    fn run(&self, repo: String) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let Ok(runtime) = runtime else { return };
        match runtime.block_on(self.index_once(&repo)) {
            Ok((files, symbols, edges)) => {
                self.finish(
                    &repo,
                    "idle",
                    Some(format!(
                        "{files} archivos · {symbols} símbolos · {edges} aristas"
                    )),
                );
                let hook = self
                    .after_index
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                if let Some(hook) = hook {
                    hook(&repo);
                }
            }
            Err(e) if e.code == "memory.cancelled" => {
                self.finish(&repo, "paused", Some("Indexación pausada".into()))
            }
            Err(e) => self.finish(&repo, "error", Some(e.message)),
        }
    }

    /// F-21.3: lee como mucho una vez cada archivo cambiado (hash y parseo del mismo buffer) y
    /// reutiliza la extracción de los que conservan su huella.
    async fn extract(
        &self,
        repo: &str,
        head: &str,
        files: &[SourceFile],
        policy: &SecretsPolicy,
        cache: &mut ParseCache,
    ) -> AppResult<Extracted> {
        let present = files.iter().map(|f| f.path.as_str()).collect();
        cache.retain(&present);
        cache.set_rev(head);
        let mut out = Extracted::default();
        let total = files.len().max(1);
        for (i, file) in files.iter().enumerate() {
            if self.cancelled(repo) {
                return Err(DomainError::new("memory.cancelled", "Indexación cancelada"));
            }
            if policy.is_denied_path(&file.path) {
                continue;
            }
            if cache.unchanged(file).is_none() {
                let Ok(raw) = self.source.read_text(repo, &file.path).await else {
                    continue;
                };
                let fingerprint = FileFingerprint {
                    path: file.path.clone(),
                    hash: content_hash(&raw),
                    size: file.size,
                    modified_ms: file.modified_ms,
                };
                if !cache.refresh(&fingerprint) {
                    let text = policy.scrub(&raw).text;
                    let parsed = if file.language == "markdown" || file.path.ends_with(".md") {
                        parse_markdown(&file.path, &text, head)
                    } else {
                        parse_rust(&file.path, &text, head)
                    };
                    cache.insert(fingerprint, parsed);
                }
            }
            let Some(cached) = cache.get(&file.path) else {
                continue;
            };
            out.fingerprints.push(cached.fingerprint.clone());
            out.nodes.extend(cached.parsed.nodes.iter().cloned());
            out.refs.extend(cached.parsed.refs.iter().cloned());
            out.edges.extend(cached.parsed.edges.iter().cloned());
            let pct = 5 + ((i + 1) * 55 / total) as u8;
            self.update(repo, "extracting", pct.min(60), Some(file.path.clone()));
        }
        Ok(out)
    }

    async fn index_once(&self, repo: &str) -> AppResult<(usize, usize, usize)> {
        let policy = SecretsPolicy::new(self.home.clone());
        self.update(repo, "scanning", 2, Some("Leyendo HEAD".into()));
        let head = self.source.head_rev(repo).await?;
        let dirty = self.source.is_dirty(repo).await.unwrap_or(false);
        let files = self.source.list_files(repo).await?;
        self.update(
            repo,
            "scanning",
            5,
            Some(format!("{} archivos", files.len())),
        );

        let mut cache = self
            .parsed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(repo)
            .unwrap_or_default();
        let extracted = self.extract(repo, &head, &files, &policy, &mut cache).await;
        // Cada entrada es coherente con su huella: se conserva aunque se cancele la pasada.
        self.parsed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(repo.to_string(), cache);
        let Extracted {
            fingerprints,
            nodes,
            refs,
            mut edges,
        } = extracted?;
        if self.cancelled(repo) {
            return Err(DomainError::new("memory.cancelled", "Indexación cancelada"));
        }
        self.update(repo, "linking", 70, Some("Resolviendo relaciones".into()));
        let (mut resolved, mut gaps) = resolve_refs(&nodes, &refs);
        edges.append(&mut resolved);
        add_test_edges(&nodes, &mut edges);
        add_negative_facts(&nodes, &edges, &mut gaps);

        let snapshot = Snapshot {
            repo_id: String::new(),
            rev: head,
            worktree_id: String::new(),
            dirty,
            indexed_at: String::new(),
            files: fingerprints,
            nodes,
            edges,
            gaps,
        };
        if self.cancelled(repo) {
            return Err(DomainError::new("memory.cancelled", "Indexación cancelada"));
        }
        self.update(
            repo,
            "persisting",
            90,
            Some("Publicando instantánea".into()),
        );
        self.store.save_snapshot(repo, &snapshot).await?;
        self.update(repo, "idle", 100, Some("Índice actualizado".into()));
        Ok((
            snapshot.files.len(),
            snapshot.nodes.len(),
            snapshot.edges.len(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::GitRunner;
    use crate::memory::source::MemoryRepoSource;
    use crate::memory::sqlite::SqliteMemoryStore;
    use arka_core::memory::application::ports::SourceFile;
    use arka_core::memory::domain::types::NodeKind;
    use std::collections::BTreeMap;
    use std::process::Command;
    use tempfile::tempdir;

    fn git(repo: &std::path::Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(repo)
            .args([
                "-c",
                "user.name=Arka Test",
                "-c",
                "user.email=test@arka.invalid",
            ])
            .args(args)
            .status()
            .expect("git disponible");
        assert!(status.success(), "git {args:?}");
    }

    fn sample_repo() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(
            dir.path().join("src/lib.rs"),
            "pub fn helper() -> i32 { 1 }\n\n#[test]\nfn test_helper() { assert_eq!(helper(), 1); }\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("docs/adr")).unwrap();
        std::fs::write(
            dir.path().join("docs/adr/0009-x.md"),
            "# Decisión\n## Contexto\n",
        )
        .unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-qm", "inicio"]);
        dir
    }

    /// Fuente lenta que cuenta ejecuciones y cuántas se solapan.
    #[derive(Default)]
    struct SlowSource {
        runs: std::sync::atomic::AtomicUsize,
        inside: std::sync::atomic::AtomicUsize,
        max_inside: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl RepoSource for SlowSource {
        async fn head_rev(&self, _repo: &str) -> AppResult<String> {
            Ok("r1".into())
        }
        async fn branch(&self, _repo: &str) -> AppResult<String> {
            Ok("main".into())
        }
        async fn is_dirty(&self, _repo: &str) -> AppResult<bool> {
            Ok(false)
        }
        async fn is_shallow(&self, _repo: &str) -> AppResult<bool> {
            Ok(false)
        }
        async fn list_files(
            &self,
            _repo: &str,
        ) -> AppResult<Vec<arka_core::memory::application::ports::SourceFile>> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            let now = self.inside.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_inside.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(150));
            self.inside.fetch_sub(1, Ordering::SeqCst);
            Ok(Vec::new())
        }
        async fn read_text(&self, _repo: &str, path: &str) -> AppResult<String> {
            Err(DomainError::new("memory.not-found", path))
        }
        async fn changed_paths(&self, _repo: &str, _staged: bool) -> AppResult<Vec<String>> {
            Ok(Vec::new())
        }
    }

    fn slow_indexer() -> (
        Arc<MemoryIndexer>,
        Arc<SlowSource>,
        Arc<arka_core::memory::application::fakes::InMemoryMemoryStore>,
    ) {
        let store = Arc::new(arka_core::memory::application::fakes::InMemoryMemoryStore::default());
        let source = Arc::new(SlowSource::default());
        let indexer = Arc::new(MemoryIndexer::new(
            store.clone(),
            source.clone(),
            "/home/ana",
        ));
        (indexer, source, store)
    }

    async fn until(mut done: impl FnMut() -> bool) {
        for _ in 0..400 {
            if done() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("la condición no se cumplió a tiempo");
    }

    /// Plazo para los tests que indexan un repo git real: en runners lentos (Windows CI)
    /// indexar puede tardar bastante más de 5 s.
    const REAL_REPO_DEADLINE: std::time::Duration = std::time::Duration::from_secs(30);

    /// Sondea `done` sin bloquear el runtime hasta que se cumpla o venza `REAL_REPO_DEADLINE`.
    async fn settle(mut done: impl FnMut() -> bool) -> bool {
        let deadline = std::time::Instant::now() + REAL_REPO_DEADLINE;
        while std::time::Instant::now() < deadline {
            if done() {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        done()
    }

    #[tokio::test]
    async fn f_21_3_pausar_y_reanudar_no_solapa_y_cancela_la_ejecucion_en_curso() {
        let (indexer, source, store) = slow_indexer();
        indexer.start("/repo", true).unwrap();
        until(|| source.runs.load(Ordering::SeqCst) == 1).await;
        indexer.pause("/repo").unwrap();
        // Reanudar mientras la ejecución pausada aún termina: se encola, no se solapa.
        indexer.resume("/repo").unwrap();
        until(|| source.runs.load(Ordering::SeqCst) == 2).await;
        // La segunda pausa cancela la ejecución reanudada, no la anterior.
        indexer.pause("/repo").unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        assert_eq!(source.max_inside.load(Ordering::SeqCst), 1);
        assert_eq!(source.runs.load(Ordering::SeqCst), 2);
        assert!(
            store.snapshots.lock().unwrap().is_empty(),
            "ninguna ejecución publicó"
        );
        assert_eq!(indexer.progress("/repo").unwrap().phase, "paused");
    }

    /// #338: esperar al cancelar cede el hilo (runtime de un solo hilo) y el trabajo termina.
    #[tokio::test]
    async fn issue_338_esperar_tras_cancelar_no_bloquea_el_runtime() {
        let (indexer, source, _store) = slow_indexer();
        indexer.wait_stopped("/sin-trabajo").await;
        indexer.start("/repo", true).unwrap();
        until(|| source.runs.load(Ordering::SeqCst) == 1).await;
        indexer.cancel("/repo").unwrap();
        indexer.wait_stopped("/repo").await;
        assert!(!indexer.running("/repo"));
    }

    #[test]
    fn f_21_3_una_rafaga_de_eventos_dispara_un_unico_reindexado_tras_el_silencio() {
        let quiet = std::time::Duration::from_millis(500);
        let mut debounce = Debouncer::new(quiet);
        let t0 = std::time::Instant::now();
        let mut fired = 0;
        for i in 0..20u64 {
            let now = t0 + std::time::Duration::from_millis(i * 100);
            debounce.event(now);
            fired += debounce.due(now) as u32;
        }
        let last = t0 + std::time::Duration::from_millis(1_900);
        assert_eq!(fired, 0, "durante la ráfaga no se dispara");
        assert!(!debounce.due(last + quiet / 2));
        assert_eq!(debounce.wait(last + quiet / 2), quiet / 2);
        assert!(debounce.due(last + quiet), "estado final tras el silencio");
        assert!(
            !debounce.due(last + quiet * 3),
            "un único disparo por ráfaga"
        );
    }

    #[tokio::test]
    async fn f_21_3_los_cambios_durante_un_indexado_se_encolan_para_despues() {
        let (indexer, source, store) = slow_indexer();
        indexer.start("/repo", true).unwrap();
        until(|| source.runs.load(Ordering::SeqCst) == 1).await;
        for _ in 0..20 {
            indexer.reindex_on_change("/repo");
        }
        until(|| !indexer.busy("/repo") && source.runs.load(Ordering::SeqCst) >= 2).await;
        assert_eq!(
            source.runs.load(Ordering::SeqCst),
            2,
            "uno en curso + uno al terminar"
        );
        assert_eq!(source.max_inside.load(Ordering::SeqCst), 1);
        assert!(store.snapshots.lock().unwrap().contains_key("/repo"));
    }

    #[tokio::test]
    async fn f_21_3_el_vigia_respeta_una_pausa() {
        let (indexer, source, _store) = slow_indexer();
        indexer.start("/repo", true).unwrap();
        until(|| source.runs.load(Ordering::SeqCst) == 1).await;
        indexer.pause("/repo").unwrap();
        until(|| !indexer.busy("/repo")).await;
        indexer.reindex_on_change("/repo");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(source.runs.load(Ordering::SeqCst), 1);
        assert_eq!(indexer.progress("/repo").unwrap().phase, "paused");
    }

    #[tokio::test]
    async fn f_21_3_indexa_en_segundo_plano_y_persiste_instantanea() {
        let data = tempdir().unwrap();
        let repo = sample_repo();
        let path = repo.path().to_string_lossy().to_string();
        let store: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::new(data.path(), "/home/ana").unwrap());
        let source: Arc<dyn RepoSource> =
            Arc::new(MemoryRepoSource::new(GitRunner::new(), "/home/ana"));
        let indexer = Arc::new(MemoryIndexer::new(store.clone(), source, "/home/ana"));
        // F-21.33: el aviso posterior se dispara al publicar la instantánea.
        let notified = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = notified.clone();
        indexer.set_after_index(Arc::new(move |repo: &str| {
            // Si el test entra en pánico, el aviso no debe sumar un `PoisonError`.
            sink.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(repo.to_string());
        }));
        indexer.start(&path, true).unwrap();
        settle(|| {
            !indexer.running(&path)
                && !notified
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_empty()
        })
        .await;
        // Copia antes de comprobar: no se hace `assert` con el candado tomado.
        let got = notified.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(got, vec![path.clone()]);
        let snapshot = store.load_snapshot(&path, None).await.unwrap().unwrap();
        assert!(!snapshot.rev.is_empty());
        assert!(snapshot.nodes.iter().any(|n| n.label == "helper"));
        assert!(snapshot.nodes.iter().any(|n| n.label == "Decisión"));
        assert!(snapshot.edges.iter().any(|e| e.kind == EdgeKind::Tests));
    }

    /// Fuente sintética que cuenta lecturas por archivo.
    #[derive(Default)]
    struct CountingSource {
        files: Mutex<BTreeMap<String, (String, u64)>>,
        reads: Mutex<BTreeMap<String, usize>>,
    }

    impl CountingSource {
        fn put(&self, path: &str, text: &str, modified_ms: u64) {
            self.files
                .lock()
                .unwrap()
                .insert(path.into(), (text.into(), modified_ms));
        }

        fn take_reads(&self) -> BTreeMap<String, usize> {
            std::mem::take(&mut *self.reads.lock().unwrap())
        }
    }

    #[async_trait::async_trait]
    impl RepoSource for CountingSource {
        async fn head_rev(&self, _repo: &str) -> AppResult<String> {
            Ok("r1".into())
        }
        async fn branch(&self, _repo: &str) -> AppResult<String> {
            Ok("main".into())
        }
        async fn is_dirty(&self, _repo: &str) -> AppResult<bool> {
            Ok(false)
        }
        async fn is_shallow(&self, _repo: &str) -> AppResult<bool> {
            Ok(false)
        }
        async fn list_files(&self, _repo: &str) -> AppResult<Vec<SourceFile>> {
            Ok(self
                .files
                .lock()
                .unwrap()
                .iter()
                .map(|(path, (text, modified_ms))| SourceFile {
                    path: path.clone(),
                    size: text.len() as u64,
                    modified_ms: *modified_ms,
                    hash: String::new(),
                    language: "rust".into(),
                })
                .collect())
        }
        async fn read_text(&self, _repo: &str, path: &str) -> AppResult<String> {
            *self.reads.lock().unwrap().entry(path.into()).or_default() += 1;
            self.files
                .lock()
                .unwrap()
                .get(path)
                .map(|(text, _)| text.clone())
                .ok_or_else(|| DomainError::new("memory.not-found", path))
        }
        async fn changed_paths(&self, _repo: &str, _staged: bool) -> AppResult<Vec<String>> {
            Ok(Vec::new())
        }
    }

    fn fact_node(id: &str, kind: NodeKind) -> Node {
        Node {
            id: id.into(),
            label: id.into(),
            kind,
            ..Node::default()
        }
    }

    fn fact_edge(src: &str, dst: &str, kind: EdgeKind) -> Edge {
        Edge {
            src: src.into(),
            dst: dst.into(),
            kind,
            confidence: Confidence::Extracted,
            weight: 1,
        }
    }

    #[test]
    fn f_21_28_tests_inferidos_y_hechos_negativos() {
        let nodes = vec![
            fact_node("a", NodeKind::Function),
            fact_node("b", NodeKind::Function),
            fact_node("t", NodeKind::Test),
            fact_node("s", NodeKind::Struct),
            fact_node("c", NodeKind::Function),
        ];
        let mut edges = vec![
            fact_edge("t", "a", EdgeKind::Calls),
            fact_edge("t", "a", EdgeKind::Calls),
            fact_edge("t", "b", EdgeKind::Calls),
            fact_edge("t", "b", EdgeKind::Tests),
            fact_edge("a", "b", EdgeKind::Uses),
            fact_edge("d", "a", EdgeKind::Documents),
        ];
        add_test_edges(&nodes, &mut edges);
        let tests: Vec<(&str, &str)> = edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Tests)
            .map(|e| (e.src.as_str(), e.dst.as_str()))
            .collect();
        assert_eq!(tests, [("t", "b"), ("t", "a")], "sin duplicados");
        let mut gaps = Vec::new();
        add_negative_facts(&nodes, &edges, &mut gaps);
        let facts: Vec<&str> = gaps.iter().map(|g| g.fact.as_str()).collect();
        assert_eq!(
            facts,
            [
                "`b` no está documentado en ADR/README",
                "`c` no tiene tests identificados",
                "`c` no tiene consumidores identificados",
                "`c` no está documentado en ADR/README",
            ]
        );
    }

    #[test]
    fn f_21_28_hechos_en_una_pasada_con_5000_nodos_y_20000_aristas() {
        let nodes: Vec<Node> = (0..5_000)
            .map(|i| {
                let kind = if i % 5 == 0 {
                    NodeKind::Test
                } else {
                    NodeKind::Function
                };
                fact_node(&format!("n{i}"), kind)
            })
            .collect();
        let mut edges: Vec<Edge> = (0..20_000)
            .map(|i| {
                fact_edge(
                    &format!("n{}", (i * 7) % 5_000),
                    &format!("n{}", (i * 13 + 1) % 5_000),
                    EdgeKind::Calls,
                )
            })
            .collect();
        let started = std::time::Instant::now();
        add_test_edges(&nodes, &mut edges);
        let mut gaps = Vec::new();
        add_negative_facts(&nodes, &edges, &mut gaps);
        let elapsed = started.elapsed();
        assert!(edges.iter().any(|e| e.kind == EdgeKind::Tests));
        // Umbral acordado (#325); la versión O(N·E) tardaba varios segundos.
        assert!(
            elapsed < std::time::Duration::from_millis(1_500),
            "hechos lentos: {elapsed:?}"
        );
    }

    fn armed(indexer: &MemoryIndexer, repo: &str) -> IndexerHandle {
        indexer.jobs.lock().unwrap().insert(
            repo.into(),
            Job {
                progress: JobProgress::default(),
                cancel: Arc::new(AtomicBool::new(false)),
                active: true,
                rerun: false,
            },
        );
        indexer.handle()
    }

    #[tokio::test]
    async fn f_21_3_solo_relee_y_reparsea_los_archivos_cambiados() {
        let data = tempdir().unwrap();
        let repo = tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".git")).unwrap();
        std::fs::write(repo.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let path = repo.path().to_string_lossy().to_string();
        let source = Arc::new(CountingSource::default());
        for i in 0..20 {
            source.put(
                &format!("src/f{i}.rs"),
                &format!("pub fn f{i}() {{}}\n"),
                10,
            );
        }
        let store: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::new(data.path(), "/home/ana").unwrap());
        let indexer = MemoryIndexer::new(store.clone(), source.clone(), "/home/ana");
        let handle = armed(&indexer, &path);

        handle.index_once(&path).await.unwrap();
        let reads = source.take_reads();
        assert_eq!(reads.len(), 20);
        assert!(reads.values().all(|n| *n == 1), "una lectura por archivo");

        handle.index_once(&path).await.unwrap();
        assert!(source.take_reads().is_empty(), "sin cambios no se relee");

        source.put("src/f3.rs", "pub fn renamed() {}\n", 20);
        source.put("src/f5.rs", "pub fn f5() {}\n", 30); // solo cambia la fecha
        source.files.lock().unwrap().remove("src/f7.rs");
        handle.index_once(&path).await.unwrap();
        let reads = source.take_reads();
        assert_eq!(
            reads.keys().map(String::as_str).collect::<Vec<_>>(),
            ["src/f3.rs", "src/f5.rs"]
        );

        let snapshot = store.load_snapshot(&path, None).await.unwrap().unwrap();
        assert!(snapshot.nodes.iter().any(|n| n.label == "renamed"));
        assert!(!snapshot.nodes.iter().any(|n| n.label == "f3"));
        assert!(snapshot.nodes.iter().any(|n| n.label == "f5"));
        assert!(!snapshot.nodes.iter().any(|n| n.path == "src/f7.rs"));
        assert_eq!(snapshot.files.len(), 19);
        assert!(snapshot.files.iter().all(|f| !f.hash.is_empty()));
    }

    #[tokio::test]
    async fn f_21_3_pausar_conserva_la_instantanea_anterior() {
        let data = tempdir().unwrap();
        let repo = sample_repo();
        let path = repo.path().to_string_lossy().to_string();
        let store: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::new(data.path(), "/home/ana").unwrap());
        let source: Arc<dyn RepoSource> =
            Arc::new(MemoryRepoSource::new(GitRunner::new(), "/home/ana"));
        let indexer = Arc::new(MemoryIndexer::new(store.clone(), source, "/home/ana"));
        indexer.start(&path, true).unwrap();
        indexer.pause(&path).unwrap();
        // La instantánea solo se publica al final; pausar no deja una revisión a medias.
        settle(|| !indexer.running(&path)).await;
        let snapshot = store.load_snapshot(&path, None).await.unwrap();
        assert!(snapshot.is_none() || !snapshot.unwrap().rev.is_empty());
    }

    /// F-21.33: un commit no cambia ningún archivo del árbol, pero debe disparar el aviso que revisa
    /// los commits nuevos, también en un worktree enlazado (su HEAD está fuera de la carpeta).
    #[tokio::test]
    async fn f_21_33_un_commit_sin_cambios_en_disco_dispara_el_aviso() {
        let main = sample_repo();
        let holder = tempdir().unwrap();
        let linked = holder.path().join("wt");
        git(
            main.path(),
            &["worktree", "add", "-q", linked.to_str().unwrap()],
        );
        for repo in [main.path(), linked.as_path()] {
            let data = tempdir().unwrap();
            let path = repo.to_string_lossy().to_string();
            let store: Arc<dyn MemoryStore> =
                Arc::new(SqliteMemoryStore::new(data.path(), "/home/ana").unwrap());
            let source: Arc<dyn RepoSource> =
                Arc::new(MemoryRepoSource::new(GitRunner::new(), "/home/ana"));
            let indexer = MemoryIndexer::new(store, source, "/home/ana");
            let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let count = runs.clone();
            indexer.set_after_index(Arc::new(move |_: &str| {
                count.fetch_add(1, Ordering::SeqCst);
            }));
            indexer.watch(&path).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
            let before = runs.load(Ordering::SeqCst);
            git(repo, &["commit", "-q", "--allow-empty", "-m", "vacío"]);
            assert!(
                settle(|| runs.load(Ordering::SeqCst) > before).await,
                "{path}"
            );
        }
    }

    /// Leer un archivo no es un cambio: si contara, el propio indexado (que los lee) y git se
    /// realimentarían y el repositorio se reindexaría sin parar.
    #[tokio::test]
    async fn f_21_3_leer_archivos_no_reindexa() {
        let repo = sample_repo();
        let data = tempdir().unwrap();
        let path = repo.path().to_string_lossy().to_string();
        let store: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::new(data.path(), "/home/ana").unwrap());
        let source: Arc<dyn RepoSource> =
            Arc::new(MemoryRepoSource::new(GitRunner::new(), "/home/ana"));
        let indexer = MemoryIndexer::new(store, source, "/home/ana");
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = runs.clone();
        indexer.set_after_index(Arc::new(move |_: &str| {
            count.fetch_add(1, Ordering::SeqCst);
        }));
        indexer.watch(&path).unwrap();
        std::fs::read(repo.path().join("src/lib.rs")).unwrap();
        git(repo.path(), &["status", "--short"]);
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        assert_eq!(runs.load(Ordering::SeqCst), 0);
    }

    /// Las dependencias y los compilados no gastan vigías del sistema; las carpetas nuevas sí se
    /// empiezan a vigilar.
    #[tokio::test]
    async fn audit_415_no_vigila_las_carpetas_excluidas_y_si_las_nuevas() {
        let repo = sample_repo();
        for dir in ["target/debug", "node_modules/x", ".github"] {
            std::fs::create_dir_all(repo.path().join(dir)).unwrap();
        }
        let names: Vec<String> = watch_targets(repo.path())
            .iter()
            .map(|(p, _)| {
                let rel = p.strip_prefix(repo.path()).unwrap();
                rel.to_string_lossy().replace('\\', "/")
            })
            .collect();
        assert_eq!(names, ["", ".git", ".git/logs", "docs", "src"]);

        let data = tempdir().unwrap();
        let path = repo.path().to_string_lossy().to_string();
        let store: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::new(data.path(), "/home/ana").unwrap());
        let source: Arc<dyn RepoSource> =
            Arc::new(MemoryRepoSource::new(GitRunner::new(), "/home/ana"));
        let indexer = MemoryIndexer::new(store, source, "/home/ana");
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = runs.clone();
        indexer.set_after_index(Arc::new(move |_: &str| {
            count.fetch_add(1, Ordering::SeqCst);
        }));
        indexer.watch(&path).unwrap();
        std::fs::create_dir_all(repo.path().join("nueva")).unwrap();
        assert!(settle(|| runs.load(Ordering::SeqCst) > 0 && !indexer.busy(&path)).await);
        let before = runs.load(Ordering::SeqCst);
        std::fs::write(repo.path().join("nueva/a.rs"), "fn a() {}\n").unwrap();
        assert!(settle(|| runs.load(Ordering::SeqCst) > before).await);
    }

    /// #415 (auditoría, hallazgo 5): los cambios bajo `.git/`, `target/` o `node_modules/`
    /// no reindexan; los de código sí.
    #[test]
    fn audit_415_el_vigia_ignora_carpetas_excluidas() {
        let root = std::path::PathBuf::from("/repo");
        let roots = [root.clone(), std::path::PathBuf::from("/private/repo")];
        let ev = |p: &[&str]| p.iter().map(|x| root.join(x)).collect::<Vec<_>>();
        assert!(!relevant_change(&roots, &[], &ev(&[".git/index.lock"])));
        assert!(!relevant_change(
            &roots,
            &[],
            &ev(&["target/debug/a.rs", "node_modules/x/README.md"])
        ));
        assert!(relevant_change(&roots, &[], &ev(&["target/x", "src/a.rs"])));
        assert!(relevant_change(&roots, &[], &ev(&[".gitignore"])));
        assert!(!relevant_change(
            &roots,
            &[],
            &[std::path::PathBuf::from("/private/repo/.git/config")]
        ));
        // F-21.33: un commit, un merge o un checkout mueven HEAD, y eso sí cuenta.
        assert!(relevant_change(
            &roots,
            &[],
            &[std::path::PathBuf::from("/private/repo/.git/HEAD")]
        ));
        assert!(relevant_change(&roots, &[], &ev(&[".git/logs/HEAD"])));
        assert!(!relevant_change(
            &roots,
            &[],
            &ev(&[".git/logs/refs/heads/x"])
        ));
        assert!(relevant_change(&roots, &[], &[]));
        assert!(relevant_change(
            &roots,
            &[],
            &[std::path::PathBuf::from("/otro/sitio.rs")]
        ));
    }

    /// #415 (auditoría, hallazgo 5): si el vigía no se crea, el repo no queda marcado como
    /// vigilado y un reintento posterior lo crea.
    #[cfg(unix)]
    #[test]
    fn audit_415_un_vigia_fallido_no_marca_el_repo_como_vigilado() {
        use std::os::unix::fs::PermissionsExt;
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let path = repo.path().to_str().unwrap().to_string();
        let store: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::new(data.path(), "/home/ana").unwrap());
        let indexer = MemoryIndexer::new(store, Arc::new(CountingSource::default()), "/home/ana");
        let set_mode = |mode| {
            std::fs::set_permissions(repo.path(), std::fs::Permissions::from_mode(mode)).unwrap()
        };
        set_mode(0o000);
        let first = indexer.watch(&path);
        set_mode(0o755);
        if first.is_ok() {
            // Con privilegios de superusuario el vigía se crea igualmente: nada que comprobar.
            return;
        }
        assert!(!indexer.watched.lock().unwrap().contains(&path));
        indexer.watch(&path).expect("el reintento crea el vigía");
        assert!(indexer.watched.lock().unwrap().contains(&path));
    }
}
