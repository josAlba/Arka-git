//! F-21.2: persistencia SQLite por repositorio (`memoria/<repo_id>/index.sqlite`).
//!
//! Un único escritor por base y lectores por instantánea (WAL). El registro solo guarda
//! identidad (`repo_id`, ruta, alias y flag de desactivación), nunca contexto.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arka_core::memory::application::handlers::SCHEMA_VERSION;
use std::collections::{BTreeSet, HashMap, HashSet};

use arka_contract::CommitInsightDto;
use arka_core::memory::application::ports::{
    CommitInsightStore, MemoryStore, NoteOutbox, OutboxCounts, OutboxEntry, ReviewSettings,
    SearchPage,
};
use arka_core::memory::domain::external_note::ExternalNote;
use arka_core::memory::domain::types::{
    Confidence, DeleteInfo, Edge, EdgeKind, FileFingerprint, Gap, IndexMeta, JobProgress, Node,
    NodeKind, Snapshot, StoreDiagnostics, SymbolHit,
};
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;
#[cfg(test)]
use rusqlite::trace::{TraceEvent, TraceEventCodes};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sha2::{Digest, Sha256};

pub const INDEX_DIR: &str = "memoria";
pub const INDEX_FILE: &str = "index.sqlite";
pub const REGISTRY_FILE: &str = "registry.sqlite";

