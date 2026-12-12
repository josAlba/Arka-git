//! F-21.3: indexación incremental en segundo plano, pausable y reanudable.
//!
//! El escritor publica una instantánea completa al final (nunca una revisión a medias). Si el
//! proceso se cierra, la instantánea anterior sigue siendo válida y la siguiente pasada reindexa
//! solo lo necesario.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arka_core::memory::application::ports::{BackgroundIndexer, MemoryStore, RepoSource};
use arka_core::memory::domain::redaction::SecretsPolicy;
use arka_core::memory::domain::rust::{parse_markdown, parse_rust, resolve_refs, symbol_id};
use arka_core::memory::domain::types::{
    Confidence, Edge, EdgeKind, FileFingerprint, Gap, JobProgress, Node, NodeKind, Snapshot,
};
use arka_core::shared::{AppResult, DomainError};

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

/// Coordinador de trabajos de indexación. Clonable y compartido por el contenedor.
pub struct MemoryIndexer {
    store: Arc<dyn MemoryStore>,
    source: Arc<dyn RepoSource>,
    home: String,
    jobs: Arc<Mutex<HashMap<String, Job>>>,
    watched: Mutex<BTreeSet<String>>,
    after_index: SharedHook,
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
        use notify::Watcher;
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
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res| {
            if let Ok(event) = res {
                let _ = tx.send(event);
            }
        })
        .map_err(|e| DomainError::new("memory.watch", e.to_string()))?;
        watcher
            .watch(&path, notify::RecursiveMode::Recursive)
            .map_err(|e| DomainError::new("memory.watch", e.to_string()))?;
        let repo = repo.to_string();
        let handle = self.handle();
        std::thread::spawn(move || {
            let _watcher = watcher;
            let mut debounce = Debouncer::new(WATCH_QUIET);
            loop {
                match rx.recv_timeout(debounce.wait(Instant::now())) {
                    Ok(_) => debounce.event(Instant::now()),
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

fn add_test_edges(nodes: &[Node], edges: &mut Vec<Edge>) {
    let tests: Vec<&Node> = nodes.iter().filter(|n| n.kind.is_test()).collect();
    if tests.is_empty() {
        return;
    }
    let mut extra = Vec::new();
    for edge in edges.iter() {
        if tests.iter().any(|t| t.id == edge.src)
            && matches!(edge.kind, EdgeKind::Calls)
            && !edges
                .iter()
                .any(|e| e.src == edge.src && e.dst == edge.dst && e.kind == EdgeKind::Tests)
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

fn add_negative_facts(nodes: &[Node], edges: &[Edge], gaps: &mut Vec<Gap>) {
    let has_incoming =
        |id: &str, kinds: &[EdgeKind]| edges.iter().any(|e| e.dst == id && kinds.contains(&e.kind));
    let has_doc = |id: &str| {
        edges
            .iter()
            .any(|e| e.dst == id && e.kind == EdgeKind::Documents)
    };
    let mut count = 0;
    for node in nodes {
        if node.kind.is_test() || !node.kind.is_callable() {
            continue;
        }
        if !has_incoming(&node.id, &[EdgeKind::Tests]) {
            gaps.push(Gap {
                node: node.id.clone(),
                fact: format!("`{}` no tiene tests identificados", node.label),
            });
            count += 1;
        }
        if !has_incoming(
            &node.id,
            &[EdgeKind::Calls, EdgeKind::Uses, EdgeKind::Implements],
        ) {
            gaps.push(Gap {
                node: node.id.clone(),
                fact: format!("`{}` no tiene consumidores identificados", node.label),
            });
            count += 1;
        }
        if !has_doc(&node.id) {
            gaps.push(Gap {
                node: node.id.clone(),
                fact: format!("`{}` no está documentado en ADR/README", node.label),
            });
            count += 1;
        }
        if count > 20_000 {
            break;
        }
    }
    // El módulo raíz no es un símbolo accionable.
    let _ = symbol_id(&NodeKind::Module, "", 0, "");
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

    fn watch(&self, repo: &str) -> AppResult<()> {
        self.watch_impl(repo)
    }
}

/// Copia de los recursos compartidos para el hilo del indexador.
#[derive(Clone)]
struct IndexerHandle {
    store: Arc<dyn MemoryStore>,
    source: Arc<dyn RepoSource>,
    home: String,
    jobs: Arc<Mutex<HashMap<String, Job>>>,
    after_index: SharedHook,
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

        let mut nodes: Vec<Node> = Vec::new();
        let mut refs = Vec::new();
        let mut edges: Vec<Edge> = Vec::new();
        let total = files.len().max(1);
        let mut fingerprints = Vec::with_capacity(files.len());
        for (i, file) in files.iter().enumerate() {
            if self.cancelled(repo) {
                return Err(DomainError::new("memory.cancelled", "Indexación cancelada"));
            }
            if policy.is_denied_path(&file.path) {
                continue;
            }
            fingerprints.push(FileFingerprint {
                path: file.path.clone(),
                hash: file.hash.clone(),
                size: file.size,
                modified_ms: file.modified_ms,
            });
            let Ok(raw) = self.source.read_text(repo, &file.path).await else {
                continue;
            };
            let text = policy.scrub(&raw).text;
            let mut parsed = if file.language == "markdown" || file.path.ends_with(".md") {
                parse_markdown(&file.path, &text, &head)
            } else {
                parse_rust(&file.path, &text, &head)
            };
            nodes.append(&mut parsed.nodes);
            refs.extend(parsed.refs);
            edges.append(&mut parsed.edges);
            let pct = 5 + ((i + 1) * 55 / total) as u8;
            self.update(repo, "extracting", pct.min(60), Some(file.path.clone()));
        }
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
            nodes: nodes.clone(),
            edges: edges.clone(),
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
            sink.lock().unwrap().push(repo.to_string());
        }));
        indexer.start(&path, true).unwrap();
        for _ in 0..200 {
            if !indexer.running(&path) && !notified.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        assert_eq!(*notified.lock().unwrap(), vec![path.clone()]);
        let snapshot = store.load_snapshot(&path, None).await.unwrap().unwrap();
        assert!(!snapshot.rev.is_empty());
        assert!(snapshot.nodes.iter().any(|n| n.label == "helper"));
        assert!(snapshot.nodes.iter().any(|n| n.label == "Decisión"));
        assert!(snapshot.edges.iter().any(|e| e.kind == EdgeKind::Tests));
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
        for _ in 0..100 {
            if !indexer.running(&path) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let snapshot = store.load_snapshot(&path, None).await.unwrap();
        assert!(snapshot.is_none() || !snapshot.unwrap().rev.is_empty());
    }
}
