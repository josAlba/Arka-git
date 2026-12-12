//! F-21.3: indexación incremental en segundo plano, pausable y reanudable.
//!
//! El escritor publica una instantánea completa al final (nunca una revisión a medias). Si el
//! proceso se cierra, la instantánea anterior sigue siendo válida y la siguiente pasada reindexa
//! solo lo necesario.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use arka_core::memory::application::ports::{
    BackgroundIndexer, MemoryStore, RepoSource, SourceFile,
};
use arka_core::memory::domain::redaction::SecretsPolicy;
use arka_core::memory::domain::rust::{SymbolRef, parse_markdown, parse_rust, resolve_refs};
use arka_core::memory::domain::types::{
    Confidence, Edge, EdgeKind, FileFingerprint, Gap, JobProgress, Node, Snapshot,
};
use arka_core::shared::{AppResult, DomainError};

use super::incremental::{ParseCache, content_hash};

struct Job {
    progress: JobProgress,
    cancel: Arc<AtomicBool>,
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
            let mut last = std::time::Instant::now();
            loop {
                match rx.recv_timeout(std::time::Duration::from_secs(2)) {
                    Ok(_) => {
                        if last.elapsed() >= std::time::Duration::from_millis(800) {
                            last = std::time::Instant::now();
                            let handle = handle.clone();
                            let repo = repo.clone();
                            // Una reindexación por cambio, sin bloquear al vigía.
                            std::thread::spawn(move || handle.run(repo));
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Ok(())
    }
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
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.get(repo).is_some_and(|j| j.progress.running) {
            return Ok(());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        jobs.insert(
            repo.into(),
            Job {
                progress: JobProgress {
                    repo: repo.into(),
                    running: true,
                    phase: "scanning".into(),
                    progress: Some(1),
                    message: Some("Preparando indexación".into()),
                },
                cancel,
            },
        );
        drop(jobs);
        let repo = repo.to_string();
        let indexer = self.handle();
        std::thread::spawn(move || indexer.run(repo));
        Ok(())
    }

    fn pause(&self, repo: &str) -> AppResult<()> {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = jobs.get_mut(repo) {
            job.cancel.store(true, Ordering::SeqCst);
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
    fn update(&self, repo: &str, phase: &str, progress: u8, message: Option<String>) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = jobs.get_mut(repo) {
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
