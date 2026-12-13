//! F-21.24: compilador del repo map (puro y determinista).

use arka_contract::{MemoryRepoMap, RepoMapDto, RepoMapModuleDto, RepoMapSymbolDto};

use super::types::{Node, NodeKind, Snapshot, SnapshotIndex};

/// Presupuesto por defecto si el cliente no lo declara (bytes).
pub const DEFAULT_BUDGET_BYTES: u64 = 24_000;

/// F-21.31: perfiles iniciales por cliente, configurables por el adaptador.
pub fn budget_for_client(client: Option<&str>) -> u64 {
    match client.unwrap_or("").to_ascii_lowercase().as_str() {
        "claude" | "claude-code" => 64_000,
        "codex" => 32_000,
        "opencode" => 48_000,
        "small" => 12_000,
        _ => DEFAULT_BUDGET_BYTES,
    }
}

/// Entrada del repo map.
pub struct RepoMapInput<'a> {
    pub repo: String,
    pub snapshot: &'a Snapshot,
    pub head_rev: Option<String>,
    pub dirty: bool,
    pub budget_bytes: u64,
    pub cursor: Option<String>,
}

fn entry_point(node: &Node) -> bool {
    node.label == "main"
        || node.label == "start"
        || node.path.ends_with("main.rs")
        || node.path.ends_with("lib.rs")
        || node.path.ends_with("main.ts")
}

/// Orden determinista de símbolos por centralidad, tests y entry points.
pub fn ranked_symbols(snapshot: &Snapshot) -> Vec<(u64, &Node)> {
    ranked_with(snapshot, &snapshot.index())
}