#[cfg(unix)]
fn restrict(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    if path.exists()
        && let Ok(meta) = fs::metadata(path)
    {
        let mut perms = meta.permissions();
        perms.set_mode(mode);
        let _ = fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn restrict(_path: &Path, _mode: u32) {}

fn io_err(context: &str, error: impl std::fmt::Display) -> DomainError {
    DomainError::new("memory.io", format!("{context}: {error}"))
}

fn db_err(context: &str, error: impl std::fmt::Display) -> DomainError {
    DomainError::new("memory.sqlite", format!("{context}: {error}"))
}

fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Fecha ISO 8601 UTC sin dependencia de chrono en este adaptador.
    let days = secs / 86_400;
    let (y, m, d) = civil_from_days(days as i64);
    let s = secs % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        (s % 3600) / 60,
        s % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Resuelve `.git` incluso en worktrees (donde es un archivo `gitdir:`).
fn git_dir(repo: &Path) -> Option<PathBuf> {
    let dot = repo.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    if dot.is_file() {
        let text = fs::read_to_string(&dot).ok()?;
        let path = text.strip_prefix("gitdir:")?.trim();
        let joined = if Path::new(path).is_absolute() {
            PathBuf::from(path)
        } else {
            repo.join(path)
        };
        return fs::canonicalize(&joined).ok().or(Some(joined));
    }
    None
}

fn common_git_dir(repo: &Path) -> Option<PathBuf> {
    let dir = git_dir(repo)?;
    if dir.file_name().and_then(|n| n.to_str()) == Some("worktrees") {
        return dir.parent()?.parent().map(Path::to_path_buf);
    }
    if dir
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("worktrees")
    {
        return dir.parent()?.parent().map(Path::to_path_buf);
    }
    // `<common>/worktrees/<name>` → common
    if let Some(parent) = dir.parent()
        && parent.file_name().and_then(|n| n.to_str()) == Some("worktrees")
    {
        return parent.parent().map(Path::to_path_buf);
    }
    Some(dir)
}

fn canonical(repo: &str) -> PathBuf {
    fs::canonicalize(repo).unwrap_or_else(|_| PathBuf::from(repo))
}

fn hash_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    hex::encode(h.finalize())
}

fn read_repo_id(meta: &Path) -> Option<String> {
    let text = fs::read_to_string(meta).ok()?;
    let v = serde_json::from_str::<serde_json::Value>(&text).ok()?;
    let id = v.get("repoId")?.as_str()?;
    (!id.is_empty()).then(|| id.to_string())
}

/// #338: crea `meta.json` con `create_new` (si otro proceso gana la carrera se adopta su
/// `repoId`) y reemplaza uno corrupto escribiendo un temporal y renombrándolo.
fn ensure_repo_id(meta_dir: &Path, root: &Path) -> String {
    let meta = meta_dir.join("meta.json");
    if let Some(id) = read_repo_id(&meta) {
        return id;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let body = serde_json::json!({
        "version": 1,
        "repoId": id,
        "root": root.to_string_lossy(),
        "createdAt": now_iso()
    })
    .to_string();
    let _ = fs::create_dir_all(meta_dir);
    let tmp = meta_dir.join(format!("meta.json.{id}.tmp"));
    let written = fs::write(&tmp, &body).is_ok();
    if written && fs::hard_link(&tmp, &meta).is_ok() {
        // Enlace atómico: solo lo consigue quien crea el archivo, ya con todo su contenido.
        let _ = fs::remove_file(&tmp);
        return id;
    }
    // Ya existe: otro proceso lo está creando o está corrupto.
    for _ in 0..20 {
        if let Some(existing) = read_repo_id(&meta) {
            let _ = fs::remove_file(&tmp);
            return existing;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if written && fs::rename(&tmp, &meta).is_ok() {
        return id;
    }
    let _ = fs::remove_file(&tmp);
    read_repo_id(&meta).unwrap_or(id)
}

fn repo_identity(repo: &Path) -> (String, PathBuf) {
    repo_identity_with(repo, true)
}

/// Identidad del repositorio; con `create == false` no escribe `meta.json` (modo solo lectura, F-21.26).
fn repo_identity_with(repo: &Path, create: bool) -> (String, PathBuf) {
    let root = canonical(repo.to_string_lossy().as_ref());
    if let Some(common) = common_git_dir(&root) {
        let meta_dir = common.join("arka");
        if !create {
            // Sin `meta.json` no puede haber índice: se usa la identidad derivada de la ruta.
            return match read_repo_id(&meta_dir.join("meta.json")) {
                Some(id) => (id, root),
                None => (path_identity(&root), root),
            };
        }
        let id = ensure_repo_id(&meta_dir, &root);
        return (id, root);
    }
    // Sin Git: identidad derivada de la ruta (el registro la mantiene).
    (path_identity(&root), root)
}

fn path_identity(root: &Path) -> String {
    format!("path-{}", &hash_hex(&root.to_string_lossy())[..24])
}

/// Abre una base de índice. En los tests registra cada sentencia para acotar las consultas.
fn open_db(path: &Path) -> AppResult<Connection> {
    #[cfg_attr(not(test), allow(unused_mut))]
    let mut conn = Connection::open(path).map_err(|e| db_err("abrir índice", e))?;
    #[cfg(test)]
    conn.trace_v2(
        TraceEventCodes::SQLITE_TRACE_STMT,
        Some(|event: TraceEvent<'_>| {
            if let TraceEvent::Stmt(_, sql) = event {
                query_trace::record(sql);
            }
        }),
    )
    .map_err(|e| db_err("trazar índice", e))?;
    Ok(conn)
}

/// #327: contador por hilo de las `SELECT` ejecutadas (solo en tests).
#[cfg(test)]
mod query_trace {
    use std::cell::Cell;

    thread_local! {
        static SELECTS: Cell<usize> = const { Cell::new(0) };
    }

    /// Cuenta las `SELECT` de Arka; ignora las internas de FTS5 sobre sus tablas sombra.
    pub fn record(sql: &str) {
        let head = sql.trim_start().get(..6).unwrap_or_default();
        if head.eq_ignore_ascii_case("select") && !sql.contains("'main'.") {
            SELECTS.with(|c| c.set(c.get() + 1));
        }
    }

    pub fn reset() {
        SELECTS.with(|c| c.set(0));
    }

    pub fn selects() -> usize {
        SELECTS.with(Cell::get)
    }
}

fn worktree_id(root: &Path) -> String {
    hash_hex(&root.to_string_lossy())[..24].to_string()
}

/// Almacén SQLite por repositorio con registro de identidad.
pub struct SqliteMemoryStore {
    data_dir: PathBuf,
    home: String,
    registry: Mutex<Connection>,
    /// #327: `meta` por ruta; se invalida al publicar, activar/desactivar, compactar o borrar.
    meta_cache: Mutex<HashMap<String, IndexMeta>>,
    /// F-21.26: `arka doctor` abre el almacén sin crear, migrar ni registrar nada.
    read_only: bool,
}

const REGISTRY_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS repos(
                    repo_id TEXT PRIMARY KEY,
                    root TEXT NOT NULL,
                    worktree_id TEXT NOT NULL,
                    alias TEXT,
                    disabled INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS jobs(
                    repo_id TEXT PRIMARY KEY,
                    running INTEGER NOT NULL DEFAULT 0,
                    phase TEXT NOT NULL DEFAULT 'idle',
                    progress INTEGER,
                    message TEXT,
                    updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS disabled_repos(
                    repo_id TEXT PRIMARY KEY,
                    updated_at TEXT NOT NULL
                 );";

/// Abre una base existente sin permiso de escritura.
fn open_db_read_only(path: &Path) -> AppResult<Connection> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| db_err("abrir índice en solo lectura", e))
}

fn read_only_error() -> DomainError {
    DomainError::new(
        "memory.read-only",
        "El índice de memoria está abierto en solo lectura",
    )
}

impl SqliteMemoryStore {
    pub fn new(data_dir: impl Into<PathBuf>, home: impl Into<String>) -> AppResult<Self> {
        let data_dir = data_dir.into();
        let dir = data_dir.join(INDEX_DIR);
        fs::create_dir_all(&dir).map_err(|e| io_err("crear carpeta de memoria", e))?;
        let registry =
            Connection::open(dir.join(REGISTRY_FILE)).map_err(|e| db_err("abrir registro", e))?;
        registry
            .execute_batch(&format!(
                "PRAGMA journal_mode=WAL;
                 PRAGMA busy_timeout=5000;
                 {REGISTRY_SCHEMA}"
            ))
            .map_err(|e| db_err("crear registro", e))?;
        let store = Self {
            data_dir,
            home: home.into(),
            registry: Mutex::new(registry),
            meta_cache: Mutex::new(HashMap::new()),
            read_only: false,
        };
        Ok(store)
    }

    /// #337: abre el almacén y, si el registro no se puede abrir o está corrupto, degrada la
    /// memoria a solo lectura con un registro vacío en memoria en vez de tumbar la app.
    /// Devuelve el error original para que el arranque lo notifique.
    pub fn open_or_degraded(
        data_dir: impl Into<PathBuf>,
        home: impl Into<String>,
    ) -> (Self, Option<DomainError>) {
        let data_dir = data_dir.into();
        let home = home.into();
        match Self::new(data_dir.clone(), home.clone()) {
            Ok(store) => (store, None),
            Err(error) => (Self::detached(data_dir, home), Some(error)),
        }
    }

    /// Almacén de solo lectura con un registro vacío en memoria (no toca el disco).
    fn detached(data_dir: PathBuf, home: String) -> Self {
        let registry = Connection::open_in_memory()
            .and_then(|conn| conn.execute_batch(REGISTRY_SCHEMA).map(|()| conn))
            .expect("SQLite en memoria siempre está disponible");
        Self {
            data_dir,
            home,
            registry: Mutex::new(registry),
            meta_cache: Mutex::new(HashMap::new()),
            read_only: true,
        }
    }

    /// F-21.26: abre el almacén para diagnóstico sin crear carpetas, migrar ni registrar repos.
    /// Si aún no hay registro en disco se usa uno vacío en memoria.
    pub fn open_read_only(
        data_dir: impl Into<PathBuf>,
        home: impl Into<String>,
    ) -> AppResult<Self> {
        let data_dir = data_dir.into();
        let file = data_dir.join(INDEX_DIR).join(REGISTRY_FILE);
        if !file.exists() {
            return Ok(Self::detached(data_dir, home.into()));
        }
        let registry = open_db_read_only(&file)?;
        registry
            .busy_timeout(Duration::from_millis(5_000))
            .map_err(|e| db_err("busy_timeout", e))?;
        Ok(Self {
            data_dir,
            home: home.into(),
            registry: Mutex::new(registry),
            meta_cache: Mutex::new(HashMap::new()),
            read_only: true,
        })
    }

    /// Conexión a una base de índice existente; en solo lectura no puede escribir.
    fn connect(&self, path: &Path) -> AppResult<Connection> {
        if self.read_only {
            open_db_read_only(path)
        } else {
            open_db(path)
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn cached_meta(&self, repo: &str) -> Option<IndexMeta> {
        self.meta_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(repo)
            .cloned()
    }

    fn cache_meta(&self, repo: &str, meta: &IndexMeta) {
        self.meta_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(repo.to_string(), meta.clone());
    }

    /// Los worktrees comparten base y registro: cualquier escritura invalida toda la caché.
    fn invalidate_meta(&self) {
        self.meta_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    fn registry_lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Identidad para lecturas (queries, auditoría #414): no crea `meta.json` ni registra el repo.
    /// Sin identidad previa se usa la derivada de la ruta, que no tiene índice: resultado vacío.
    fn existing_repo_id(&self, repo: &str) -> String {
        repo_identity_with(Path::new(repo), false).0
    }

    /// Identidad para escrituras: la crea si hace falta y registra el repo.
    fn repo_id(&self, repo: &str) -> AppResult<String> {
        if self.read_only {
            return Ok(self.existing_repo_id(repo));
        }
        let (id, root) = repo_identity(Path::new(repo));
        let wt = worktree_id(&root);
        let conn = self.registry_lock();
        conn.execute(
            "INSERT INTO repos(repo_id, root, worktree_id, updated_at) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(repo_id) DO UPDATE SET root=excluded.root, worktree_id=excluded.worktree_id, updated_at=excluded.updated_at",
            params![id, root.to_string_lossy(), wt, now_iso()],
        )
        .map_err(|e| db_err("registrar repo", e))?;
        Ok(id)
    }

    fn root(&self, repo: &str) -> PathBuf {
        canonical(repo)
    }

    fn index_path(&self, repo_id: &str) -> PathBuf {
        self.data_dir.join(INDEX_DIR).join(repo_id).join(INDEX_FILE)
    }

    fn enabled(&self, repo_id: &str) -> bool {
        let conn = self.registry_lock();
        let explicitly_disabled = conn
            .query_row(
                "SELECT 1 FROM disabled_repos WHERE repo_id=?1",
                params![repo_id],
                |_| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some();
        if explicitly_disabled {
            return false;
        }
        conn.query_row(
            "SELECT disabled FROM repos WHERE repo_id=?1",
            params![repo_id],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .ok()
        .flatten()
        .map(|v| v == 0)
        .unwrap_or(true)
    }

    fn open_index(&self, repo: &str) -> AppResult<(String, PathBuf, Connection)> {
        if self.read_only {
            return Err(read_only_error());
        }
        let id = self.repo_id(repo)?;
        let path = self.index_path(&id);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err("crear carpeta del índice", e))?;
            restrict(parent, 0o700);
        }
        let mut conn = open_db(&path)?;
        restrict(&path, 0o600);
        conn.busy_timeout(Duration::from_millis(5_000))
            .map_err(|e| db_err("busy_timeout", e))?;
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.pragma_update(None, "synchronous", "NORMAL");
        let _ = conn.pragma_update(None, "foreign_keys", "ON");
        Self::migrate(&mut conn)?;
        Ok((id, path, conn))
    }

    /// Índice ya creado, para lecturas: `None` si el repositorio no tiene (no se crea nada).
    fn open_existing(&self, repo: &str) -> AppResult<Option<Connection>> {
        let path = self.index_path(&self.existing_repo_id(repo));
        if !path.exists() {
            return Ok(None);
        }
        let mut conn = self.connect(&path)?;
        conn.busy_timeout(Duration::from_millis(5_000))
            .map_err(|e| db_err("busy_timeout", e))?;
        if !self.read_only {
            Self::migrate(&mut conn)?;
        }
        Ok(Some(conn))
    }

    fn migrate(conn: &mut Connection) -> AppResult<()> {
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(|e| db_err("leer user_version", e))?;
        if version == SCHEMA_VERSION {
            return Ok(());
        }
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| db_err("iniciar migración", e))?;
        // Otro proceso puede haber migrado la base mientras esperábamos el bloqueo.
        let version: i64 = tx
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(|e| db_err("leer user_version", e))?;
        if version > SCHEMA_VERSION {
            return Err(DomainError::new(
                "memory.schema-future",
                format!("Índice creado por una versión más nueva ({version})"),
            ));
        }
        if version == 0 {
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS revisions(
                    rev TEXT NOT NULL,
                    worktree_id TEXT NOT NULL,
                    dirty INTEGER NOT NULL DEFAULT 0,
                    indexed_at TEXT NOT NULL,
                    PRIMARY KEY(rev, worktree_id)
                 );
                 CREATE TABLE IF NOT EXISTS files(
                    worktree_id TEXT NOT NULL,
                    path TEXT NOT NULL,
                    hash TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    modified_ms INTEGER NOT NULL,
                    rev TEXT NOT NULL,
                    PRIMARY KEY(worktree_id, path)
                 );
                 CREATE TABLE IF NOT EXISTS nodes(
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    label TEXT NOT NULL,
                    path TEXT NOT NULL,
                    start_line INTEGER NOT NULL,
                    end_line INTEGER NOT NULL,
                    rev TEXT NOT NULL,
                    worktree_id TEXT NOT NULL,
                    module TEXT NOT NULL,
                    confidence TEXT NOT NULL,
                    token_estimate INTEGER NOT NULL,
                    attrs_json TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS nodes_label ON nodes(label COLLATE NOCASE);
                 CREATE INDEX IF NOT EXISTS nodes_path ON nodes(path);
                 CREATE INDEX IF NOT EXISTS nodes_worktree ON nodes(worktree_id);
                 CREATE TABLE IF NOT EXISTS edges(
                    src TEXT NOT NULL,
                    dst TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    confidence TEXT NOT NULL,
                    weight INTEGER NOT NULL,
                    worktree_id TEXT NOT NULL,
                    PRIMARY KEY(src, dst, kind, worktree_id)
                 );
                 CREATE INDEX IF NOT EXISTS edges_dst ON edges(dst);
                 CREATE TABLE IF NOT EXISTS gaps(
                    node TEXT NOT NULL,
                    fact TEXT NOT NULL,
                    worktree_id TEXT NOT NULL,
                    PRIMARY KEY(node, fact, worktree_id)
                 );
                  PRAGMA user_version=1;",
            )
            .map_err(|e| db_err("migrar índice", e))?;
        }
        if version < 2 {
            // v2: búsqueda de texto completo (FTS5) sin tocar el esquema base.
            tx.execute_batch(
                "CREATE VIRTUAL TABLE IF NOT EXISTS nodes_fts USING fts5(
                    id UNINDEXED,
                    worktree_id UNINDEXED,
                    label,
                    path,
                    module,
                    tokenize='unicode61'
                 );
                 INSERT INTO nodes_fts(id, worktree_id, label, path, module)
                    SELECT id, worktree_id, label, path, module FROM nodes
                    WHERE id NOT IN (SELECT id FROM nodes_fts);
                  PRAGMA user_version=2;",
            )
            .map_err(|e| db_err("migrar FTS5", e))?;
        }
        if version < 3 {
            // v3 (F-21.33): notas de commits de la IA. Por repositorio, no por worktree.
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS commit_insights(
                    sha TEXT PRIMARY KEY,
                    date TEXT NOT NULL,
                    reviewed_at TEXT NOT NULL,
                    json TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS commit_insights_date ON commit_insights(date);
                 CREATE TABLE IF NOT EXISTS commit_insight_paths(
                    sha TEXT NOT NULL,
                    path TEXT NOT NULL,
                    PRIMARY KEY(sha, path)
                 );
                 CREATE INDEX IF NOT EXISTS commit_insight_paths_path ON commit_insight_paths(path);
                  PRAGMA user_version=3;",
            )
            .map_err(|e| db_err("migrar notas de commits", e))?;
        }
        if version < 4 {
            tx.execute_batch(
                "ALTER TABLE nodes RENAME TO nodes_v3;
                 CREATE TABLE nodes(
                    id TEXT NOT NULL, kind TEXT NOT NULL, label TEXT NOT NULL, path TEXT NOT NULL,
                    start_line INTEGER NOT NULL, end_line INTEGER NOT NULL, rev TEXT NOT NULL,
                    worktree_id TEXT NOT NULL, module TEXT NOT NULL, confidence TEXT NOT NULL,
                    token_estimate INTEGER NOT NULL, attrs_json TEXT NOT NULL,
                    PRIMARY KEY(worktree_id, id)
                 );
                 INSERT INTO nodes SELECT id,kind,label,path,start_line,end_line,rev,worktree_id,
                    module,confidence,token_estimate,attrs_json FROM nodes_v3;
                 DROP TABLE nodes_v3;
                 CREATE INDEX nodes_label ON nodes(label COLLATE NOCASE);
                 CREATE INDEX nodes_path ON nodes(path);
                 DELETE FROM nodes_fts;
                 INSERT INTO nodes_fts(id,worktree_id,label,path,module)
                    SELECT id,worktree_id,label,path,module FROM nodes;
                 PRAGMA user_version=4;",
            )
            .map_err(|e| db_err("separar nodos por worktree", e))?;
        }
        if version < 5 {
            // v5 (F-21.34): bandeja de salida de notas hacia destinos externos (Engram).
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS external_exports(
                    target TEXT NOT NULL,
                    sha TEXT NOT NULL,
                    status TEXT NOT NULL,
                    attempts INTEGER NOT NULL DEFAULT 0,
                    next_at INTEGER NOT NULL,
                    last_error TEXT,
                    note_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY(target, sha)
                 );
                 CREATE INDEX IF NOT EXISTS external_exports_due
                    ON external_exports(target, status, next_at);
                 PRAGMA user_version=5;",
            )
            .map_err(|e| db_err("migrar bandeja de salida", e))?;
        }
        tx.commit().map_err(|e| db_err("confirmar migración", e))
    }

    fn file_size(path: &Path) -> u64 {
        let mut total = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        for suffix in ["-wal", "-shm"] {
            let p = PathBuf::from(format!("{}{suffix}", path.to_string_lossy()));
            total += fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        }
        total
    }

    fn load_snapshot_from(
        conn: &Connection,
        repo_id: &str,
        wt: &str,
        rev: Option<&str>,
    ) -> AppResult<Option<Snapshot>> {
        let rev = match rev {
            Some(r) => Some(r.to_string()),
            None => conn
                .query_row(
                    "SELECT value FROM meta WHERE key=?1",
                    params![format!("indexed_rev:{wt}")],
                    |r| r.get::<_, String>(0),
                )
                .optional()
                .map_err(|e| db_err("leer revisión", e))?,
        };
        let Some(rev) = rev else { return Ok(None) };
        let mut stmt = conn
            .prepare("SELECT id,kind,label,path,start_line,end_line,rev,module,confidence,token_estimate,attrs_json FROM nodes WHERE worktree_id=?1 AND rev=?2 ORDER BY id")
            .map_err(|e| db_err("preparar nodos", e))?;
        let nodes = stmt
            .query_map(params![wt, rev], |r| {
                let kind: String = r.get(1)?;
                let confidence: String = r.get(8)?;
                let attrs: String = r.get(10)?;
                Ok(Node {
                    id: r.get(0)?,
                    kind: node_kind_from(&kind),
                    label: r.get(2)?,
                    path: r.get(3)?,
                    start_line: r.get(4)?,
                    end_line: r.get(5)?,
                    rev: r.get(6)?,
                    module: r.get(7)?,
                    confidence: parse_confidence(&confidence),
                    token_estimate: r.get(9)?,
                    attrs: serde_json::from_str(&attrs).unwrap_or_default(),
                })
            })
            .map_err(|e| db_err("leer nodos", e))?
            .filter_map(Result::ok)
            .collect::<Vec<_>>();
        let mut stmt = conn
            .prepare("SELECT src,dst,kind,confidence,weight FROM edges WHERE worktree_id=?1")
            .map_err(|e| db_err("preparar aristas", e))?;
        let edges = stmt
            .query_map(params![wt], |r| {
                let kind: String = r.get(2)?;
                let confidence: String = r.get(3)?;
                Ok(Edge {
                    src: r.get(0)?,
                    dst: r.get(1)?,
                    kind: edge_kind_from(&kind),
                    confidence: parse_confidence(&confidence),
                    weight: r.get(4)?,
                })
            })
            .map_err(|e| db_err("leer aristas", e))?
            .filter_map(Result::ok)
            .collect::<Vec<_>>();
        let mut stmt = conn
            .prepare("SELECT node,fact FROM gaps WHERE worktree_id=?1")
            .map_err(|e| db_err("preparar gaps", e))?;
        let gaps = stmt
            .query_map(params![wt], |r| {
                Ok(Gap {
                    node: r.get(0)?,
                    fact: r.get(1)?,
                })
            })
            .map_err(|e| db_err("leer gaps", e))?
            .filter_map(Result::ok)
            .collect::<Vec<_>>();
        let mut stmt = conn
            .prepare("SELECT path,hash,size,modified_ms FROM files WHERE worktree_id=?1")
            .map_err(|e| db_err("preparar archivos", e))?;
        let files = stmt
            .query_map(params![wt], |r| {
                Ok(FileFingerprint {
                    path: r.get(0)?,
                    hash: r.get(1)?,
                    size: r.get(2)?,
                    modified_ms: r.get(3)?,
                })
            })
            .map_err(|e| db_err("leer archivos", e))?
            .filter_map(Result::ok)
            .collect::<Vec<_>>();
        let dirty = conn
            .query_row(
                "SELECT dirty FROM revisions WHERE rev=?1 AND worktree_id=?2",
                params![rev, wt],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(|e| db_err("leer dirty", e))?
            .map(|v| v != 0)
            .unwrap_or(false);
        let indexed_at = conn
            .query_row(
                "SELECT indexed_at FROM revisions WHERE rev=?1 AND worktree_id=?2",
                params![rev, wt],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| db_err("leer fecha", e))?
            .unwrap_or_default();
        Ok(Some(Snapshot {
            repo_id: repo_id.into(),
            rev,
            worktree_id: wt.into(),
            dirty,
            indexed_at,
            files,
            nodes,
            edges,
            gaps,
        }))
    }

    /// F-21.3: publica la instantánea con upsert/delete por fila respecto a la vigente: un
    /// cambio en un archivo solo reescribe sus filas. Devuelve las filas afectadas.
    fn persist(&self, repo: &str, snapshot: &Snapshot) -> AppResult<u64> {
        let (id, _path, mut conn) = self.open_index(repo)?;
        if !self.enabled(&id) {
            return Err(DomainError::new(
                "memory.disabled",
                "La memoria de este repositorio está desactivada",
            ));
        }
        let wt = if snapshot.worktree_id.is_empty() {
            worktree_id(&self.root(repo))
        } else {
            snapshot.worktree_id.clone()
        };
        let rev = snapshot.rev.as_str();
        let tx = conn.transaction().map_err(|e| db_err("transacción", e))?;
        let mut changed = 0usize;
        // Un HEAD nuevo solo reetiqueta las filas; el contenido se compara después.
        changed += tx
            .execute(
                "UPDATE nodes SET rev=?1 WHERE worktree_id=?2 AND rev<>?1",
                params![rev, wt],
            )
            .map_err(|e| db_err("actualizar revisión de nodos", e))?;
        changed += tx
            .execute(
                "UPDATE files SET rev=?1 WHERE worktree_id=?2 AND rev<>?1",
                params![rev, wt],
            )
            .map_err(|e| db_err("actualizar revisión de archivos", e))?;
        changed += Self::sync_nodes(&tx, &wt, rev, &snapshot.nodes)?;
        changed += Self::sync_edges(&tx, &wt, &snapshot.edges)?;
        changed += Self::sync_gaps(&tx, &wt, &snapshot.gaps)?;
        changed += Self::sync_files(&tx, &wt, rev, &snapshot.files)?;
        changed += tx
            .execute(
                "INSERT OR REPLACE INTO revisions(rev,worktree_id,dirty,indexed_at) VALUES(?1,?2,?3,?4)",
                params![rev, wt, snapshot.dirty as i64, now_iso()],
            )
            .map_err(|e| db_err("guardar revisión", e))?;
        changed += tx
            .execute(
                "INSERT OR REPLACE INTO meta(key,value) VALUES(?1,?2)",
                params![format!("indexed_rev:{wt}"), rev],
            )
            .map_err(|e| db_err("guardar meta", e))?;
        tx.commit().map_err(|e| db_err("commit", e))?;
        let _ = conn.pragma_update(None, "wal_checkpoint", "TRUNCATE");
        Ok(changed as u64)
    }

    fn sync_nodes(conn: &Connection, wt: &str, rev: &str, nodes: &[Node]) -> AppResult<usize> {
        let current: HashMap<String, NodeRow> = {
            let mut stmt = conn
                .prepare("SELECT id,kind,label,path,start_line,end_line,module,confidence,token_estimate,attrs_json FROM nodes WHERE worktree_id=?1")
                .map_err(|e| db_err("preparar nodos", e))?;
            stmt.query_map(params![wt], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    NodeRow {
                        kind: r.get(1)?,
                        label: r.get(2)?,
                        path: r.get(3)?,
                        start_line: r.get(4)?,
                        end_line: r.get(5)?,
                        module: r.get(6)?,
                        confidence: r.get(7)?,
                        token_estimate: r.get(8)?,
                        attrs: r.get(9)?,
                    },
                ))
            })
            .map_err(|e| db_err("leer nodos", e))?
            .filter_map(Result::ok)
            .collect()
        };
        let wanted: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut changed = 0;
        let mut delete = conn
            .prepare("DELETE FROM nodes WHERE worktree_id=?1 AND id=?2")
            .map_err(|e| db_err("preparar borrado de nodos", e))?;
        // `id` no está indexado en FTS5: borrar por él recorre toda la tabla. Se leen una vez las
        // filas del worktree y se borra por `rowid`.
        let mut stale_fts: HashSet<&str> = HashSet::new();
        for id in current
            .keys()
            .filter(|id| !wanted.contains_key(id.as_str()))
        {
            changed += delete
                .execute(params![wt, id])
                .map_err(|e| db_err("borrar nodo", e))?;
            stale_fts.insert(id);
        }
        let mut upsert = conn
            .prepare("INSERT OR REPLACE INTO nodes(id,kind,label,path,start_line,end_line,rev,worktree_id,module,confidence,token_estimate,attrs_json) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)")
            .map_err(|e| db_err("preparar nodos", e))?;
        let mut fts = conn
            .prepare(
                "INSERT INTO nodes_fts(id,worktree_id,label,path,module) VALUES(?1,?2,?3,?4,?5)",
            )
            .map_err(|e| db_err("preparar fts", e))?;
        let mut new_fts = Vec::new();
        for (id, node) in wanted {
            let row = NodeRow::from(node);
            let old = current.get(id);
            if old == Some(&row) {
                continue;
            }
            changed += upsert
                .execute(params![
                    id,
                    row.kind,
                    row.label,
                    row.path,
                    row.start_line,
                    row.end_line,
                    rev,
                    wt,
                    row.module,
                    row.confidence,
                    row.token_estimate,
                    row.attrs
                ])
                .map_err(|e| db_err("insertar nodo", e))?;
            // El texto de búsqueda solo cambia con la etiqueta, la ruta o el módulo.
            let searchable = |r: &NodeRow| (r.label.clone(), r.path.clone(), r.module.clone());
            if old.map(searchable) != Some(searchable(&row)) {
                if old.is_some() {
                    stale_fts.insert(id);
                }
                new_fts.push((id, row));
            }
        }
        changed += Self::delete_fts(conn, wt, &stale_fts)?;
        for (id, row) in new_fts {
            changed += fts
                .execute(params![id, wt, row.label, row.path, row.module])
                .map_err(|e| db_err("insertar fts", e))?;
        }
        Ok(changed)
    }

    /// Borra del índice de texto las filas de esos nodos.
    fn delete_fts(conn: &Connection, wt: &str, ids: &HashSet<&str>) -> AppResult<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut rows = conn
            .prepare("SELECT rowid, id FROM nodes_fts WHERE worktree_id=?1")
            .map_err(|e| db_err("preparar filas fts", e))?;
        let rows: Vec<(i64, String)> = rows
            .query_map(params![wt], |r| Ok((r.get(0)?, r.get(1)?)))
            .and_then(Iterator::collect)
            .map_err(|e| db_err("leer filas fts", e))?;
        let stale: Vec<i64> = rows
            .into_iter()
            .filter(|(_, id)| ids.contains(id.as_str()))
            .map(|(rowid, _)| rowid)
            .collect();
        let mut delete = conn
            .prepare("DELETE FROM nodes_fts WHERE rowid=?1")
            .map_err(|e| db_err("preparar borrado fts", e))?;
        for rowid in &stale {
            delete
                .execute(params![rowid])
                .map_err(|e| db_err("borrar fts", e))?;
        }
        Ok(stale.len())
    }

    fn sync_edges(conn: &Connection, wt: &str, edges: &[Edge]) -> AppResult<usize> {
        let current: HashMap<EdgeKey, (String, u32)> = {
            let mut stmt = conn
                .prepare("SELECT src,dst,kind,confidence,weight FROM edges WHERE worktree_id=?1")
                .map_err(|e| db_err("preparar aristas", e))?;
            stmt.query_map(params![wt], |r| {
                Ok(((r.get(0)?, r.get(1)?, r.get(2)?), (r.get(3)?, r.get(4)?)))
            })
            .map_err(|e| db_err("leer aristas", e))?
            .filter_map(Result::ok)
            .collect()
        };
        let wanted: HashMap<EdgeKey, (String, u32)> = edges
            .iter()
            .map(|e| {
                (
                    (e.src.clone(), e.dst.clone(), e.kind.as_str().to_string()),
                    (confidence_str(e.confidence).to_string(), e.weight),
                )
            })
            .collect();
        let mut changed = 0;
        let mut delete = conn
            .prepare("DELETE FROM edges WHERE src=?1 AND dst=?2 AND kind=?3 AND worktree_id=?4")
            .map_err(|e| db_err("preparar borrado de aristas", e))?;
        for (src, dst, kind) in current.keys().filter(|k| !wanted.contains_key(*k)) {
            changed += delete
                .execute(params![src, dst, kind, wt])
                .map_err(|e| db_err("borrar arista", e))?;
        }
        let mut upsert = conn
            .prepare("INSERT OR REPLACE INTO edges(src,dst,kind,confidence,weight,worktree_id) VALUES(?1,?2,?3,?4,?5,?6)")
            .map_err(|e| db_err("preparar aristas", e))?;
        for (key, value) in &wanted {
            if current.get(key) == Some(value) {
                continue;
            }
            let ((src, dst, kind), (confidence, weight)) = (key, value);
            changed += upsert
                .execute(params![src, dst, kind, confidence, weight, wt])
                .map_err(|e| db_err("insertar arista", e))?;
        }
        Ok(changed)
    }

    fn sync_gaps(conn: &Connection, wt: &str, gaps: &[Gap]) -> AppResult<usize> {
        let current: HashSet<(String, String)> = {
            let mut stmt = conn
                .prepare("SELECT node,fact FROM gaps WHERE worktree_id=?1")
                .map_err(|e| db_err("preparar gaps", e))?;
            stmt.query_map(params![wt], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| db_err("leer gaps", e))?
                .filter_map(Result::ok)
                .collect()
        };
        let wanted: HashSet<(String, String)> = gaps
            .iter()
            .map(|g| (g.node.clone(), g.fact.clone()))
            .collect();
        let mut changed = 0;
        let mut delete = conn
            .prepare("DELETE FROM gaps WHERE node=?1 AND fact=?2 AND worktree_id=?3")
            .map_err(|e| db_err("preparar borrado de gaps", e))?;
        for (node, fact) in current.difference(&wanted) {
            changed += delete
                .execute(params![node, fact, wt])
                .map_err(|e| db_err("borrar gap", e))?;
        }
        let mut insert = conn
            .prepare("INSERT OR REPLACE INTO gaps(node,fact,worktree_id) VALUES(?1,?2,?3)")
            .map_err(|e| db_err("preparar gaps", e))?;
        for (node, fact) in wanted.difference(&current) {
            changed += insert
                .execute(params![node, fact, wt])
                .map_err(|e| db_err("insertar gap", e))?;
        }
        Ok(changed)
    }

    fn sync_files(
        conn: &Connection,
        wt: &str,
        rev: &str,
        files: &[FileFingerprint],
    ) -> AppResult<usize> {
        let current: HashMap<String, (String, u64, u64)> = {
            let mut stmt = conn
                .prepare("SELECT path,hash,size,modified_ms FROM files WHERE worktree_id=?1")
                .map_err(|e| db_err("preparar archivos", e))?;
            stmt.query_map(params![wt], |r| {
                Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?)))
            })
            .map_err(|e| db_err("leer archivos", e))?
            .filter_map(Result::ok)
            .collect()
        };
        let wanted: HashMap<&str, &FileFingerprint> =
            files.iter().map(|f| (f.path.as_str(), f)).collect();
        let mut changed = 0;
        let mut delete = conn
            .prepare("DELETE FROM files WHERE worktree_id=?1 AND path=?2")
            .map_err(|e| db_err("preparar borrado de archivos", e))?;
        for path in current.keys().filter(|p| !wanted.contains_key(p.as_str())) {
            changed += delete
                .execute(params![wt, path])
                .map_err(|e| db_err("borrar archivo", e))?;
        }
        let mut upsert = conn
            .prepare("INSERT OR REPLACE INTO files(worktree_id,path,hash,size,modified_ms,rev) VALUES(?1,?2,?3,?4,?5,?6)")
            .map_err(|e| db_err("preparar archivos", e))?;
        for (path, f) in wanted {
            let same = current
                .get(path)
                .is_some_and(|(h, s, m)| *h == f.hash && *s == f.size && *m == f.modified_ms);
            if !same {
                changed += upsert
                    .execute(params![wt, path, f.hash, f.size, f.modified_ms, rev])
                    .map_err(|e| db_err("insertar archivo", e))?;
            }
        }
        Ok(changed)
    }

    /// #327: revisión publicada y recuentos del worktree en un único `SELECT`.
    fn index_stats(conn: &Connection, wt: &str) -> AppResult<IndexStats> {
        conn.query_row(
            "SELECT m.value, r.dirty, r.indexed_at, n.symbols, n.tests,
                    (SELECT COUNT(*) FROM edges WHERE worktree_id=?1),
                    (SELECT COUNT(*) FROM gaps WHERE worktree_id=?1),
                    (SELECT COUNT(*) FROM files WHERE worktree_id=?1)
             FROM (SELECT COALESCE(SUM(CASE WHEN kind NOT IN ('module','file','repository') THEN 1 ELSE 0 END), 0) AS symbols,
                          COALESCE(SUM(CASE WHEN kind='test' THEN 1 ELSE 0 END), 0) AS tests
                   FROM nodes WHERE worktree_id=?1) n
             LEFT JOIN meta m ON m.key=?2
             LEFT JOIN revisions r ON r.rev=m.value AND r.worktree_id=?1",
            params![wt, format!("indexed_rev:{wt}")],
            |r| {
                let count = |i: usize| r.get::<_, i64>(i).map(|v| v.max(0) as u64);
                Ok(IndexStats {
                    indexed_rev: r.get(0)?,
                    dirty: r.get::<_, Option<i64>>(1)?.is_some_and(|v| v != 0),
                    last_indexed_at: r.get(2)?,
                    symbols: count(3)?,
                    tests: count(4)?,
                    edges: count(5)?,
                    gaps: count(6)?,
                    files: count(7)?,
                })
            },
        )
        .map_err(|e| db_err("leer estado del índice", e))
    }

    /// #327: consumidores y tests de una página de resultados en una sola consulta agregada.
    fn edge_counts(
        conn: &Connection,
        wt: &str,
        nodes: &[Node],
    ) -> AppResult<HashMap<String, (u64, u64)>> {
        if nodes.is_empty() {
            return Ok(HashMap::new());
        }
        let ids = serde_json::to_string(&nodes.iter().map(|n| &n.id).collect::<Vec<_>>())
            .map_err(|e| db_err("serializar ids", e))?;
        let mut stmt = conn
            .prepare(
                "SELECT dst,
                        SUM(CASE WHEN kind IN ('calls','uses') THEN 1 ELSE 0 END),
                        SUM(CASE WHEN kind='tests' THEN 1 ELSE 0 END)
                 FROM edges
                 WHERE worktree_id=?1 AND dst IN (SELECT value FROM json_each(?2))
                 GROUP BY dst",
            )
            .map_err(|e| db_err("preparar recuentos", e))?;
        let rows = stmt
            .query_map(params![wt, ids], |r| {
                let consumers: i64 = r.get(1)?;
                let tests: i64 = r.get(2)?;
                Ok((
                    r.get::<_, String>(0)?,
                    (consumers.max(0) as u64, tests.max(0) as u64),
                ))
            })
            .map_err(|e| db_err("recontar aristas", e))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    fn load_meta(&self, repo: &str) -> AppResult<IndexMeta> {
        let id = self.existing_repo_id(repo);
        let wt = worktree_id(&self.root(repo));
        let enabled = self.enabled(&id);
        let path = self.index_path(&id);
        if !path.exists() {
            return Ok(IndexMeta {
                repo_id: id,
                enabled,
                schema_version: 0,
                ..Default::default()
            });
        }
        let mut conn = self.connect(&path)?;
        if self.read_only {
            let version: i64 = conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(|e| db_err("leer user_version", e))?;
            if version != SCHEMA_VERSION {
                // Sin migrar no se pueden leer los recuentos: se informa de la versión encontrada.
                return Ok(IndexMeta {
                    repo_id: id,
                    enabled,
                    schema_version: version,
                    size_bytes: Self::file_size(&path),
                    ..Default::default()
                });
            }
        } else {
            Self::migrate(&mut conn)?;
        }
        let stats = Self::index_stats(&conn, &wt)?;
        Ok(IndexMeta {
            repo_id: id,
            enabled,
            indexed_rev: stats.indexed_rev,
            head_rev: None,
            dirty: stats.dirty,
            files: stats.files,
            symbols: stats.symbols,
            edges: stats.edges,
            tests: stats.tests,
            gaps: stats.gaps,
            size_bytes: Self::file_size(&path),
            last_indexed_at: stats.last_indexed_at,
            schema_version: SCHEMA_VERSION,
        })
    }
}

