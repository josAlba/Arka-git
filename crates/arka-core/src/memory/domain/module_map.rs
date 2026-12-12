//! F-21.4: mapa de módulos de la memoria (puro y determinista).
//!
//! Agrega el índice por módulo lógico (`grupo::módulo`): tamaño, tests, funciones sin test,
//! aristas ambiguas, dependencias entre módulos y lo que la IA dijo de los commits que lo tocan
//! (F-21.33). La UI solo pinta.

use std::collections::{BTreeMap, BTreeSet};

use arka_contract::{CommitInsightDto, ModuleLinkDto, ModuleMapDto, ModuleNodeDto};

use super::rust::module_for_path;
use super::types::{Confidence, EdgeKind, NodeKind, Snapshot};

/// Módulos que se pintan como mucho.
pub const MAX_MODULES: usize = 60;
const CENTRAL: usize = 3;

/// Crate o carpeta de primer nivel de una ruta (`crates/arka-core/src/x.rs` → `arka-core`).
pub fn group_for_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').filter(|p| !p.is_empty()).collect();
    if let Some(src) = parts.iter().position(|p| *p == "src")
        && src > 0
    {
        return parts[src - 1].to_string();
    }
    if parts.len() > 1 {
        parts[0].to_string()
    } else {
        "root".into()
    }
}

/// Identificador estable del módulo de una ruta. Coincide en el mapa y en la línea de tiempo.
pub fn module_key(path: &str) -> String {
    format!("{}::{}", group_for_path(path), module_for_path(path))
}

fn label_for(group: &str, module: &str) -> String {
    if module == "src" || module == "root" || module.is_empty() {
        group.to_string()
    } else {
        module.to_string()
    }
}

fn common_dir(paths: &BTreeSet<String>) -> String {
    let mut iter = paths.iter();
    let Some(first) = iter.next() else {
        return String::new();
    };
    let mut prefix: Vec<&str> = first.split('/').collect();
    prefix.pop();
    for path in iter {
        let parts: Vec<&str> = path.split('/').collect();
        let same = prefix
            .iter()
            .zip(parts.iter())
            .take_while(|(a, b)| a == b)
            .count();
        prefix.truncate(same.min(parts.len().saturating_sub(1)));
    }
    prefix.join("/")
}

#[derive(Default)]
struct Acc {
    group: String,
    module: String,
    files: BTreeSet<String>,
    symbols: u32,
    tests: u32,
    untested: u32,
    ambiguous: u32,
    central: Vec<(u64, String)>,
    commits: u32,
    risks: u32,
    last_change: Option<String>,
}

/// Módulos (sin repetir, en orden) que toca una lista de rutas.
pub fn modules_for_paths(paths: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    paths
        .iter()
        .map(|p| module_key(p))
        .filter(|k| seen.insert(k.clone()))
        .collect()
}