/// Como [`ranked_symbols`], reutilizando un índice ya construido (#325).
pub fn ranked_with<'a>(snapshot: &'a Snapshot, index: &SnapshotIndex<'a>) -> Vec<(u64, &'a Node)> {
    let mut out: Vec<(u64, &Node)> = snapshot
        .symbols()
        .filter(|n| !matches!(n.kind, NodeKind::Doc))
        .map(|n| {
            let score = index.centrality(&n.id) * 10
                + index.test_count(&n.id) * 6
                + u64::from(entry_point(n)) * 12
                + if n.kind.is_test() { 1 } else { 3 }
                + u64::from(n.confidence == super::types::Confidence::Extracted) * 2;
            (score, n)
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    out
}

fn dto_symbol(score: u64, node: &Node, index: &SnapshotIndex<'_>) -> RepoMapSymbolDto {
    RepoMapSymbolDto {
        id: node.id.clone(),
        name: node.label.clone(),
        kind: node.kind.as_str().into(),
        path: node.path.clone(),
        line: node.start_line,
        score: score.min(u32::MAX as u64) as u32,
        tests: index.test_count(&node.id),
    }
}

/// Construye el repo map con presupuesto en bytes y truncado explícito.
pub fn build_repo_map(input: RepoMapInput<'_>) -> RepoMapDto {
    let snapshot = input.snapshot;
    let index = snapshot.index();
    let ranked = ranked_with(snapshot, &index);

    let modules = snapshot.modules();
    let mut module_rows: Vec<RepoMapModuleDto> = modules
        .iter()
        .map(|(name, nodes)| {
            let symbols = nodes.len() as u64;
            let entry_points = nodes.iter().filter(|n| entry_point(n)).count() as u64;
            let tests = nodes.iter().filter(|n| n.kind.is_test()).count() as u64;
            let central = nodes.iter().map(|n| index.centrality(&n.id)).sum::<u64>();
            RepoMapModuleDto {
                name: name.clone(),
                path: nodes.first().map(|n| n.path.clone()).unwrap_or_default(),
                symbols,
                entry_points,
                tests,
                centrality: central.min(u32::MAX as u64) as u32,
            }
        })
        .collect();
    module_rows.sort_by(|a, b| {
        b.centrality
            .cmp(&a.centrality)
            .then_with(|| a.name.cmp(&b.name))
    });

    let stale = input
        .head_rev
        .as_deref()
        .is_some_and(|h| !h.is_empty() && h != snapshot.rev);
    let mut out = RepoMapDto {
        repo: input.repo,
        indexed_rev: Some(snapshot.rev.clone()),
        head_rev: input.head_rev,
        stale,
        dirty: input.dirty,
        budget_bytes: input.budget_bytes.max(512),
        used_bytes: 0,
        truncated: false,
        next_cursor: None,
        modules: Vec::new(),
        central_symbols: Vec::new(),
        entry_points: Vec::new(),
        tests: Vec::new(),
        negative_facts: Vec::new(),
    };

    let mut used = 512u64;
    let mut omitted = false;
    let skip = cursor_offset(input.cursor.as_deref());

    for (score, node) in ranked.iter().skip(skip) {
        let row = dto_symbol(*score, node, &index);
        let size = serde_json::to_string(&row)
            .map(|s| s.len() as u64)
            .unwrap_or(128);
        if used + size > out.budget_bytes {
            omitted = true;
            out.next_cursor = Some((skip + out.central_symbols.len() + 1).to_string());
            break;
        }
        used += size;
        if entry_point(node) && out.entry_points.len() < 20 {
            out.entry_points.push(row.clone());
        }
        if node.kind.is_test() && out.tests.len() < 20 {
            out.tests.push(row.clone());
        }
        if out.central_symbols.len() < 80 {
            out.central_symbols.push(row);
        } else {
            omitted = true;
        }
    }

    for module in module_rows {
        let size = serde_json::to_string(&module)
            .map(|s| s.len() as u64)
            .unwrap_or(128);
        if used + size > out.budget_bytes {
            omitted = true;
            break;
        }
        used += size;
        out.modules.push(module);
    }

    if out.central_symbols.iter().any(|s| s.tests == 0) {
        out.negative_facts
            .push("hay símbolos centrales sin tests identificados".into());
    }
    if out.modules.len() < modules.len() {
        out.negative_facts
            .push("repo map truncado por presupuesto".into());
    }
    if snapshot.gaps.iter().any(|g| g.fact.contains("ambigua")) {
        out.negative_facts
            .push("algunas relaciones son ambiguas; se marcan, no se esconden".into());
    }
    out.used_bytes = used.min(out.budget_bytes);
    out.truncated = omitted || used > out.budget_bytes;
    out
}

fn cursor_offset(cursor: Option<&str>) -> usize {
    cursor
        .and_then(|c| c.trim_start_matches("offset:").parse::<usize>().ok())
        .unwrap_or(0)
}

/// Atajo para el handler: construye desde el mensaje y el snapshot.
pub fn repo_map_from(
    msg: &MemoryRepoMap,
    snapshot: &Snapshot,
    head_rev: Option<String>,
    dirty: bool,
) -> RepoMapDto {
    let budget = if msg.budget_bytes > 0 {
        msg.budget_bytes
    } else {
        budget_for_client(msg.client.as_deref())
    };
    build_repo_map(RepoMapInput {
        repo: msg.repo.clone(),
        snapshot,
        head_rev,
        dirty,
        budget_bytes: budget,
        cursor: msg.cursor.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::domain::types::{Confidence, Edge, EdgeKind, Node};

    fn node(id: &str, label: &str, path: &str, kind: NodeKind) -> Node {
        Node {
            id: id.into(),
            kind,
            label: label.into(),
            path: path.into(),
            start_line: 1,
            end_line: 3,
            rev: "r1".into(),
            module: "core".into(),
            confidence: Confidence::Extracted,
            token_estimate: 10,
            attrs: Default::default(),
        }
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            repo_id: "r".into(),
            rev: "r1".into(),
            worktree_id: "w".into(),
            dirty: false,
            indexed_at: String::new(),
            files: vec![],
            nodes: vec![
                node("f:main", "main", "src/main.rs", NodeKind::Function),
                node("f:helper", "helper", "src/lib.rs", NodeKind::Function),
                node("t:helper", "test_helper", "tests/x.rs", NodeKind::Test),
            ],
            edges: vec![
                Edge {
                    src: "t:helper".into(),
                    dst: "f:helper".into(),
                    kind: EdgeKind::Tests,
                    confidence: Confidence::Inferred,
                    weight: 1,
                },
                Edge {
                    src: "f:main".into(),
                    dst: "f:helper".into(),
                    kind: EdgeKind::Calls,
                    confidence: Confidence::Inferred,
                    weight: 1,
                },
            ],
            gaps: vec![],
        }
    }

    #[test]
    fn f_21_24_repo_map_ordena_y_respeta_presupuesto() {
        let snap = snapshot();
        let map = build_repo_map(RepoMapInput {
            repo: "/r".into(),
            snapshot: &snap,
            head_rev: Some("r1".into()),
            dirty: false,
            budget_bytes: 4_000,
            cursor: None,
        });
        assert!(!map.stale);
        assert!(!map.central_symbols.is_empty());
        assert!(map.used_bytes <= map.budget_bytes);
        assert!(map.central_symbols.iter().any(|s| s.name == "helper"));
        assert!(map.central_symbols.iter().any(|s| s.name == "main"));
    }

    #[test]
    fn f_21_24_presupuesto_pequeno_trunca_con_marcador() {
        let snap = snapshot();
        let map = build_repo_map(RepoMapInput {
            repo: "/r".into(),
            snapshot: &snap,
            head_rev: Some("r2".into()),
            dirty: true,
            budget_bytes: 512,
            cursor: None,
        });
        assert!(map.truncated);
        assert!(map.next_cursor.is_some());
        assert!(map.stale && map.dirty);
    }

    /// Grafo sintético determinista (generador congruencial, sin azar real).
    fn synthetic(nodes: usize, edges: usize) -> Snapshot {
        let mut seed = 42u64;
        let mut next = move |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % n
        };
        let kinds = [NodeKind::Function, NodeKind::Struct, NodeKind::Test];
        let mut snap = snapshot();
        snap.nodes = (0..nodes)
            .map(|i| {
                let kind = kinds[i % kinds.len()].clone();
                node(
                    &format!("n{i}"),
                    &format!("sym{i}"),
                    &format!("src/m{}/f{}.rs", i % 40, i % 7),
                    kind,
                )
            })
            .collect();
        let edge_kinds = [EdgeKind::Calls, EdgeKind::Uses, EdgeKind::Tests];
        snap.edges = (0..edges)
            .map(|i| Edge {
                src: format!("n{}", next(nodes)),
                dst: format!("n{}", next(nodes)),
                kind: edge_kinds[i % edge_kinds.len()].clone(),
                confidence: Confidence::Inferred,
                weight: 1,
            })
            .collect();
        snap
    }

    /// Referencia ingenua O(N·E): la semántica que debe conservar el refactor.
    fn naive_ranked(snapshot: &Snapshot) -> Vec<(u64, String, u64)> {
        let mut out: Vec<(u64, String, u64)> = snapshot
            .symbols()
            .filter(|n| !matches!(n.kind, NodeKind::Doc))
            .map(|n| {
                let consumers = snapshot
                    .edges
                    .iter()
                    .filter(|e| {
                        e.dst == n.id
                            && matches!(e.kind, EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Tests)
                    })
                    .count() as u64;
                let tests = snapshot.tests_of(&n.id).len() as u64;
                let score = consumers * 10
                    + tests * 6
                    + u64::from(entry_point(n)) * 12
                    + if n.kind.is_test() { 1 } else { 3 }
                    + u64::from(n.confidence == Confidence::Extracted) * 2;
                (score, n.id.clone(), tests)
            })
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        out
    }

    #[test]
    fn f_21_24_ranking_equivale_a_la_referencia() {
        let snap = synthetic(400, 1_600);
        let index = snap.index();
        let ranked: Vec<(u64, String, u64)> = ranked_symbols(&snap)
            .into_iter()
            .map(|(score, n)| (score, n.id.clone(), index.test_count(&n.id)))
            .collect();
        assert_eq!(ranked, naive_ranked(&snap));
        for n in snap.nodes.iter().take(50) {
            assert_eq!(
                index
                    .tests_of(&n.id)
                    .iter()
                    .map(|t| &t.id)
                    .collect::<Vec<_>>(),
                snap.tests_of(&n.id)
                    .iter()
                    .map(|t| &t.id)
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn f_21_24_repo_map_escala_con_5000_nodos_y_20000_aristas() {
        let snap = synthetic(5_000, 20_000);
        let started = std::time::Instant::now();
        let map = build_repo_map(RepoMapInput {
            repo: "/r".into(),
            snapshot: &snap,
            head_rev: Some("r1".into()),
            dirty: false,
            budget_bytes: 64_000,
            cursor: None,
        });
        let ranked = ranked_symbols(&snap);
        let elapsed = started.elapsed();
        assert!(!map.central_symbols.is_empty());
        assert_eq!(ranked.len(), 5_000);
        // Umbral acordado (#325): holgado incluso sin optimizar; O(N·E) tarda varios segundos.
        assert!(
            elapsed < std::time::Duration::from_millis(1_500),
            "repo map lento: {elapsed:?}"
        );
    }

    #[test]
    fn f_21_31_perfiles_por_cliente() {
        assert!(budget_for_client(Some("claude")) > budget_for_client(Some("codex")));
        assert_eq!(budget_for_client(None), DEFAULT_BUDGET_BYTES);
    }
}