/// Recuentos de un worktree leídos de una vez.
struct IndexStats {
    indexed_rev: Option<String>,
    dirty: bool,
    last_indexed_at: Option<String>,
    symbols: u64,
    tests: u64,
    edges: u64,
    gaps: u64,
    files: u64,
}

/// Clave primaria de una arista dentro de un worktree.
type EdgeKey = (String, String, String);

/// Columnas comparables de un nodo (sin `rev` ni `worktree_id`).
#[derive(Debug, PartialEq, Eq)]
struct NodeRow {
    kind: String,
    label: String,
    path: String,
    start_line: u32,
    end_line: u32,
    module: String,
    confidence: String,
    token_estimate: u32,
    attrs: String,
}

impl From<&Node> for NodeRow {
    fn from(n: &Node) -> Self {
        Self {
            kind: n.kind.as_str().to_string(),
            label: n.label.clone(),
            path: n.path.clone(),
            start_line: n.start_line,
            end_line: n.end_line,
            module: n.module.clone(),
            confidence: confidence_str(n.confidence).to_string(),
            token_estimate: n.token_estimate,
            attrs: serde_json::to_string(&n.attrs).unwrap_or_default(),
        }
    }
}

fn parse_confidence(s: &str) -> Confidence {
    match s {
        "INFERRED" => Confidence::Inferred,
        "AMBIGUOUS" => Confidence::Ambiguous,
        _ => Confidence::Extracted,
    }
}

