//! Modelo del índice de contexto (F-21). Sin E/S: estos tipos los producen los adaptadores.

use std::collections::{BTreeMap, BTreeSet};

use arka_contract::ConfidenceDto;
use serde::{Deserialize, Serialize};

/// Tipo de nodo. El esquema admite tipos nuevos sin migración (M02).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Repository,
    Module,
    Function,
    Method,
    Struct,
    Enum,
    Trait,
    TypeAlias,
    Const,
    Static,
    Macro,
    Test,
    Doc,
    File,
    Other(String),
}

impl NodeKind {
    pub fn as_str(&self) -> &str {
        match self {
            NodeKind::Repository => "repository",
            NodeKind::Module => "module",
            NodeKind::Function => "function",
            NodeKind::Method => "method",
            NodeKind::Struct => "struct",
            NodeKind::Enum => "enum",
            NodeKind::Trait => "trait",
            NodeKind::TypeAlias => "type_alias",
            NodeKind::Const => "const",
            NodeKind::Static => "static",
            NodeKind::Macro => "macro",
            NodeKind::Test => "test",
            NodeKind::Doc => "doc",
            NodeKind::File => "file",
            NodeKind::Other(s) => s,
        }
    }

    pub fn is_callable(&self) -> bool {
        matches!(self, NodeKind::Function | NodeKind::Method | NodeKind::Test)
    }

    pub fn is_test(&self) -> bool {
        matches!(self, NodeKind::Test)
    }
}

/// Tipo de arista. Los tipos desconocidos se conservan (`Other`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Calls,
    Uses,
    Implements,
    Tests,
    Documents,
    Contains,
    MentionedIn,
    Other(String),
}

impl EdgeKind {
    pub fn as_str(&self) -> &str {
        match self {
            EdgeKind::Calls => "calls",
            EdgeKind::Uses => "uses",
            EdgeKind::Implements => "implements",
            EdgeKind::Tests => "tests",
            EdgeKind::Documents => "documents",
            EdgeKind::Contains => "contains",
            EdgeKind::MentionedIn => "mentioned_in",
            EdgeKind::Other(s) => s,
        }
    }
}

/// F-21: confianza explícita de un hecho.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Confidence {
    #[default]
    Extracted,
    Inferred,
    Ambiguous,
}

impl From<Confidence> for ConfidenceDto {
    fn from(c: Confidence) -> Self {
        match c {
            Confidence::Extracted => ConfidenceDto::Extracted,
            Confidence::Inferred => ConfidenceDto::Inferred,
            Confidence::Ambiguous => ConfidenceDto::Ambiguous,
        }
    }
}

/// Nodo del índice. Nunca guarda el archivo completo: ruta, span, hash y extracto acotado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub label: String,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub rev: String,
    /// Módulo lógico (crate/módulo) para agregar el repo map.
    pub module: String,
    pub confidence: Confidence,
    pub token_estimate: u32,
    pub attrs: BTreeMap<String, String>,
}

impl Default for NodeKind {
    fn default() -> Self {
        NodeKind::Other("unknown".into())
    }
}

/// Arista entre nodos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub src: String,
    pub dst: String,
    pub kind: EdgeKind,
    pub confidence: Confidence,
    pub weight: u32,
}

impl Default for EdgeKind {
    fn default() -> Self {
        EdgeKind::Other("unknown".into())
    }
}

/// Hecho negativo («sin consumidores», «sin tests»…). No se esconde: se devuelve.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub node: String,
    pub fact: String,
}

/// Archivo del manifiesto incremental.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFingerprint {
    pub path: String,
    pub hash: String,
    pub size: u64,
    /// Milisegundos desde la época.
    pub modified_ms: u64,
}

/// Instantánea completa y coherente de una revisión/worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub repo_id: String,
    pub rev: String,
    pub worktree_id: String,
    pub dirty: bool,
    pub indexed_at: String,
    pub files: Vec<FileFingerprint>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub gaps: Vec<Gap>,
}

impl Snapshot {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn nodes_by_label(&self, label: &str) -> Vec<&Node> {
        self.nodes.iter().filter(|n| n.label == label).collect()
    }

    /// Consumidores: aristas entrantes de llamada/uso que vienen de un nodo.
    pub fn consumers_of(&self, id: &str) -> Vec<(&Edge, &Node)> {
        self.edges
            .iter()
            .filter(|e| e.dst == id && matches!(e.kind, EdgeKind::Calls | EdgeKind::Uses))
            .filter_map(|e| self.node(&e.src).map(|n| (e, n)))
            .collect()
    }

    pub fn tests_of(&self, id: &str) -> Vec<&Node> {
        let direct: BTreeSet<&str> = self
            .edges
            .iter()
            .filter(|e| e.dst == id && e.kind == EdgeKind::Tests)
            .map(|e| e.src.as_str())
            .collect();
        direct.into_iter().filter_map(|s| self.node(s)).collect()
    }

    pub fn edges_from(&self, id: &str) -> Vec<&Edge> {
        self.edges.iter().filter(|e| e.src == id).collect()
    }

    pub fn edges_to(&self, id: &str) -> Vec<&Edge> {
        self.edges.iter().filter(|e| e.dst == id).collect()
    }

    pub fn gaps_for(&self, id: &str) -> Vec<&Gap> {
        self.gaps.iter().filter(|g| g.node == id).collect()
    }

    pub fn modules(&self) -> BTreeMap<String, Vec<&Node>> {
        let mut out: BTreeMap<String, Vec<&Node>> = BTreeMap::new();
        for node in &self.nodes {
            if matches!(node.kind, NodeKind::Module | NodeKind::Repository) {
                continue;
            }
            out.entry(node.module.clone()).or_default().push(node);
        }
        out
    }

    pub fn symbols(&self) -> impl Iterator<Item = &Node> {
        self.nodes
            .iter()
            .filter(|n| !matches!(n.kind, NodeKind::Repository | NodeKind::File))
    }
}

/// Resultado de búsqueda con el recuento de consumidores/tests ya resuelto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SymbolHit {
    pub node: Node,
    pub consumers: u64,
    pub tests: u64,
}

/// Metadatos del índice persistido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexMeta {
    pub repo_id: String,
    pub enabled: bool,
    pub indexed_rev: Option<String>,
    pub head_rev: Option<String>,
    pub dirty: bool,
    pub files: u64,
    pub symbols: u64,
    pub edges: u64,
    pub tests: u64,
    pub gaps: u64,
    pub size_bytes: u64,
    pub last_indexed_at: Option<String>,
    pub schema_version: i64,
}

/// Información para el wizard de borrado (M16).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeleteInfo {
    pub repo_id: String,
    pub size_bytes: u64,
    pub running: bool,
}

/// Datos que el adaptador puede verificar sin reparar (M26).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreDiagnostics {
    pub schema_version: Option<i64>,
    pub quick_check: Option<String>,
    pub size_bytes: u64,
    pub permissions: Option<String>,
    pub registry_ok: bool,
    pub absolute_home_paths: u64,
    pub gaps: u64,
    pub revisions: u64,
}

/// Estado vivo de un trabajo de indexación.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobProgress {
    pub repo: String,
    pub running: bool,
    pub phase: String,
    pub progress: Option<u8>,
    pub message: Option<String>,
}