pub fn build_module_map(
    repo: &str,
    snapshot: &Snapshot,
    insights: &[CommitInsightDto],
    stale: bool,
) -> ModuleMapDto {
    let mut acc: BTreeMap<String, Acc> = BTreeMap::new();
    let mut node_module: BTreeMap<&str, String> = BTreeMap::new();
    let index = snapshot.index();
    let mut incoming: BTreeMap<&str, u64> = BTreeMap::new();
    for edge in &snapshot.edges {
        if matches!(edge.kind, EdgeKind::Calls | EdgeKind::Uses) {
            *incoming.entry(edge.dst.as_str()).or_default() += 1;
        }
    }
    for node in &snapshot.nodes {
        if node.path.is_empty() || matches!(node.kind, NodeKind::Repository) {
            continue;
        }
        let key = module_key(&node.path);
        node_module.insert(node.id.as_str(), key.clone());
        let entry = acc.entry(key).or_insert_with(|| Acc {
            group: group_for_path(&node.path),
            module: module_for_path(&node.path),
            ..Acc::default()
        });
        entry.files.insert(node.path.clone());
        if node.confidence == Confidence::Ambiguous {
            entry.ambiguous += 1;
        }
        match node.kind {
            NodeKind::Module | NodeKind::File | NodeKind::Doc => {}
            NodeKind::Test => entry.tests += 1,
            _ => {
                entry.symbols += 1;
                if node.kind.is_callable() && index.test_count(&node.id) == 0 {
                    entry.untested += 1;
                }
                let score = incoming.get(node.id.as_str()).copied().unwrap_or(0);
                entry.central.push((score, node.label.clone()));
            }
        }
    }
    for edge in &snapshot.edges {
        if edge.confidence == Confidence::Ambiguous
            && let Some(m) = node_module.get(edge.src.as_str())
            && let Some(entry) = acc.get_mut(m)
        {
            entry.ambiguous += 1;
        }
    }
    for insight in insights {
        for key in modules_for_paths(&insight.paths) {
            if let Some(entry) = acc.get_mut(&key) {
                entry.commits += 1;
                entry.risks += insight.risks.len() as u32;
                if entry.last_change.as_deref() < Some(insight.date.as_str()) {
                    entry.last_change = Some(insight.date.clone());
                }
            }
        }
    }

    let mut links: BTreeMap<(String, String), u32> = BTreeMap::new();
    for edge in &snapshot.edges {
        if !matches!(
            edge.kind,
            EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Implements
        ) {
            continue;
        }
        let (Some(from), Some(to)) = (
            node_module.get(edge.src.as_str()),
            node_module.get(edge.dst.as_str()),
        ) else {
            continue;
        };
        if from != to {
            *links.entry((from.clone(), to.clone())).or_default() += edge.weight.max(1);
        }
    }

    // Relevancia: tamaño, riesgos y cambios. Determinista con desempate por id.
    let mut ranked: Vec<(u64, String)> = acc
        .iter()
        .filter(|(_, a)| a.symbols + a.tests > 0)
        .map(|(k, a)| {
            (
                u64::from(a.symbols) + u64::from(a.risks) * 5 + u64::from(a.commits) * 2,
                k.clone(),
            )
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let omitted = ranked.len().saturating_sub(MAX_MODULES) as u32;
    let kept: BTreeSet<String> = ranked
        .into_iter()
        .take(MAX_MODULES)
        .map(|(_, k)| k)
        .collect();

    let modules = kept
        .iter()
        .filter_map(|key| acc.remove(key).map(|a| (key, a)))
        .map(|(key, mut a)| {
            a.central
                .sort_by(|x, y| y.0.cmp(&x.0).then_with(|| x.1.cmp(&y.1)));
            a.central.dedup_by(|x, y| x.1 == y.1);
            ModuleNodeDto {
                id: key.clone(),
                label: label_for(&a.group, &a.module),
                group: a.group,
                path: common_dir(&a.files),
                files: a.files.len() as u32,
                symbols: a.symbols,
                tests: a.tests,
                untested: a.untested,
                ambiguous: a.ambiguous,
                central: a
                    .central
                    .into_iter()
                    .take(CENTRAL)
                    .map(|(_, l)| l)
                    .collect(),
                commits: a.commits,
                risks: a.risks,
                last_change: a.last_change,
            }
        })
        .collect();
    let links = links
        .into_iter()
        .filter(|((f, t), _)| kept.contains(f) && kept.contains(t))
        .map(|((from, to), weight)| ModuleLinkDto { from, to, weight })
        .collect();

    ModuleMapDto {
        repo: repo.into(),
        indexed_rev: (!snapshot.rev.is_empty()).then(|| snapshot.rev.clone()),
        stale,
        modules,
        links,
        omitted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::domain::types::{Edge, Node};

    fn node(id: &str, kind: NodeKind, path: &str, label: &str) -> Node {
        Node {
            id: id.into(),
            kind,
            label: label.into(),
            path: path.into(),
            module: module_for_path(path),
            ..Node::default()
        }
    }

    fn edge(src: &str, dst: &str, kind: EdgeKind) -> Edge {
        Edge {
            src: src.into(),
            dst: dst.into(),
            kind,
            weight: 1,
            ..Edge::default()
        }
    }

    fn sample() -> Snapshot {
        Snapshot {
            rev: "abc".into(),
            nodes: vec![
                node(
                    "f1",
                    NodeKind::Function,
                    "crates/core/src/memory/a.rs",
                    "index",
                ),
                node(
                    "f2",
                    NodeKind::Function,
                    "crates/core/src/memory/b.rs",
                    "search",
                ),
                node(
                    "t1",
                    NodeKind::Test,
                    "crates/core/src/memory/a.rs",
                    "test_index",
                ),
                node(
                    "f3",
                    NodeKind::Function,
                    "crates/ui/src/screens/m.rs",
                    "view",
                ),
                node(
                    "f4",
                    NodeKind::Struct,
                    "crates/ui/src/screens/m.rs",
                    "State",
                ),
            ],
            edges: vec![
                edge("t1", "f1", EdgeKind::Tests),
                edge("f3", "f1", EdgeKind::Calls),
                edge("f3", "f2", EdgeKind::Calls),
                edge("f2", "f1", EdgeKind::Calls),
            ],
            ..Snapshot::default()
        }
    }

    #[test]
    fn f_21_4_agrupa_por_crate_y_modulo() {
        assert_eq!(
            group_for_path("crates/arka-core/src/memory/x.rs"),
            "arka-core"
        );
        assert_eq!(
            module_key("crates/arka-core/src/memory/x.rs"),
            "arka-core::memory"
        );
        assert_eq!(group_for_path("docs/adr/1.md"), "docs");
        assert_eq!(group_for_path("README.md"), "root");
        // La raíz de cada crate no se mezcla con la de otro.
        assert_ne!(
            module_key("crates/a/src/lib.rs"),
            module_key("crates/b/src/lib.rs")
        );
    }

    #[test]
    fn f_21_4_cuenta_simbolos_tests_y_funciones_sin_test() {
        let map = build_module_map("/r", &sample(), &[], false);
        let memory = map.modules.iter().find(|m| m.id == "core::memory").unwrap();
        assert_eq!(memory.label, "memory");
        assert_eq!(memory.symbols, 2);
        assert_eq!(memory.tests, 1);
        assert_eq!(memory.untested, 1); // search no tiene test
        assert_eq!(memory.files, 2);
        assert_eq!(memory.path, "crates/core/src/memory");
        assert_eq!(memory.central.first().map(String::as_str), Some("index"));
        assert_eq!(map.indexed_rev.as_deref(), Some("abc"));
    }

    #[test]
    fn f_21_4_agrega_dependencias_entre_modulos_sin_bucles() {
        let map = build_module_map("/r", &sample(), &[], false);
        assert_eq!(
            map.links,
            vec![ModuleLinkDto {
                from: "ui::screens".into(),
                to: "core::memory".into(),
                weight: 2
            }]
        );
    }

    #[test]
    fn f_21_4_suma_commits_y_riesgos_de_la_ia() {
        let insight = CommitInsightDto {
            date: "2026-12-01".into(),
            paths: vec![
                "crates/core/src/memory/a.rs".into(),
                "crates/core/src/memory/b.rs".into(),
            ],
            risks: vec!["r1".into(), "r2".into()],
            ..CommitInsightDto::default()
        };
        let map = build_module_map("/r", &sample(), &[insight], false);
        let memory = map.modules.iter().find(|m| m.id == "core::memory").unwrap();
        assert_eq!(memory.commits, 1);
        assert_eq!(memory.risks, 2);
        assert_eq!(memory.last_change.as_deref(), Some("2026-12-01"));
    }

    #[test]
    fn f_21_4_limita_los_modulos_y_dice_cuantos_omite() {
        let mut snapshot = Snapshot::default();
        for i in 0..(MAX_MODULES + 5) {
            snapshot.nodes.push(node(
                &format!("f{i}"),
                NodeKind::Function,
                &format!("crates/c/src/m{i:03}/x.rs"),
                "f",
            ));
        }
        let map = build_module_map("/r", &snapshot, &[], true);
        assert_eq!(map.modules.len(), MAX_MODULES);
        assert_eq!(map.omitted, 5);
        assert!(map.stale);
    }

    #[test]
    fn f_21_4_modulos_de_unas_rutas_sin_repetir() {
        let paths = vec![
            "crates/c/src/a/x.rs".to_string(),
            "crates/c/src/a/y.rs".to_string(),
            "crates/c/src/b/z.rs".to_string(),
        ];
        assert_eq!(modules_for_paths(&paths), vec!["c::a", "c::b"]);
    }
}