fn confidence_str(c: Confidence) -> &'static str {
    match c {
        Confidence::Extracted => "EXTRACTED",
        Confidence::Inferred => "INFERRED",
        Confidence::Ambiguous => "AMBIGUOUS",
    }
}

fn node_kind_from(s: &str) -> NodeKind {
    match s {
        "repository" => NodeKind::Repository,
        "module" => NodeKind::Module,
        "function" => NodeKind::Function,
        "method" => NodeKind::Method,
        "struct" => NodeKind::Struct,
        "enum" => NodeKind::Enum,
        "trait" => NodeKind::Trait,
        "type_alias" => NodeKind::TypeAlias,
        "const" => NodeKind::Const,
        "static" => NodeKind::Static,
        "macro" => NodeKind::Macro,
        "test" => NodeKind::Test,
        "doc" => NodeKind::Doc,
        "file" => NodeKind::File,
        other => NodeKind::Other(other.into()),
    }
}

fn edge_kind_from(s: &str) -> EdgeKind {
    match s {
        "calls" => EdgeKind::Calls,
        "uses" => EdgeKind::Uses,
        "implements" => EdgeKind::Implements,
        "tests" => EdgeKind::Tests,
        "documents" => EdgeKind::Documents,
        "contains" => EdgeKind::Contains,
        "mentioned_in" => EdgeKind::MentionedIn,
        other => EdgeKind::Other(other.into()),
    }
}

#[async_trait]
impl MemoryStore for SqliteMemoryStore {
    async fn meta(&self, repo: &str) -> AppResult<IndexMeta> {
        if let Some(meta) = self.cached_meta(repo) {
            return Ok(meta);
        }
        let meta = self.load_meta(repo)?;
        self.cache_meta(repo, &meta);
        Ok(meta)
    }

    async fn save_snapshot(&self, repo: &str, snapshot: &Snapshot) -> AppResult<()> {
        self.persist(repo, snapshot)?;
        self.invalidate_meta();
        Ok(())
    }

    async fn load_snapshot(&self, repo: &str, rev: Option<&str>) -> AppResult<Option<Snapshot>> {
        let id = self.existing_repo_id(repo);
        let path = self.index_path(&id);
        if !path.exists() {
            return Ok(None);
        }
        let root = self.root(repo);
        let wt = worktree_id(&root);
        let conn = self.connect(&path)?;
        Self::load_snapshot_from(&conn, &id, &wt, rev)
    }

