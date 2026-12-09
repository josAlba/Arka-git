//! F-21.24: compilador del repo map (puro y determinista).

use std::collections::BTreeMap;

use arka_contract::{
    MemoryRepoMap, RepoMapDto, RepoMapModuleDto, RepoMapModuleLinkDto, RepoMapSymbolDto,
};

use super::types::{EdgeKind, Node, NodeKind, Snapshot};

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

fn centrality(snapshot: &Snapshot) -> BTreeMap<String, u64> {
    let mut incoming: BTreeMap<String, u64> = BTreeMap::new();
    for edge in &snapshot.edges {
        if matches!(
            edge.kind,
            EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Tests
        ) {
            *incoming.entry(edge.dst.clone()).or_default() += 1;
        }
    }
    incoming
}

/// Orden determinista de símbolos por centralidad, tests y entry points.
pub fn ranked_symbols(snapshot: &Snapshot) -> Vec<(u64, &Node)> {
    let incoming = centrality(snapshot);
    let mut out: Vec<(u64, &Node)> = snapshot
        .symbols()
        .filter(|n| !matches!(n.kind, NodeKind::Doc))
        .map(|n| {
            let consumers = incoming.get(&n.id).copied().unwrap_or(0);
            let tests = snapshot.tests_of(&n.id).len() as u64;
            let score = consumers * 10
                + tests * 6
                + u64::from(entry_point(n)) * 12
                + if n.kind.is_test() { 1 } else { 3 }
                + u64::from(n.confidence == super::types::Confidence::Extracted) * 2;
            (score, n)
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    out
}

fn dto_symbol(score: u64, node: &Node, snapshot: &Snapshot) -> RepoMapSymbolDto {
    RepoMapSymbolDto {
        id: node.id.clone(),
        name: node.label.clone(),
        kind: node.kind.as_str().into(),
        path: node.path.clone(),
        line: node.start_line,
        score: score.min(u32::MAX as u64) as u32,
        tests: snapshot.tests_of(&node.id).len() as u64,
        module: node.module.clone(),
    }
}

/// Carpeta común de los archivos de un módulo (`""` si no comparten ninguna).
fn common_dir<'a>(paths: impl Iterator<Item = &'a str>) -> String {
    let mut common: Option<Vec<&str>> = None;
    for path in paths {
        let dir: Vec<&str> = path.split('/').collect();
        let dir = &dir[..dir.len().saturating_sub(1)];
        common = Some(match common {
            None => dir.to_vec(),
            Some(prev) => prev
                .iter()
                .zip(dir)
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| *a)
                .collect(),
        });
    }
    common.unwrap_or_default().join("/")
}

/// Máximo de dependencias entre módulos en el repo map.
const MAX_MODULE_LINKS: usize = 120;

/// F-21.4: llamadas y usos entre módulos distintos, agregados y de más a menos peso.
fn module_links(snapshot: &Snapshot) -> Vec<RepoMapModuleLinkDto> {
    let module_of: BTreeMap<&str, &str> = snapshot
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.module.as_str()))
        .collect();
    let mut weights: BTreeMap<(&str, &str), u64> = BTreeMap::new();
    for edge in &snapshot.edges {
        if !matches!(edge.kind, EdgeKind::Calls | EdgeKind::Uses) {
            continue;
        }
        let (Some(&from), Some(&to)) = (
            module_of.get(edge.src.as_str()),
            module_of.get(edge.dst.as_str()),
        ) else {
            continue;
        };
        if from != to && !from.is_empty() && !to.is_empty() {
            *weights.entry((from, to)).or_default() += u64::from(edge.weight.max(1));
        }
    }
    let mut out: Vec<RepoMapModuleLinkDto> = weights
        .into_iter()
        .map(|((from, to), weight)| RepoMapModuleLinkDto {
            from: from.into(),
            to: to.into(),
            weight,
        })
        .collect();
    out.sort_by(|a, b| {
        b.weight
            .cmp(&a.weight)
            .then_with(|| (&a.from, &a.to).cmp(&(&b.from, &b.to)))
    });
    out
}