    async fn search(
        &self,
        repo: &str,
        query: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> AppResult<SearchPage> {
        let id = self.existing_repo_id(repo);
        let path = self.index_path(&id);
        if !path.exists() {
            return Ok(SearchPage::default());
        }
        let wt = worktree_id(&self.root(repo));
        let conn = self.connect(&path)?;
        let offset: u32 = cursor
            .and_then(|c| c.trim_start_matches("offset:").parse().ok())
            .unwrap_or(0);
        let tokens: Vec<String> = query
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|t| !t.is_empty())
            // Entre comillas: `OR`, `NOT` o `NEAR` son texto, no operadores.
            .map(|t| format!("\"{t}\"*"))
            .collect();
        let fts_query = tokens.join(" OR ");
        let like = format!("%{}%", query.replace('%', "\\%").replace('_', "\\_"));
        let mut use_fts = !fts_query.is_empty();
        let mut total: i64 = if use_fts {
            conn.query_row(
                "SELECT COUNT(*) FROM nodes n JOIN nodes_fts f USING (worktree_id,id)
                 WHERE f.worktree_id=?1 AND nodes_fts MATCH ?2",
                params![wt, fts_query],
                |r| r.get(0),
            )
            .unwrap_or(0)
        } else {
            0
        };
        // Degradación explícita: si FTS5 no puede resolver la consulta (tokenizador,
        // consulta vacía o base antigua), se usa LIKE sobre el mismo snapshot.
        if use_fts && total == 0 {
            use_fts = false;
        }
        if !use_fts {
            total = conn
                .query_row(
                    "SELECT COUNT(*) FROM nodes WHERE worktree_id=?1 AND (label LIKE ?2 ESCAPE '\\' OR path LIKE ?2 ESCAPE '\\')",
                    params![wt, like],
                    |r| r.get(0),
                )
                .unwrap_or(0);
        }
        let sql = if use_fts {
            "SELECT n.id,n.kind,n.label,n.path,n.start_line,n.end_line,n.rev,n.module,n.confidence,n.token_estimate,n.attrs_json
             FROM nodes n JOIN nodes_fts f USING (worktree_id,id)
             WHERE f.worktree_id=?1 AND nodes_fts MATCH ?2
             ORDER BY bm25(nodes_fts), n.label COLLATE NOCASE, n.id
             LIMIT ?3 OFFSET ?4"
        } else {
            "SELECT id,kind,label,path,start_line,end_line,rev,module,confidence,token_estimate,attrs_json
             FROM nodes WHERE worktree_id=?1 AND (label LIKE ?2 ESCAPE '\\' OR path LIKE ?2 ESCAPE '\\')
              ORDER BY (SELECT COUNT(*) FROM edges e WHERE e.worktree_id=?1 AND e.dst=nodes.id AND e.kind IN ('calls','uses')) DESC,
                      label COLLATE NOCASE, id
             LIMIT ?3 OFFSET ?4"
        };
        let query_arg = if use_fts { fts_query } else { like };
        let mut stmt = conn
            .prepare(sql)
            .map_err(|e| db_err("preparar búsqueda", e))?;
        let nodes = stmt
            .query_map(params![wt, query_arg, limit as i64, offset as i64], |r| {
                let kind: String = r.get(1)?;
                let conf: String = r.get(8)?;
                let attrs: String = r.get(10)?;
                Ok(Node {
                    id: r.get(0)?,
                    kind: node_kind_from(&kind),
                    label: r.get(2)?,
                    path: r.get(3)?,
                    start_line: r.get(4)?,
                    end_line: r.get(5)?,
                    rev: r.get(6)?,
                    module: r.get(7)?,
                    confidence: parse_confidence(&conf),
                    token_estimate: r.get(9)?,
                    attrs: serde_json::from_str(&attrs).unwrap_or_default(),
                })
            })
            .map_err(|e| db_err("buscar", e))?
            .filter_map(Result::ok)
            .collect::<Vec<_>>();
        let counts = Self::edge_counts(&conn, &wt, &nodes)?;
        let hits = nodes
            .into_iter()
            .map(|node| {
                let (consumers, tests) = counts.get(&node.id).copied().unwrap_or_default();
                SymbolHit {
                    node,
                    consumers,
                    tests,
                }
            })
            .collect::<Vec<_>>();
        let next = offset + limit;
        Ok(SearchPage {
            hits,
            total: total.max(0) as u64,
            next_cursor: (next < total.max(0) as u32).then(|| format!("offset:{next}")),
        })
    }

    async fn symbol(&self, repo: &str, id: &str) -> AppResult<Option<Node>> {
        let id_repo = self.existing_repo_id(repo);
        let path = self.index_path(&id_repo);
        if !path.exists() {
            return Ok(None);
        }
        let conn = self.connect(&path)?;
        let wt = worktree_id(&self.root(repo));
        conn.query_row(
            "SELECT id,kind,label,path,start_line,end_line,rev,module,confidence,token_estimate,attrs_json
             FROM nodes WHERE id=?1 AND worktree_id=?2",
            params![id, wt],
            |r| {
                let kind: String = r.get(1)?;
                let conf: String = r.get(8)?;
                let attrs: String = r.get(10)?;
                Ok(Node {
                    id: r.get(0)?,
                    kind: node_kind_from(&kind),
                    label: r.get(2)?,
                    path: r.get(3)?,
                    start_line: r.get(4)?,
                    end_line: r.get(5)?,
                    rev: r.get(6)?,
                    module: r.get(7)?,
                    confidence: parse_confidence(&conf),
                    token_estimate: r.get(9)?,
                    attrs: serde_json::from_str(&attrs).unwrap_or_default(),
                })
            },
        )
        .optional()
        .map_err(|e| db_err("leer símbolo", e))
    }

    async fn set_enabled(&self, repo: &str, enabled: bool) -> AppResult<IndexMeta> {
        let id = self.repo_id(repo)?;
        {
            let conn = self.registry_lock();
            conn.execute(
                "UPDATE repos SET disabled=?1, updated_at=?2 WHERE repo_id=?3",
                params![(!enabled) as i64, now_iso(), id],
            )
            .map_err(|e| db_err("desactivar repo", e))?;
            if enabled {
                conn.execute("DELETE FROM disabled_repos WHERE repo_id=?1", params![id])
                    .map_err(|e| db_err("reactivar repo", e))?;
            } else {
                conn.execute(
                    "INSERT OR REPLACE INTO disabled_repos(repo_id,updated_at) VALUES(?1,?2)",
                    params![id, now_iso()],
                )
                .map_err(|e| db_err("marcar desactivado", e))?;
            }
        }
        self.invalidate_meta();
        self.meta(repo).await
    }

    async fn delete_info(&self, repo: &str, running: bool) -> AppResult<DeleteInfo> {
        let id = self.existing_repo_id(repo);
        let path = self.index_path(&id);
        Ok(DeleteInfo {
            repo_id: id,
            size_bytes: if path.exists() {
                Self::file_size(&path)
            } else {
                0
            },
            running,
        })
    }

    async fn delete(&self, repo: &str) -> AppResult<()> {
        self.invalidate_meta();
        let id = self.repo_id(repo)?;
        let path = self.index_path(&id);
        for p in [
            path.clone(),
            PathBuf::from(format!("{}-wal", path.to_string_lossy())),
            PathBuf::from(format!("{}-shm", path.to_string_lossy())),
        ] {
            if p.exists() {
                fs::remove_file(&p).map_err(|e| io_err("borrar índice", e))?;
            }
        }
        if let Some(dir) = path.parent()
            && dir.exists()
        {
            let _ = fs::remove_dir_all(dir);
        }
        // FTS5 vive en la misma base; se elimina con el archivo, pero si el handle sigue
        // abierto en otro proceso, el borrado del fichero falla de forma explícita.
        let conn = self.registry_lock();
        // M16: la desactivación va por identidad y sobrevive al borrado del índice.
        conn.execute(
            "INSERT OR REPLACE INTO disabled_repos(repo_id,updated_at) VALUES(?1,?2)",
            params![id, now_iso()],
        )
        .map_err(|e| db_err("marcar memoria borrada", e))?;
        conn.execute("DELETE FROM repos WHERE repo_id=?1", params![id])
            .map_err(|e| db_err("quitar registro", e))?;
        conn.execute("DELETE FROM jobs WHERE repo_id=?1", params![id])
            .map_err(|e| db_err("quitar job", e))?;
        drop(conn);
        self.invalidate_meta();
        Ok(())
    }

    async fn gc(&self, repo: &str) -> AppResult<IndexMeta> {
        if self.read_only {
            return Err(read_only_error());
        }
        let id = self.repo_id(repo)?;
        let path = self.index_path(&id);
        if path.exists() {
            let mut conn = self.connect(&path)?;
            Self::migrate(&mut conn)?;
            let _ = conn.pragma_update(None, "wal_checkpoint", "TRUNCATE");
            let _ = conn.execute_batch("VACUUM;");
        }
        self.invalidate_meta();
        self.meta(repo).await
    }

    async fn diagnostics(&self, repo: Option<&str>) -> AppResult<StoreDiagnostics> {
        let Some(repo) = repo else {
            return Ok(StoreDiagnostics {
                registry_ok: true,
                ..Default::default()
            });
        };
        let id = self.existing_repo_id(repo);
        let path = self.index_path(&id);
        if !path.exists() {
            return Ok(StoreDiagnostics {
                schema_version: Some(0),
                quick_check: Some("sin índice".into()),
                registry_ok: true,
                ..Default::default()
            });
        }
        let conn = self.connect(&path)?;
        let schema_version: Option<i64> = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .ok();
        let quick_check: Option<String> = conn
            .query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten();
        let revisions: i64 = conn
            .query_row("SELECT COUNT(*) FROM revisions", [], |r| r.get(0))
            .unwrap_or(0);
        let gaps: i64 = conn
            .query_row("SELECT COUNT(*) FROM gaps", [], |r| r.get(0))
            .unwrap_or(0);
        let absolute: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM nodes WHERE path LIKE '/%' OR attrs_json LIKE ?1",
                params![format!("%{}%", self.home)],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let registry_ok = {
            let conn = self.registry_lock();
            conn.query_row(
                "SELECT root FROM repos WHERE repo_id=?1",
                params![id],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
            .is_some_and(|root| Path::new(&root).exists())
        };
        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::PermissionsExt;
            fs::metadata(&path)
                .ok()
                .map(|m| format!("{:o}", m.permissions().mode() & 0o777))
        };
        #[cfg(not(unix))]
        let permissions = Some("windows-acl".into());
        Ok(StoreDiagnostics {
            schema_version,
            quick_check,
            size_bytes: Self::file_size(&path),
            permissions,
            registry_ok,
            absolute_home_paths: absolute.max(0) as u64,
            gaps: gaps.max(0) as u64,
            revisions: revisions.max(0) as u64,
        })
    }

    async fn set_job(&self, repo: &str, job: &JobProgress) -> AppResult<()> {
        let id = self.repo_id(repo)?;
        let conn = self.registry_lock();
        conn.execute(
            "INSERT OR REPLACE INTO jobs(repo_id,running,phase,progress,message,updated_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                id,
                job.running as i64,
                job.phase,
                job.progress.map(|p| p as i64),
                job.message,
                now_iso()
            ],
        )
        .map_err(|e| db_err("guardar job", e))?;
        Ok(())
    }

    async fn job(&self, repo: &str) -> AppResult<Option<JobProgress>> {
        let id = self.existing_repo_id(repo);
        let conn = self.registry_lock();
        conn.query_row(
            "SELECT running,phase,progress,message FROM jobs WHERE repo_id=?1",
            params![id],
            |r| {
                Ok(JobProgress {
                    repo: repo.into(),
                    running: r.get::<_, i64>(0)? != 0,
                    phase: r.get(1)?,
                    progress: r.get::<_, Option<i64>>(2)?.map(|p| p.clamp(0, 100) as u8),
                    message: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|e| db_err("leer job", e))
    }
}

// ───────────── F-21.33: notas de commits y ajustes de su revisión ─────────────

const REVIEW_SETTINGS_KEY: &str = "commit_review";

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredSettings {
    auto: bool,
    enabled_at: Option<i64>,
    daily_limit: u32,
    day: String,
    used: u32,
}

#[async_trait]
impl CommitInsightStore for SqliteMemoryStore {
    async fn review_settings(&self, repo: &str) -> AppResult<ReviewSettings> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(ReviewSettings::default());
        };
        let raw = conn
            .query_row(
                "SELECT value FROM meta WHERE key=?1",
                params![REVIEW_SETTINGS_KEY],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| db_err("leer ajustes de revisión", e))?;
        Ok(raw
            .and_then(|r| serde_json::from_str::<StoredSettings>(&r).ok())
            .map(|s| ReviewSettings {
                auto: s.auto,
                enabled_at: s.enabled_at,
                daily_limit: s.daily_limit,
                day: s.day,
                used: s.used,
            })
            .unwrap_or_default())
    }

    async fn save_review_settings(&self, repo: &str, settings: &ReviewSettings) -> AppResult<()> {
        let (_, _, conn) = self.open_index(repo)?;
        let json = serde_json::to_string(&StoredSettings {
            auto: settings.auto,
            enabled_at: settings.enabled_at,
            daily_limit: settings.daily_limit,
            day: settings.day.clone(),
            used: settings.used,
        })
        .map_err(|e| db_err("serializar ajustes", e))?;
        conn.execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)",
            params![REVIEW_SETTINGS_KEY, json],
        )
        .map_err(|e| db_err("guardar ajustes de revisión", e))?;
        Ok(())
    }

    async fn reviewed_shas(&self, repo: &str) -> AppResult<BTreeSet<String>> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(BTreeSet::new());
        };
        let mut stmt = conn
            .prepare("SELECT sha FROM commit_insights")
            .map_err(|e| db_err("leer notas", e))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| db_err("leer notas", e))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    async fn save_insight(&self, repo: &str, insight: &CommitInsightDto) -> AppResult<()> {
        let (_, _, mut conn) = self.open_index(repo)?;
        let json = serde_json::to_string(insight).map_err(|e| db_err("serializar nota", e))?;
        let tx = conn
            .transaction()
            .map_err(|e| db_err("abrir transacción", e))?;
        tx.execute(
            "INSERT OR REPLACE INTO commit_insights(sha, date, reviewed_at, json) VALUES(?1,?2,?3,?4)",
            params![insight.sha, insight.date, insight.reviewed_at, json],
        )
        .map_err(|e| db_err("guardar nota", e))?;
        tx.execute(
            "DELETE FROM commit_insight_paths WHERE sha=?1",
            params![insight.sha],
        )
        .map_err(|e| db_err("limpiar rutas", e))?;
        for path in &insight.paths {
            tx.execute(
                "INSERT OR IGNORE INTO commit_insight_paths(sha, path) VALUES(?1, ?2)",
                params![insight.sha, path],
            )
            .map_err(|e| db_err("guardar ruta", e))?;
        }
        tx.commit().map_err(|e| db_err("confirmar nota", e))
    }

    async fn insights(
        &self,
        repo: &str,
        limit: u32,
        path: Option<&str>,
    ) -> AppResult<Vec<CommitInsightDto>> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(Vec::new());
        };
        let rows: Vec<String> = match path
            .map(|p| p.trim_end_matches('/'))
            .filter(|p| !p.is_empty())
        {
            Some(prefix) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT json FROM commit_insights WHERE sha IN (
                            SELECT sha FROM commit_insight_paths
                            WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || '/'
                         ) ORDER BY date DESC, reviewed_at DESC LIMIT ?2",
                    )
                    .map_err(|e| db_err("leer notas", e))?;
                stmt.query_map(params![prefix, limit], |r| r.get::<_, String>(0))
                    .map_err(|e| db_err("leer notas", e))?
                    .filter_map(Result::ok)
                    .collect()
            }
            None => {
                let mut stmt = conn
                    .prepare(
                        "SELECT json FROM commit_insights ORDER BY date DESC, reviewed_at DESC LIMIT ?1",
                    )
                    .map_err(|e| db_err("leer notas", e))?;
                stmt.query_map(params![limit], |r| r.get::<_, String>(0))
                    .map_err(|e| db_err("leer notas", e))?
                    .filter_map(Result::ok)
                    .collect()
            }
        };
        Ok(rows
            .iter()
            .filter_map(|j| serde_json::from_str(j).ok())
            .collect())
    }
}