/// Construye el repo map con presupuesto en bytes y truncado explícito.
pub fn build_repo_map(input: RepoMapInput<'_>) -> RepoMapDto {
    let snapshot = input.snapshot;
    let incoming = centrality(snapshot);
    let ranked = ranked_symbols(snapshot);

    let modules = snapshot.modules();
    let mut module_rows: Vec<RepoMapModuleDto> = modules
        .iter()
        .map(|(name, nodes)| {
            let symbols = nodes.len() as u64;
            let entry_points = nodes.iter().filter(|n| entry_point(n)).count() as u64;
            let tests = nodes.iter().filter(|n| n.kind.is_test()).count() as u64;
            let central = nodes
                .iter()
                .map(|n| incoming.get(&n.id).copied().unwrap_or(0))
                .sum::<u64>();
            RepoMapModuleDto {
                name: name.clone(),
                path: common_dir(nodes.iter().map(|n| n.path.as_str())),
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
        module_links: Vec::new(),
        central_symbols: Vec::new(),
        entry_points: Vec::new(),
        tests: Vec::new(),
        negative_facts: Vec::new(),
    };

    let mut used = 512u64;
    let mut omitted = false;
    let skip = cursor_offset(input.cursor.as_deref());

    for (score, node) in ranked.iter().skip(skip) {
        let row = dto_symbol(*score, node, snapshot);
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

    // Solo dependencias entre módulos que el mapa lista, dentro del presupuesto.
    let listed: std::collections::BTreeSet<&str> =
        out.modules.iter().map(|m| m.name.as_str()).collect();
    let mut links = Vec::new();
    for link in module_links(snapshot)
        .into_iter()
        .filter(|l| listed.contains(l.from.as_str()) && listed.contains(l.to.as_str()))
    {
        let size = serde_json::to_string(&link)
            .map(|s| s.len() as u64)
            .unwrap_or(64);
        if links.len() >= MAX_MODULE_LINKS || used + size > out.budget_bytes {
            omitted = true;
            break;
        }
        used += size;
        links.push(link);
    }
    out.module_links = links;

    if out.central_symbols.iter().any(|s| s.tests == 0) {
        out.negative_facts
            .push("hay símbolos centrales sin tests identificados".into());
    }
    if out.modules.len() < snapshot.modules().len() {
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
    use crate::memory::domain::types::{Confidence, Edge, Node};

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

    #[test]
    fn f_21_31_perfiles_por_cliente() {
        assert!(budget_for_client(Some("claude")) > budget_for_client(Some("codex")));
        assert_eq!(budget_for_client(None), DEFAULT_BUDGET_BYTES);
    }

    #[test]
    fn f_21_24_cada_simbolo_lleva_su_modulo_y_el_modulo_su_carpeta() {
        let mut snap = snapshot();
        for n in &mut snap.nodes {
            n.module = "mrwcarrier".into();
        }
        snap.nodes[0].path = "modules/mrwcarrier/mrwcarrier.php".into();
        snap.nodes[1].path = "modules/mrwcarrier/classes/Api.php".into();
        snap.nodes[2].path = "modules/mrwcarrier/tests/ApiTest.php".into();
        let map = build_repo_map(RepoMapInput {
            repo: "/r".into(),
            snapshot: &snap,
            head_rev: None,
            dirty: false,
            budget_bytes: 8_000,
            cursor: None,
        });
        assert!(map.central_symbols.iter().all(|s| s.module == "mrwcarrier"));
        // La ruta del módulo es la carpeta común, no el primer archivo.
        assert_eq!(map.modules[0].path, "modules/mrwcarrier");
    }

    #[test]
    fn f_21_4_aristas_entre_modulos_agregadas_y_sin_bucles() {
        let mut snap = snapshot();
        // main (app) llama dos veces a helper (core); el test (core) prueba helper (core).
        snap.nodes[0].module = "app".into();
        snap.edges.push(Edge {
            src: "f:main".into(),
            dst: "f:helper".into(),
            kind: EdgeKind::Uses,
            confidence: Confidence::Inferred,
            weight: 1,
        });
        let map = build_repo_map(RepoMapInput {
            repo: "/r".into(),
            snapshot: &snap,
            head_rev: None,
            dirty: false,
            budget_bytes: 8_000,
            cursor: None,
        });
        assert_eq!(map.module_links.len(), 1, "{:?}", map.module_links);
        let link = &map.module_links[0];
        assert_eq!(
            (link.from.as_str(), link.to.as_str(), link.weight),
            ("app", "core", 2)
        );
    }
}