fn publish_key(target: &str) -> String {
    format!("external_publish.{target}")
}

#[async_trait]
impl NoteOutbox for SqliteMemoryStore {
    async fn publish_enabled(&self, repo: &str, target: &str) -> AppResult<bool> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(false);
        };
        let raw = conn
            .query_row(
                "SELECT value FROM meta WHERE key=?1",
                params![publish_key(target)],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| db_err("leer ajuste de publicación", e))?;
        Ok(raw.as_deref() == Some("1"))
    }

    async fn set_publish_enabled(&self, repo: &str, target: &str, enabled: bool) -> AppResult<()> {
        let (_, _, conn) = self.open_index(repo)?;
        conn.execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)",
            params![publish_key(target), if enabled { "1" } else { "0" }],
        )
        .map_err(|e| db_err("guardar ajuste de publicación", e))?;
        Ok(())
    }

    async fn enqueue(
        &self,
        repo: &str,
        target: &str,
        note: &ExternalNote,
        now: i64,
    ) -> AppResult<()> {
        let (_, _, conn) = self.open_index(repo)?;
        let json = serde_json::to_string(note).map_err(|e| db_err("serializar nota", e))?;
        conn.execute(
            "INSERT OR REPLACE INTO external_exports
                (target, sha, status, attempts, next_at, last_error, note_json, updated_at)
             VALUES(?1, ?2, 'pending', 0, ?3, NULL, ?4, ?3)",
            params![target, note.sha, now, json],
        )
        .map_err(|e| db_err("encolar publicación", e))?;
        Ok(())
    }

    async fn due(
        &self,
        repo: &str,
        target: &str,
        now: i64,
        limit: u32,
    ) -> AppResult<Vec<OutboxEntry>> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(Vec::new());
        };
        let mut stmt = conn
            .prepare(
                "SELECT note_json, attempts FROM external_exports
                 WHERE target=?1 AND status='pending' AND next_at<=?2
                 ORDER BY next_at, updated_at LIMIT ?3",
            )
            .map_err(|e| db_err("leer bandeja", e))?;
        let rows = stmt
            .query_map(params![target, now, limit], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?))
            })
            .map_err(|e| db_err("leer bandeja", e))?;
        Ok(rows
            .filter_map(Result::ok)
            .filter_map(|(json, attempts)| {
                serde_json::from_str::<ExternalNote>(&json)
                    .ok()
                    .map(|note| OutboxEntry { note, attempts })
            })
            .collect())
    }

    async fn mark_published(&self, repo: &str, target: &str, sha: &str, now: i64) -> AppResult<()> {
        let (_, _, conn) = self.open_index(repo)?;
        conn.execute(
            "UPDATE external_exports SET status='published', last_error=NULL, updated_at=?3
             WHERE target=?1 AND sha=?2",
            params![target, sha, now],
        )
        .map_err(|e| db_err("marcar publicada", e))?;
        Ok(())
    }

    async fn mark_failed(
        &self,
        repo: &str,
        target: &str,
        sha: &str,
        attempts: u32,
        next_at: Option<i64>,
        error: &str,
    ) -> AppResult<()> {
        let (_, _, conn) = self.open_index(repo)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let status = if next_at.is_some() {
            "pending"
        } else {
            "failed"
        };
        let error: String = error.chars().take(300).collect();
        conn.execute(
            "UPDATE external_exports
             SET status=?3, attempts=?4, next_at=COALESCE(?5, next_at), last_error=?6, updated_at=?7
             WHERE target=?1 AND sha=?2",
            params![target, sha, status, attempts, next_at, error, now],
        )
        .map_err(|e| db_err("marcar fallo de publicación", e))?;
        Ok(())
    }

    async fn retry_failed(&self, repo: &str, target: &str, now: i64) -> AppResult<u32> {
        let (_, _, conn) = self.open_index(repo)?;
        let changed = conn
            .execute(
                "UPDATE external_exports SET status='pending', attempts=0, next_at=?2, updated_at=?2
                 WHERE target=?1 AND status='failed'",
                params![target, now],
            )
            .map_err(|e| db_err("reintentar publicaciones", e))?;
        Ok(changed as u32)
    }

    async fn counts(&self, repo: &str, target: &str) -> AppResult<OutboxCounts> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(OutboxCounts::default());
        };
        let mut stmt = conn
            .prepare(
                "SELECT status, COUNT(*) FROM external_exports WHERE target=?1 GROUP BY status",
            )
            .map_err(|e| db_err("contar bandeja", e))?;
        let rows = stmt
            .query_map(params![target], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?))
            })
            .map_err(|e| db_err("contar bandeja", e))?;
        let mut counts = OutboxCounts::default();
        for (status, n) in rows.filter_map(Result::ok) {
            match status.as_str() {
                "pending" => counts.pending = n,
                "published" => counts.published = n,
                "failed" => counts.failed = n,
                _ => {}
            }
        }
        Ok(counts)
    }

    async fn known(&self, repo: &str, target: &str) -> AppResult<BTreeSet<String>> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(BTreeSet::new());
        };
        let mut stmt = conn
            .prepare("SELECT sha FROM external_exports WHERE target=?1")
            .map_err(|e| db_err("leer bandeja", e))?;
        let rows = stmt
            .query_map(params![target], |r| r.get::<_, String>(0))
            .map_err(|e| db_err("leer bandeja", e))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    async fn last_error(&self, repo: &str, target: &str) -> AppResult<Option<String>> {
        let Some(conn) = self.open_existing(repo)? else {
            return Ok(None);
        };
        conn.query_row(
            "SELECT last_error FROM external_exports
             WHERE target=?1 AND status<>'published' AND last_error IS NOT NULL
             ORDER BY updated_at DESC LIMIT 1",
            params![target],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| db_err("leer último error", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_core::memory::domain::types::{EdgeKind, NodeKind};
    use tempfile::tempdir;

    fn repo() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".git/arka")).unwrap();
        fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        dir
    }

    fn snapshot(rev: &str) -> Snapshot {
        Snapshot {
            repo_id: "id".into(),
            rev: rev.into(),
            worktree_id: String::new(),
            dirty: false,
            indexed_at: now_iso(),
            files: vec![FileFingerprint {
                path: "src/a.rs".into(),
                hash: "h".into(),
                size: 10,
                modified_ms: 1,
            }],
            nodes: vec![Node {
                id: "function:src/a.rs:1:foo".into(),
                kind: NodeKind::Function,
                label: "foo".into(),
                path: "src/a.rs".into(),
                start_line: 1,
                end_line: 2,
                rev: rev.into(),
                module: "src".into(),
                confidence: Confidence::Extracted,
                token_estimate: 5,
                attrs: Default::default(),
            }],
            edges: vec![Edge {
                src: "function:src/a.rs:1:caller".into(),
                dst: "function:src/a.rs:1:foo".into(),
                kind: EdgeKind::Calls,
                confidence: Confidence::Inferred,
                weight: 1,
            }],
            gaps: vec![Gap {
                node: "function:src/a.rs:1:foo".into(),
                fact: "sin tests".into(),
            }],
        }
    }

    fn store() -> (tempfile::TempDir, SqliteMemoryStore) {
        let data = tempdir().unwrap();
        let store = SqliteMemoryStore::new(data.path(), "/home/ana").unwrap();
        (data, store)
    }

    fn insight(sha: &str, date: &str, paths: &[&str]) -> CommitInsightDto {
        CommitInsightDto {
            sha: sha.into(),
            short_sha: sha.into(),
            date: date.into(),
            summary: format!("nota {sha}"),
            paths: paths.iter().map(|p| p.to_string()).collect(),
            ..CommitInsightDto::default()
        }
    }

    #[tokio::test]
    async fn arranque_degrada_la_memoria_si_el_registro_no_abre() {
        let data = tempdir().unwrap();
        // La carpeta de memoria es un archivo: crear el registro falla.
        fs::write(data.path().join(INDEX_DIR), "no soy una carpeta").unwrap();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();

        let (store, error) = SqliteMemoryStore::open_or_degraded(data.path(), "/home/ana");

        assert!(error.is_some(), "el arranque debe conocer el fallo");
        assert_eq!(store.meta(&path).await.unwrap().schema_version, 0);
        let write = store.save_snapshot(&path, &snapshot("r1")).await;
        assert_eq!(write.unwrap_err().code, "memory.read-only");
    }

    #[test]
    fn arranque_normal_no_degrada() {
        let data = tempdir().unwrap();
        let (_store, error) = SqliteMemoryStore::open_or_degraded(data.path(), "/home/ana");
        assert!(error.is_none());
    }

    #[tokio::test]
    async fn f_21_26_solo_lectura_no_crea_nada_sin_datos_previos() {
        let data = tempdir().unwrap();
        let dir = data.path().join("arka");
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        let store = SqliteMemoryStore::open_read_only(&dir, "/home/ana").unwrap();

        let diag = store.diagnostics(Some(&path)).await.unwrap();
        let meta = store.meta(&path).await.unwrap();

        assert_eq!(diag.quick_check.as_deref(), Some("sin índice"));
        assert_eq!(meta.schema_version, 0);
        assert!(!dir.exists(), "no debe crear la carpeta de datos");
        assert!(
            !repo.path().join(".git/arka/meta.json").exists(),
            "no debe escribir la identidad del repo"
        );
    }

    /// Auditoría #414: las queries no tienen efectos secundarios; leer la memoria de un repo
    /// nunca indexado no crea su identidad ni lo registra.
    #[tokio::test]
    async fn audit_3_las_lecturas_no_crean_la_identidad_ni_registran_el_repo() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();

        let page = store.search(&path, "foo", 10, None).await.unwrap();
        let snap = store.load_snapshot(&path, None).await.unwrap();
        let symbol = store.symbol(&path, "x").await.unwrap();
        let meta = store.meta(&path).await.unwrap();
        let job = store.job(&path).await.unwrap();
        store.delete_info(&path, false).await.unwrap();
        store.diagnostics(Some(&path)).await.unwrap();

        assert!(page.hits.is_empty() && snap.is_none() && symbol.is_none() && job.is_none());
        assert_eq!(meta.schema_version, 0);
        assert!(
            !repo.path().join(".git/arka/meta.json").exists(),
            "una lectura no escribe la identidad del repo"
        );
        let registered: i64 = store
            .registry_lock()
            .query_row("SELECT COUNT(*) FROM repos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(registered, 0, "una lectura no registra el repo");

        // Tras indexar, las lecturas encuentran el índice con la identidad creada al escribir.
        store.save_snapshot(&path, &snapshot("r1")).await.unwrap();
        assert!(repo.path().join(".git/arka/meta.json").exists());
        assert!(store.load_snapshot(&path, None).await.unwrap().is_some());
        let page = store.search(&path, "foo", 10, None).await.unwrap();
        assert_eq!(page.hits.len(), 1);
    }

    #[tokio::test]
    async fn f_21_26_solo_lectura_lee_el_indice_sin_escribir() {
        let (data, writer) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        writer.save_snapshot(&path, &snapshot("r1")).await.unwrap();
        drop(writer);
        let index_dir = data.path().join(INDEX_DIR);
        let registry_before = fs::read(index_dir.join(REGISTRY_FILE)).unwrap();

        let store = SqliteMemoryStore::open_read_only(data.path(), "/home/ana").unwrap();
        let diag = store.diagnostics(Some(&path)).await.unwrap();
        let meta = store.meta(&path).await.unwrap();
        let other = tests::repo();
        let other_path = other.path().to_string_lossy().to_string();
        store.diagnostics(Some(&other_path)).await.unwrap();
        let write = store.save_snapshot(&path, &snapshot("r2")).await;

        assert_eq!(diag.schema_version, Some(SCHEMA_VERSION));
        assert_eq!(diag.revisions, 1);
        assert_eq!(meta.files, 1);
        assert_eq!(meta.indexed_rev.as_deref(), Some("r1"));
        assert_eq!(write.unwrap_err().code, "memory.read-only");
        assert!(!other.path().join(".git/arka/meta.json").exists());
        assert_eq!(
            fs::read(index_dir.join(REGISTRY_FILE)).unwrap(),
            registry_before,
            "el registro no cambia"
        );
    }

    #[tokio::test]
    async fn f_21_33_guarda_y_filtra_notas_por_ruta() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        store
            .save_insight(&path, &insight("a", "2026-01-01", &["src/memory/a.rs"]))
            .await
            .unwrap();
        store
            .save_insight(&path, &insight("b", "2026-02-01", &["src/memoryx/b.rs"]))
            .await
            .unwrap();
        // Reescribir una nota la sustituye.
        store
            .save_insight(&path, &insight("a", "2026-01-01", &["src/memory/a.rs"]))
            .await
            .unwrap();
        let all = store.insights(&path, 10, None).await.unwrap();
        assert_eq!(
            all.iter().map(|n| n.sha.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        let memory = store.insights(&path, 10, Some("src/memory")).await.unwrap();
        assert_eq!(memory.len(), 1, "el prefijo respeta los límites de carpeta");
        assert_eq!(memory[0].sha, "a");
        assert_eq!(store.reviewed_shas(&path).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn f_21_34_bandeja_persiste_reintenta_y_se_borra_con_la_memoria() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        let note = |sha: &str| ExternalNote {
            sha: sha.into(),
            key: format!("arka/commit/{sha}"),
            kind: "discovery".into(),
            title: sha.into(),
            content: "c".into(),
        };
        assert!(!store.publish_enabled(&path, "engram").await.unwrap());
        store
            .set_publish_enabled(&path, "engram", true)
            .await
            .unwrap();
        assert!(store.publish_enabled(&path, "engram").await.unwrap());

        store
            .enqueue(&path, "engram", &note("a"), 100)
            .await
            .unwrap();
        store
            .enqueue(&path, "engram", &note("b"), 200)
            .await
            .unwrap();
        // Volver a encolar sustituye, no duplica.
        store
            .enqueue(&path, "engram", &note("a"), 100)
            .await
            .unwrap();
        let due = store.due(&path, "engram", 150, 10).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].note, note("a"));

        store
            .mark_failed(&path, "engram", "a", 1, Some(500), "HTTP 500")
            .await
            .unwrap();
        // A los 300 s solo toca «b»; «a» espera a su reintento (500 s).
        let due = store.due(&path, "engram", 300, 10).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].note.sha, "b");
        let due = store.due(&path, "engram", 600, 10).await.unwrap();
        assert_eq!(due.len(), 2);
        assert_eq!(due.iter().find(|e| e.note.sha == "a").unwrap().attempts, 1);
        assert_eq!(
            store.last_error(&path, "engram").await.unwrap().as_deref(),
            Some("HTTP 500")
        );
        store
            .mark_failed(&path, "engram", "a", 5, None, "HTTP 500")
            .await
            .unwrap();
        store
            .mark_published(&path, "engram", "b", 700)
            .await
            .unwrap();
        assert_eq!(
            store.counts(&path, "engram").await.unwrap(),
            OutboxCounts {
                pending: 0,
                published: 1,
                failed: 1
            }
        );
        assert_eq!(store.retry_failed(&path, "engram", 800).await.unwrap(), 1);
        assert_eq!(store.known(&path, "engram").await.unwrap().len(), 2);
        // Otro destino no ve nada.
        assert!(store.known(&path, "otro").await.unwrap().is_empty());

        store.delete(&path).await.unwrap();
        assert!(store.known(&path, "engram").await.unwrap().is_empty());
        assert!(!store.publish_enabled(&path, "engram").await.unwrap());
    }

    #[tokio::test]
    async fn f_21_33_ajustes_de_revision_persisten_y_se_borran_con_la_memoria() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        assert!(!store.review_settings(&path).await.unwrap().auto);
        let mut settings = ReviewSettings::default();
        settings.set_auto(true, 42);
        settings.consume("2026-12-10", 3);
        store.save_review_settings(&path, &settings).await.unwrap();
        assert_eq!(store.review_settings(&path).await.unwrap(), settings);
        store
            .save_insight(&path, &insight("a", "2026-01-01", &["x.rs"]))
            .await
            .unwrap();
        store.delete(&path).await.unwrap();
        assert!(store.insights(&path, 10, None).await.unwrap().is_empty());
        assert!(!store.review_settings(&path).await.unwrap().auto);
    }

    /// Un repositorio sin memoria no gana carpeta, base ni registro por consultar su estado.
    #[tokio::test]
    async fn f_21_33_leer_notas_ajustes_y_bandeja_no_crea_el_indice() {
        let (dir, store) = store();
        let repo = tempdir().unwrap();
        fs::create_dir_all(repo.path().join(".git")).unwrap();
        let path = repo.path().to_string_lossy().to_string();
        assert!(!store.review_settings(&path).await.unwrap().auto);
        assert!(store.reviewed_shas(&path).await.unwrap().is_empty());
        assert!(store.insights(&path, 10, None).await.unwrap().is_empty());
        assert!(!store.publish_enabled(&path, "engram").await.unwrap());
        assert!(store.due(&path, "engram", 1, 10).await.unwrap().is_empty());
        assert_eq!(store.counts(&path, "engram").await.unwrap().pending, 0);
        assert!(store.known(&path, "engram").await.unwrap().is_empty());
        assert_eq!(store.last_error(&path, "engram").await.unwrap(), None);
        assert!(!repo.path().join(".git/arka").exists());
        let folders = fs::read_dir(dir.path().join(INDEX_DIR))
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_dir())
            .count();
        assert_eq!(folders, 0);
    }

    /// `OR`, `AND` y `NOT` son palabras de lo que se busca, no operadores de FTS5.
    #[tokio::test]
    async fn f_21_4_buscar_palabras_reservadas_de_fts_usa_el_indice() {
        let (_dir, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        let mut snap = snapshot("r1");
        snap.nodes[0].label = "parse_config".into();
        store.save_snapshot(&path, &snap).await.unwrap();
        for query in [
            "config OR nada",
            "config NOT nada",
            "NEAR parse_con",
            "parse_config",
        ] {
            let page = store.search(&path, query, 10, None).await.unwrap();
            assert_eq!(page.total, 1, "{query}");
        }
    }

    /// Desplazar un archivo cambia el id de sus nodos: borrarlos del índice de texto no puede
    /// costar un recorrido completo por nodo (antes, minutos con el candado de escritura tomado).
    #[tokio::test]
    async fn f_21_3_reindexar_un_repo_grande_no_recorre_el_indice_por_nodo() {
        const NODES: usize = 50_000;
        let (_dir, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        let big = |shift: usize| {
            let mut snap = snapshot("r1");
            let base = snap.nodes[0].clone();
            snap.nodes = (0..NODES)
                .map(|i| {
                    let line = if i < NODES / 10 { i + shift } else { i };
                    Node {
                        id: format!("function:src/a.rs:{line}:f{i}"),
                        label: format!("f{i}"),
                        start_line: line as u32,
                        ..base.clone()
                    }
                })
                .collect();
            snap
        };
        store.save_snapshot(&path, &big(0)).await.unwrap();
        let started = std::time::Instant::now();
        store.save_snapshot(&path, &big(1)).await.unwrap();
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
        for (query, total) in [("f0", 1), ("f49999", 1)] {
            assert_eq!(
                store.search(&path, query, 5, None).await.unwrap().total,
                total
            );
        }
        let conn = store.open_index(&path).unwrap().2;
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM nodes_fts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, NODES as i64);
    }

    #[tokio::test]
    async fn f_21_2_publica_y_lee_una_revision_completa() {
        let (data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        store.save_snapshot(&path, &snapshot("r1")).await.unwrap();
        let loaded = store.load_snapshot(&path, None).await.unwrap().unwrap();
        assert_eq!(loaded.rev, "r1");
        assert_eq!(loaded.nodes.len(), 1);
        assert_eq!(loaded.edges.len(), 1);
        let meta = store.meta(&path).await.unwrap();
        assert_eq!(meta.indexed_rev.as_deref(), Some("r1"));
        assert!(meta.size_bytes > 0);
        assert!(data.path().join("memoria").exists());
        let page = store.search(&path, "foo", 10, None).await.unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.hits[0].node.label, "foo");
        assert_eq!(page.hits[0].consumers, 1);
    }

    /// Snapshot con `n` símbolos `foo_i`, cada uno con un consumidor y un test.
    fn wide_snapshot(rev: &str, n: usize) -> Snapshot {
        let mut snap = snapshot(rev);
        snap.nodes.clear();
        snap.edges.clear();
        for i in 0..n {
            let id = format!("function:src/a.rs:{i}:foo_{i}");
            snap.nodes.push(Node {
                id: id.clone(),
                kind: NodeKind::Function,
                label: format!("foo_{i}"),
                path: "src/a.rs".into(),
                start_line: i as u32,
                end_line: i as u32,
                rev: rev.into(),
                module: "src".into(),
                confidence: Confidence::Extracted,
                token_estimate: 5,
                attrs: Default::default(),
            });
            for (src, kind) in [("caller", EdgeKind::Calls), ("test_foo", EdgeKind::Tests)] {
                snap.edges.push(Edge {
                    src: format!("function:src/a.rs:0:{src}_{i}"),
                    dst: id.clone(),
                    kind,
                    confidence: Confidence::Inferred,
                    weight: 1,
                });
            }
        }
        snap
    }

    #[tokio::test]
    async fn f_21_4_meta_usa_un_solo_select_y_se_cachea_hasta_publicar() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        store.save_snapshot(&path, &snapshot("r1")).await.unwrap();

        query_trace::reset();
        let meta = store.meta(&path).await.unwrap();
        assert_eq!(meta.indexed_rev.as_deref(), Some("r1"));
        assert_eq!(
            (meta.symbols, meta.edges, meta.gaps, meta.files),
            (1, 1, 1, 1)
        );
        assert_eq!(query_trace::selects(), 1, "un único SELECT agregado");

        query_trace::reset();
        assert_eq!(store.meta(&path).await.unwrap(), meta);
        assert_eq!(
            query_trace::selects(),
            0,
            "la segunda lectura sale de la caché"
        );

        store
            .save_snapshot(&path, &wide_snapshot("r2", 3))
            .await
            .unwrap();
        let fresh = store.meta(&path).await.unwrap();
        assert_eq!(fresh.indexed_rev.as_deref(), Some("r2"));
        assert_eq!((fresh.symbols, fresh.tests, fresh.edges), (3, 0, 6));
        assert!(!store.set_enabled(&path, false).await.unwrap().enabled);
        assert!(!store.meta(&path).await.unwrap().enabled);
    }

    #[tokio::test]
    async fn f_21_4_search_resuelve_consumidores_y_tests_en_una_consulta() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        store
            .save_snapshot(&path, &wide_snapshot("r1", 60))
            .await
            .unwrap();
        query_trace::reset();
        let page = store.search(&path, "foo", 50, None).await.unwrap();
        assert_eq!(page.hits.len(), 50);
        assert_eq!(page.total, 60);
        assert!(page.hits.iter().all(|h| h.consumers == 1 && h.tests == 1));
        assert!(
            query_trace::selects() <= 3,
            "total + página + agregado, no N+1: {}",
            query_trace::selects()
        );
    }

    #[tokio::test]
    async fn f_21_2_elimina_solo_su_base_y_su_registro() {
        let (_data, store) = store();
        let one = repo();
        let two = repo();
        let a = one.path().to_string_lossy().to_string();
        let b = two.path().to_string_lossy().to_string();
        store.save_snapshot(&a, &snapshot("r1")).await.unwrap();
        store.save_snapshot(&b, &snapshot("r1")).await.unwrap();
        let info = store.delete_info(&a, false).await.unwrap();
        assert!(info.size_bytes > 0);
        store.delete(&a).await.unwrap();
        assert!(store.load_snapshot(&a, None).await.unwrap().is_none());
        assert!(store.load_snapshot(&b, None).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn f_21_2_gc_y_desactivacion_por_identidad() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        store.save_snapshot(&path, &snapshot("r1")).await.unwrap();
        let meta = store.set_enabled(&path, false).await.unwrap();
        assert!(!meta.enabled);
        let meta = store.gc(&path).await.unwrap();
        assert!(meta.size_bytes > 0);
    }

    #[tokio::test]
    async fn f_21_16_borrar_desactiva_hasta_crear_memoria_de_nuevo() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        store.save_snapshot(&path, &snapshot("r1")).await.unwrap();
        store.delete(&path).await.unwrap();
        let meta = store.meta(&path).await.unwrap();
        assert!(!meta.enabled);
        assert!(meta.indexed_rev.is_none());
        let meta = store.set_enabled(&path, true).await.unwrap();
        assert!(meta.enabled);
    }

    #[tokio::test]
    async fn f_21_2_los_worktrees_comparten_base_y_separan_snapshot() {
        let (_data, store) = store();
        let main = repo();
        let wt = tempdir().unwrap();
        std::fs::create_dir_all(main.path().join(".git/worktrees/wt")).unwrap();
        std::fs::write(
            wt.path().join(".git"),
            format!("gitdir: {}/.git/worktrees/wt\n", main.path().display()),
        )
        .unwrap();
        let a = main.path().to_string_lossy().to_string();
        let b = wt.path().to_string_lossy().to_string();
        let (id_a, _) = repo_identity(main.path());
        let (id_b, _) = repo_identity(wt.path());
        assert_eq!(id_a, id_b);
        store.save_snapshot(&a, &snapshot("r-main")).await.unwrap();
        store.save_snapshot(&b, &snapshot("r-wt")).await.unwrap();
        store.save_snapshot(&b, &snapshot("r-wt2")).await.unwrap();
        for (path, rev) in [(&a, "r-main"), (&b, "r-wt2")] {
            let loaded = store.load_snapshot(path, None).await.unwrap().unwrap();
            assert_eq!(loaded.rev, rev);
            assert_eq!(loaded.nodes.len(), 1);
            assert_eq!(loaded.nodes[0].rev, rev);
            let page = store.search(path, "foo", 10, None).await.unwrap();
            assert_eq!(page.total, 1);
            assert_eq!(page.hits.len(), 1);
            assert_eq!(page.hits[0].node.rev, rev);
            assert_eq!(page.hits[0].consumers, 1);
        }
        // La misma identidad resuelve el índice compartido sin duplicar la base.
        let id = store.repo_id(&a).unwrap();
        assert!(store.index_path(&id).exists());
    }

    fn wide_files_snapshot(rev: &str, files: usize, changed: Option<usize>) -> Snapshot {
        let mut snap = Snapshot {
            rev: rev.into(),
            ..Snapshot::default()
        };
        for i in 0..files {
            let path = format!("src/f{i}.rs");
            let label = if changed == Some(i) {
                format!("g{i}")
            } else {
                format!("f{i}")
            };
            let id = format!("function:{path}:1:{label}");
            snap.files.push(FileFingerprint {
                path: path.clone(),
                hash: if changed == Some(i) { "h2" } else { "h1" }.into(),
                size: 10,
                modified_ms: 1,
            });
            snap.nodes.push(Node {
                id: id.clone(),
                kind: NodeKind::Function,
                label,
                path,
                start_line: 1,
                end_line: 2,
                rev: rev.into(),
                module: "src".into(),
                ..Node::default()
            });
            if i > 0 {
                snap.edges.push(Edge {
                    src: id.clone(),
                    dst: "function:src/f0.rs:1:f0".into(),
                    kind: EdgeKind::Calls,
                    confidence: Confidence::Inferred,
                    weight: 1,
                });
            }
            snap.gaps.push(Gap {
                node: id,
                fact: "sin tests".into(),
            });
        }
        snap
    }

    /// F-21.3: tamaño y fecha son `u64`; deben volver intactos o la pasada incremental
    /// releería (o perdería, pues las filas ilegibles se descartan) esos archivos.
    /// F-21.2: la identidad derivada de la ruta nombra la base en disco; si cambiara el
    /// formato del hash, los índices existentes quedarían huérfanos.
    #[test]
    fn f_21_2_la_identidad_por_ruta_es_sha256_hex_estable() {
        // Vector SHA-256 de "abc" (FIPS 180-2), truncado a 24 caracteres.
        assert_eq!(
            path_identity(Path::new("abc")),
            "path-ba7816bf8f01cfea414140de"
        );
    }

    #[tokio::test]
    async fn f_21_3_las_huellas_conservan_enteros_de_64_bits() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        let mut snap = snapshot("r1");
        snap.files[0].size = u64::from(u32::MAX) + 1;
        snap.files[0].modified_ms = i64::MAX as u64;
        store.persist(&path, &snap).unwrap();
        let loaded = store.load_snapshot(&path, None).await.unwrap().unwrap();
        assert_eq!(loaded.files, snap.files);
    }

    #[tokio::test]
    async fn f_21_3_cambiar_un_archivo_no_reescribe_los_demas() {
        let (_data, store) = store();
        let repo = repo();
        let path = repo.path().to_string_lossy().to_string();
        let first = store
            .persist(&path, &wide_files_snapshot("r1", 50, None))
            .unwrap();
        assert!(first >= 200, "la primera pasada escribe todo ({first})");
        let again = store
            .persist(&path, &wide_files_snapshot("r1", 50, None))
            .unwrap();
        assert!(
            again <= 2,
            "sin cambios solo se toca revisión/meta ({again})"
        );
        let changed = store
            .persist(&path, &wide_files_snapshot("r1", 50, Some(7)))
            .unwrap();
        // Archivo + nodo (y su FTS) + arista + gap del archivo cambiado, más revisión/meta.
        assert!(
            changed <= 14,
            "solo se reescribe el archivo cambiado ({changed})"
        );
        let loaded = store.load_snapshot(&path, None).await.unwrap().unwrap();
        assert_eq!(loaded.nodes.len(), 50);
        assert!(loaded.nodes.iter().any(|n| n.label == "g7"));
        assert!(!loaded.nodes.iter().any(|n| n.label == "f7"));
        assert_eq!(loaded.edges.len(), 49);
        assert_eq!(loaded.gaps.len(), 50);
        assert_eq!(store.search(&path, "g7", 10, None).await.unwrap().total, 1);
        let f7 = store.search(&path, "f7", 10, None).await.unwrap();
        assert!(
            f7.hits.iter().all(|h| h.node.label == "g7"),
            "sin FTS huérfano"
        );
        // Borrar archivos elimina sus filas; un HEAD nuevo se publica entero.
        store
            .persist(&path, &wide_files_snapshot("r2", 40, None))
            .unwrap();
        let loaded = store.load_snapshot(&path, None).await.unwrap().unwrap();
        assert_eq!(loaded.rev, "r2");
        assert_eq!(loaded.nodes.len(), 40);
        assert_eq!(loaded.files.len(), 40);
        assert_eq!(loaded.edges.len(), 39);
        assert_eq!(store.search(&path, "f45", 10, None).await.unwrap().total, 0);
    }

    #[test]
    fn f_21_2_migra_v3_conservando_nodos_y_reconstruyendo_fts() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE nodes(id TEXT PRIMARY KEY, kind TEXT, label TEXT, path TEXT,
                start_line INTEGER, end_line INTEGER, rev TEXT, worktree_id TEXT, module TEXT,
                confidence TEXT, token_estimate INTEGER, attrs_json TEXT);
             CREATE VIRTUAL TABLE nodes_fts USING fts5(id UNINDEXED, worktree_id UNINDEXED, label, path, module);
             INSERT INTO nodes VALUES('n','function','foo','a.rs',1,2,'r','wt','src','extracted',5,'{}');
             INSERT INTO nodes_fts VALUES('n','antiguo','foo','a.rs','src');
             PRAGMA user_version=3;",
        )
        .unwrap();
        SqliteMemoryStore::migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        let rows: Vec<String> = conn
            .prepare("SELECT worktree_id FROM nodes_fts WHERE nodes_fts MATCH 'foo'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows, ["wt"]);
        let rev: String = conn
            .query_row(
                "SELECT rev FROM nodes WHERE worktree_id='wt' AND id='n'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rev, "r");
    }

    #[test]
    fn f_21_2_identidad_estable_en_meta_json_y_worktrees() {
        let repo = repo();
        let (id1, _) = repo_identity(repo.path());
        let (id2, _) = repo_identity(repo.path());
        assert_eq!(id1, id2);
        let meta = fs::read_to_string(repo.path().join(".git/arka/meta.json")).unwrap();
        assert!(meta.contains(&id1));
    }

    /// #338: dos procesos que abren el repo a la vez acaban con el mismo `repoId`.
    #[test]
    fn issue_338_identidad_concurrente_crea_un_solo_repo_id() {
        let repo = repo();
        let path = repo.path().to_path_buf();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let ids: Vec<String> = (0..8)
            .map(|_| {
                let path = path.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    repo_identity(&path).0
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        assert!(ids.iter().all(|id| id == &ids[0]), "{ids:?}");
        let meta = fs::read_to_string(path.join(".git/arka/meta.json")).unwrap();
        assert!(meta.contains(&ids[0]));
    }

    /// #338: un `meta.json` corrupto (p. ej. vacío tras un corte) se reemplaza entero.
    #[test]
    fn issue_338_meta_json_corrupto_se_reescribe_de_forma_atomica() {
        let repo = repo();
        let dir = repo.path().join(".git/arka");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("meta.json"), "").unwrap();
        let (id, _) = repo_identity(repo.path());
        let meta = fs::read_to_string(dir.join("meta.json")).unwrap();
        assert!(meta.contains(&id));
        assert_eq!(repo_identity(repo.path()).0, id);
        let leftovers = fs::read_dir(&dir).unwrap().count();
        assert_eq!(leftovers, 1, "sin temporales sueltos");
    }
}
