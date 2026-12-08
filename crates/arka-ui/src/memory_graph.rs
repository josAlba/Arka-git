//! F-21.4: grafo animado de la indexación de la memoria del repositorio.
//!
//! Traduce el estado del índice (`MemoryStatusDto`) y el repo map (`RepoMapDto`) a un
//! grafo por carriles —orquestar, escanear, extraer, enlazar, tests y publicar— en el que
//! cada nodo aparece en un instante `appear` de una línea de tiempo normalizada `0..=1`.
//! La UI reproduce esa línea (repetición) o la sincroniza con el progreso real del
//! indexador (en directo). Lógica pura: se prueba en nativo y la UI solo pinta.

use arka_contract::{MemoryPhaseDto, MemoryStatusDto, RepoMapDto, RepoMapSymbolDto};

/// Ancho del mundo del grafo (unidades del `viewBox`).
pub const WIDTH: f64 = 1000.0;
/// Margen izquierdo reservado para las etiquetas de carril.
pub const GUTTER: f64 = 132.0;
/// Margen derecho.
pub const RIGHT_PAD: f64 = 36.0;
/// Coordenada `y` del primer carril.
pub const TOP: f64 = 44.0;
/// Separación vertical entre carriles.
pub const LANE_GAP: f64 = 92.0;
/// Fracción de la línea de tiempo durante la que un nodo recién aparecido está «activo».
pub const ACTIVE_SPAN: f64 = 0.06;
/// Duración de la repetición completa a velocidad 1×, en segundos.
pub const REPLAY_SECONDS: f64 = 16.0;

const MAX_MODULES: usize = 14;
const MAX_SYMBOLS: usize = 84;
const MAX_HUBS: usize = 12;
const MAX_CROSS: usize = 36;
const MAX_TESTS: usize = 18;
/// Módulos de relleno cuando todavía no hay repo map.
const PLACEHOLDER_MODULES: usize = 8;

/// Carriles del grafo, en el orden en que el indexador los recorre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lane {
    Orchestrate,
    Scan,
    Extract,
    Link,
    Test,
    Persist,
}

impl Lane {
    pub const ALL: [Lane; 6] = [
        Lane::Orchestrate,
        Lane::Scan,
        Lane::Extract,
        Lane::Link,
        Lane::Test,
        Lane::Persist,
    ];

    pub fn index(self) -> usize {
        match self {
            Lane::Orchestrate => 0,
            Lane::Scan => 1,
            Lane::Extract => 2,
            Lane::Link => 3,
            Lane::Test => 4,
            Lane::Persist => 5,
        }
    }

    /// Tramo `[inicio, fin)` de la línea de tiempo. Calcado del progreso real del
    /// indexador: escaneo 2–5 %, extracción 5–60 %, enlace 70 %, publicación 90 %.
    pub fn window(self) -> (f64, f64) {
        match self {
            Lane::Orchestrate => (0.0, 0.02),
            Lane::Scan => (0.02, 0.06),
            Lane::Extract => (0.06, 0.62),
            Lane::Link => (0.62, 0.80),
            Lane::Test => (0.80, 0.90),
            Lane::Persist => (0.90, 1.0),
        }
    }

    pub fn y(self) -> f64 {
        TOP + self.index() as f64 * LANE_GAP
    }

    /// Carril que corresponde a una fase del indexador (`None` si no hay trabajo).
    pub fn from_phase(phase: MemoryPhaseDto) -> Option<Lane> {
        match phase {
            MemoryPhaseDto::Scanning => Some(Lane::Scan),
            MemoryPhaseDto::Extracting => Some(Lane::Extract),
            MemoryPhaseDto::Linking => Some(Lane::Link),
            MemoryPhaseDto::Persisting => Some(Lane::Persist),
            _ => None,
        }
    }
}

/// Altura total del mundo.
pub fn height() -> f64 {
    Lane::Persist.y() + 48.0
}

/// Tipo de nodo; decide la forma y el color con que se pinta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// El repositorio: origen de todo el trabajo.
    Root,
    /// Módulo (carpeta) escaneado.
    Module,
    /// Símbolo extraído de un archivo.
    Symbol,
    /// Símbolo central o punto de entrada: concentra relaciones.
    Hub,
    /// Test enlazado a un símbolo.
    Test,
    /// Instantánea publicada en el almacén.
    Store,
    /// Servidor MCP que comparte la instantánea.
    Mcp,
}

impl NodeKind {
    /// Clase CSS del nodo.
    pub fn class(self) -> &'static str {
        match self {
            NodeKind::Root => "root",
            NodeKind::Module => "module",
            NodeKind::Symbol => "symbol",
            NodeKind::Hub => "hub",
            NodeKind::Test => "test",
            NodeKind::Store => "store",
            NodeKind::Mcp => "mcp",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GraphNode {
    pub kind: NodeKind,
    pub lane: Lane,
    pub x: f64,
    pub y: f64,
    /// Instante (0..=1) en que el nodo aparece.
    pub appear: f64,
    /// Nombre visible (los nodos de relleno no tienen).
    pub label: Option<String>,
    /// Ruta del módulo o del archivo del símbolo.
    pub path: Option<String>,
    /// Id del símbolo en el índice, para abrir su detalle.
    pub symbol_id: Option<String>,
}

/// Arista entre dos nodos (índices en `MemoryGraph::nodes`).
#[derive(Debug, Clone, PartialEq)]
pub struct GraphLink {
    pub from: usize,
    pub to: usize,
    pub appear: f64,
    /// Relación entre símbolos (arco) en vez de jerarquía (curva vertical).
    pub cross: bool,
}

/// Carril con su total real (no el número de nodos dibujados, que está acotado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneRow {
    pub lane: Lane,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MemoryGraph {
    pub lanes: Vec<LaneRow>,
    pub nodes: Vec<GraphNode>,
    pub links: Vec<GraphLink>,
}

/// Estado de un nodo o arista en el instante `t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Hidden,
    Active,
    Done,
}

impl NodeState {
    pub fn class(self) -> &'static str {
        match self {
            NodeState::Hidden => "hidden",
            NodeState::Active => "active",
            NodeState::Done => "done",
        }
    }
}

pub fn node_state(appear: f64, t: f64) -> NodeState {
    if t < appear {
        NodeState::Hidden
    } else if t < appear + ACTIVE_SPAN && t < 1.0 {
        NodeState::Active
    } else {
        NodeState::Done
    }
}

/// Hash FNV-1a: reparto determinista (sin aleatoriedad) de arcos y desplazamientos.
fn hash(text: &str, salt: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ salt;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Instante `k`-ésimo de `n` repartido en el tramo de un carril.
fn spread(lane: Lane, k: usize, n: usize) -> f64 {
    let (start, end) = lane.window();
    if n <= 1 {
        return start;
    }
    // Deja libre el último `ACTIVE_SPAN / 2` para que el carril termine dentro de su tramo.
    let span = (end - start) * 0.92;
    start + span * k as f64 / (n - 1) as f64
}

/// Reparto horizontal de `n` posiciones en el área útil.
fn columns(n: usize) -> Vec<f64> {
    let left = GUTTER + 56.0;
    let right = WIDTH - RIGHT_PAD - 40.0;
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![(left + right) / 2.0];
    }
    (0..n)
        .map(|i| left + (right - left) * i as f64 / (n - 1) as f64)
        .collect()
}

/// Módulo cuya ruta es el prefijo más largo de `file`.
fn owner(modules: &[(String, String)], file: &str) -> Option<usize> {
    modules
        .iter()
        .enumerate()
        .filter(|(_, (_, path))| path_contains(path, file))
        .max_by_key(|(_, (_, path))| path.len())
        .map(|(i, _)| i)
}

fn path_contains(dir: &str, file: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    dir.is_empty() || dir == "." || file == dir || file.starts_with(&format!("{dir}/"))
}

/// Índice del módulo que contiene `file` (para resaltar dónde entra el indexador).
pub fn module_for_file(graph: &MemoryGraph, file: &str) -> Option<usize> {
    graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.kind == NodeKind::Module)
        .filter_map(|(i, n)| n.path.as_deref().map(|p| (i, p)))
        .filter(|(_, p)| path_contains(p, file))
        .max_by_key(|(_, p)| p.len())
        .map(|(i, _)| i)
}

/// Construye el grafo a partir del estado del índice y del repo map (si lo hay).
pub fn build(status: &MemoryStatusDto, map: Option<&RepoMapDto>, repo_name: &str) -> MemoryGraph {
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut links: Vec<GraphLink> = Vec::new();

    // 00 · Orquestar: el repositorio.
    let root = nodes.len();
    nodes.push(GraphNode {
        kind: NodeKind::Root,
        lane: Lane::Orchestrate,
        x: (GUTTER + WIDTH - RIGHT_PAD) / 2.0,
        y: Lane::Orchestrate.y(),
        appear: 0.0,
        label: Some(repo_name.to_string()),
        path: None,
        symbol_id: None,
    });

    // 01 · Escanear: módulos, los más centrales primero y luego por ruta (orden de lectura).
    let mut modules: Vec<(String, String, u64)> = map
        .map(|m| {
            let mut list = m.modules.clone();
            list.sort_by(|a, b| b.centrality.cmp(&a.centrality).then(a.path.cmp(&b.path)));
            list.truncate(MAX_MODULES);
            list.sort_by(|a, b| a.path.cmp(&b.path));
            list.into_iter()
                .map(|m| (m.name, m.path, m.symbols))
                .collect()
        })
        .unwrap_or_default();
    let synthetic = modules.is_empty();
    if synthetic {
        let n = if status.files == 0 {
            PLACEHOLDER_MODULES
        } else {
            (status.files as usize).clamp(3, PLACEHOLDER_MODULES)
        };
        modules = (0..n).map(|_| (String::new(), String::new(), 1)).collect();
    }
    let xs = columns(modules.len());
    let module_nodes: Vec<usize> = modules
        .iter()
        .enumerate()
        .map(|(i, (name, path, _))| {
            let idx = nodes.len();
            let appear = spread(Lane::Scan, i, modules.len());
            nodes.push(GraphNode {
                kind: NodeKind::Module,
                lane: Lane::Scan,
                x: xs[i],
                y: Lane::Scan.y(),
                appear,
                label: (!synthetic).then(|| name.clone()),
                path: (!synthetic).then(|| path.clone()),
                symbol_id: None,
            });
            links.push(GraphLink {
                from: root,
                to: idx,
                appear,
                cross: false,
            });
            idx
        })
        .collect();

    // 02 · Extraer: símbolos repartidos por módulo en proporción a los que tiene.
    let named: Vec<(RepoMapSymbolDto, bool)> = map
        .map(|m| {
            let mut seen = std::collections::HashSet::new();
            m.central_symbols
                .iter()
                .map(|s| (s.clone(), true))
                .chain(m.entry_points.iter().map(|s| (s.clone(), true)))
                .filter(|(s, _)| seen.insert(s.id.clone()))
                .collect()
        })
        .unwrap_or_default();
    let module_keys: Vec<(String, String)> = modules
        .iter()
        .map(|(n, p, _)| (n.clone(), p.clone()))
        .collect();
    let total_symbols = if status.symbols == 0 {
        modules.len() as u64 * 3
    } else {
        status.symbols
    };
    let budget = (total_symbols as usize)
        .min(MAX_SYMBOLS)
        .max(named.len().min(MAX_HUBS));
    let weights: Vec<u64> = modules.iter().map(|(_, _, s)| (*s).max(1)).collect();
    let weight_sum: u64 = weights.iter().sum::<u64>().max(1);
    let mut per_module: Vec<usize> = weights
        .iter()
        .map(|w| ((budget as u64 * w) / weight_sum).max(1) as usize)
        .collect();
    // Ajusta el redondeo para no pasarse del presupuesto.
    while per_module.iter().sum::<usize>() > budget.max(modules.len()) {
        if let Some(max) = per_module.iter_mut().max() {
            *max -= 1;
        }
    }
    // Los símbolos con nombre van a su módulo (o al primero si no encaja ninguno).
    let mut named_by_module: Vec<Vec<RepoMapSymbolDto>> = vec![Vec::new(); modules.len()];
    for (symbol, _) in named.iter().take(MAX_HUBS) {
        let m = owner(&module_keys, &symbol.path).unwrap_or(0);
        named_by_module[m].push(symbol.clone());
    }
    for (m, list) in named_by_module.iter().enumerate() {
        per_module[m] = per_module[m].max(list.len());
    }

    let total_dots: usize = per_module.iter().sum();
    let slot = if modules.len() > 1 {
        (xs[1] - xs[0]) * 0.8
    } else {
        WIDTH - GUTTER - RIGHT_PAD - 60.0
    };
    let mut order = 0usize;
    let mut symbol_nodes: Vec<usize> = Vec::new();
    let mut hub_sources: Vec<usize> = Vec::new();
    for (m, &count) in per_module.iter().enumerate() {
        let parent = module_nodes[m];
        let cx = nodes[parent].x;
        for k in 0..count {
            let offset = if count == 1 {
                0.0
            } else {
                -slot / 2.0 + slot * k as f64 / (count - 1) as f64
            };
            let appear = spread(Lane::Extract, order, total_dots);
            order += 1;
            // Los símbolos con nombre se reparten por el abanico del módulo, no al inicio.
            let named_list = &named_by_module[m];
            let named_symbol = (0..named_list.len())
                .find(|&j| (2 * j + 1) * count / (2 * named_list.len()) == k)
                .and_then(|j| named_list.get(j));
            let idx = nodes.len();
            nodes.push(GraphNode {
                kind: NodeKind::Symbol,
                lane: Lane::Extract,
                x: cx + offset,
                y: Lane::Extract.y(),
                appear,
                label: named_symbol.map(|s| s.name.clone()),
                path: named_symbol.map(|s| s.path.clone()),
                symbol_id: named_symbol.map(|s| s.id.clone()),
            });
            links.push(GraphLink {
                from: parent,
                to: idx,
                appear,
                cross: false,
            });
            if named_symbol.is_some() {
                hub_sources.push(idx);
            }
            symbol_nodes.push(idx);
        }
    }

    // 03 · Enlazar: los símbolos centrales se convierten en concentradores y aparecen
    // los arcos entre símbolos (relaciones resueltas).
    if hub_sources.is_empty() && !symbol_nodes.is_empty() {
        // Sin repo map: elige unos pocos de forma determinista para que haya enlace.
        let step = (symbol_nodes.len() / 5).max(1);
        hub_sources = symbol_nodes.iter().copied().step_by(step).take(5).collect();
    }
    hub_sources.sort_by(|a, b| nodes[*a].x.total_cmp(&nodes[*b].x));
    let hub_nodes: Vec<usize> = hub_sources
        .iter()
        .enumerate()
        .map(|(i, &source)| {
            let appear = spread(Lane::Link, i, hub_sources.len());
            let idx = nodes.len();
            let src = nodes[source].clone();
            nodes.push(GraphNode {
                kind: NodeKind::Hub,
                lane: Lane::Link,
                x: src.x,
                y: Lane::Link.y(),
                appear,
                label: src.label.clone(),
                path: src.path.clone(),
                symbol_id: src.symbol_id.clone(),
            });
            links.push(GraphLink {
                from: source,
                to: idx,
                appear,
                cross: false,
            });
            idx
        })
        .collect();
    let cross = (status.edges as usize).min(MAX_CROSS);
    if symbol_nodes.len() > 1 {
        for i in 0..cross {
            let a = symbol_nodes[(hash("from", i as u64) % symbol_nodes.len() as u64) as usize];
            let b = symbol_nodes[(hash("to", i as u64) % symbol_nodes.len() as u64) as usize];
            if a == b {
                continue;
            }
            links.push(GraphLink {
                from: a,
                to: b,
                appear: spread(Lane::Link, i, cross),
                cross: true,
            });
        }
    }

    // 04 · Tests: los tests con nombre del repo map y relleno hasta el total real.
    let named_tests: Vec<RepoMapSymbolDto> = map.map(|m| m.tests.clone()).unwrap_or_default();
    let test_count = (status.tests as usize)
        .max(named_tests.len())
        .min(MAX_TESTS);
    for i in 0..test_count {
        let named_test = named_tests.get(i);
        let target = named_test
            .and_then(|s| owner(&module_keys, &s.path))
            .and_then(|m| {
                symbol_nodes
                    .iter()
                    .copied()
                    .find(|&n| nodes[n].x >= nodes[module_nodes[m]].x - slot / 2.0)
            })
            .unwrap_or_else(|| {
                symbol_nodes[(hash("test", i as u64) % symbol_nodes.len().max(1) as u64) as usize]
            });
        let appear = spread(Lane::Test, i, test_count);
        let idx = nodes.len();
        let x = nodes[target].x + ((hash("tx", i as u64) % 9) as f64 - 4.0);
        nodes.push(GraphNode {
            kind: NodeKind::Test,
            lane: Lane::Test,
            x,
            y: Lane::Test.y(),
            appear,
            label: named_test.map(|s| s.name.clone()),
            path: named_test.map(|s| s.path.clone()),
            symbol_id: named_test.map(|s| s.id.clone()),
        });
        links.push(GraphLink {
            from: target,
            to: idx,
            appear,
            cross: false,
        });
    }

    // 05 · Publicar: los concentradores convergen en la instantánea.
    let (start, _) = Lane::Persist.window();
    let store = nodes.len();
    nodes.push(GraphNode {
        kind: NodeKind::Store,
        lane: Lane::Persist,
        x: (GUTTER + WIDTH - RIGHT_PAD) / 2.0,
        y: Lane::Persist.y(),
        appear: start + 0.02,
        label: status
            .indexed_rev
            .as_ref()
            .map(|r| r.chars().take(7).collect()),
        path: None,
        symbol_id: None,
    });
    for &hub in &hub_nodes {
        links.push(GraphLink {
            from: hub,
            to: store,
            appear: start,
            cross: false,
        });
    }
    if status.mcp_enabled {
        let idx = nodes.len();
        nodes.push(GraphNode {
            kind: NodeKind::Mcp,
            lane: Lane::Persist,
            x: WIDTH - RIGHT_PAD - 80.0,
            y: Lane::Persist.y(),
            appear: start + 0.06,
            label: Some(match status.mcp_port {
                Some(port) => format!("MCP :{port}"),
                None => "MCP".into(),
            }),
            path: None,
            symbol_id: None,
        });
        links.push(GraphLink {
            from: store,
            to: idx,
            appear: start + 0.06,
            cross: false,
        });
    }

    let lanes = vec![
        LaneRow {
            lane: Lane::Orchestrate,
            total: 1,
        },
        LaneRow {
            lane: Lane::Scan,
            total: status.files,
        },
        LaneRow {
            lane: Lane::Extract,
            total: status.symbols,
        },
        LaneRow {
            lane: Lane::Link,
            total: status.edges,
        },
        LaneRow {
            lane: Lane::Test,
            total: status.tests,
        },
        LaneRow {
            lane: Lane::Persist,
            total: 1,
        },
    ];

    MemoryGraph {
        lanes,
        nodes,
        links,
    }
}

/// Recuento `hecho / total` de un carril en el instante `t`, escalado al total real.
pub fn lane_count(graph: &MemoryGraph, lane: Lane, t: f64) -> (u64, u64) {
    let total = graph
        .lanes
        .iter()
        .find(|row| row.lane == lane)
        .map_or(0, |row| row.total);
    let (start, end) = lane.window();
    if t >= end {
        return (total, total);
    }
    if t < start {
        return (0, total);
    }
    let fraction = ((t - start) / (end - start)).clamp(0.0, 1.0);
    ((total as f64 * fraction).floor() as u64, total)
}

/// Nodos activos (trabajando) y terminados en el instante `t`.
pub fn activity(graph: &MemoryGraph, t: f64) -> (usize, usize) {
    graph
        .nodes
        .iter()
        .fold((0, 0), |(active, done), n| match node_state(n.appear, t) {
            NodeState::Active => (active + 1, done),
            NodeState::Done => (active, done + 1),
            NodeState::Hidden => (active, done),
        })
}

/// Carril en curso en el instante `t`.
pub fn current_lane(t: f64) -> Lane {
    Lane::ALL
        .into_iter()
        .find(|lane| t < lane.window().1)
        .unwrap_or(Lane::Persist)
}

/// Instante de la línea de tiempo que corresponde al progreso real del indexador.
///
/// Sin progreso (en reposo) el grafo está completo; con progreso nunca retrocede de
/// carril respecto a la fase que informa el indexador.
pub fn live_t(status: &MemoryStatusDto) -> f64 {
    if !status.running {
        return 1.0;
    }
    let progress = f64::from(status.progress.unwrap_or(0)) / 100.0;
    match Lane::from_phase(status.phase) {
        Some(lane) => {
            let (start, end) = lane.window();
            progress.clamp(start, end - 0.001)
        }
        None => progress.clamp(0.0, 1.0),
    }
}

/// Avance suave hacia `target` en directo: se acerca rápido y, ya cerca, sigue
/// arrastrándose despacio dentro del carril para que el trabajo se vea vivo.
pub fn ease_towards(current: f64, target: f64, dt_seconds: f64) -> f64 {
    if current > target {
        return target;
    }
    let lane_end = current_lane(target).window().1 - 0.002;
    let chase = current + (target - current) * (1.0 - (-dt_seconds * 3.0).exp());
    let creep = (current + dt_seconds * 0.004).min(lane_end);
    chase.max(creep).min(lane_end.max(target))
}

/// Eventos con nombre ya ocurridos en `t`, del más reciente al más antiguo.
pub fn feed(graph: &MemoryGraph, t: f64, limit: usize) -> Vec<usize> {
    let mut events: Vec<usize> = graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.appear <= t)
        .filter(|(_, n)| {
            n.label.is_some() && !matches!(n.kind, NodeKind::Root | NodeKind::Symbol)
                || matches!(n.kind, NodeKind::Store | NodeKind::Mcp)
        })
        .map(|(i, _)| i)
        .collect();
    events.sort_by(|a, b| graph.nodes[*b].appear.total_cmp(&graph.nodes[*a].appear));
    events.truncate(limit);
    events
}

/// Marcas de la barra de tiempo: instantes en los que aparece un concentrador.
pub fn markers(graph: &MemoryGraph) -> Vec<f64> {
    graph
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Hub | NodeKind::Store))
        .map(|n| n.appear)
        .collect()
}

/// Curva de la arista: vertical (jerarquía) o arco por encima del carril (relación).
pub fn link_path(graph: &MemoryGraph, link: &GraphLink) -> String {
    let a = &graph.nodes[link.from];
    let b = &graph.nodes[link.to];
    if link.cross {
        let lift = 18.0 + (b.x - a.x).abs() * 0.18;
        let mx = (a.x + b.x) / 2.0;
        return format!(
            "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}",
            a.x,
            a.y,
            mx,
            a.y - lift.min(LANE_GAP * 0.85),
            b.x,
            b.y
        );
    }
    let my = (a.y + b.y) / 2.0;
    format!(
        "M{:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
        a.x, a.y, a.x, my, b.x, my, b.x, b.y
    )
}

/// Reloj de la repetición `mm:ss`.
pub fn clock(t: f64) -> String {
    let secs = (t.clamp(0.0, 1.0) * REPLAY_SECONDS).round() as u64;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::RepoMapModuleDto;

    fn status() -> MemoryStatusDto {
        MemoryStatusDto {
            repo: "/r/arka".into(),
            enabled: true,
            phase: MemoryPhaseDto::Idle,
            indexed_rev: Some("74fb2c79b9aa".into()),
            head_rev: Some("74fb2c79b9aa".into()),
            files: 10,
            symbols: 135,
            edges: 125,
            tests: 4,
            mcp_enabled: true,
            mcp_port: Some(7411),
            ..Default::default()
        }
    }

    fn module(name: &str, path: &str, symbols: u64, centrality: u32) -> RepoMapModuleDto {
        RepoMapModuleDto {
            name: name.into(),
            path: path.into(),
            symbols,
            entry_points: 0,
            tests: 0,
            centrality,
        }
    }

    fn symbol(id: &str, name: &str, path: &str) -> RepoMapSymbolDto {
        RepoMapSymbolDto {
            id: id.into(),
            name: name.into(),
            kind: "fn".into(),
            path: path.into(),
            line: 1,
            score: 1,
            tests: 0,
        }
    }

    fn map() -> RepoMapDto {
        RepoMapDto {
            modules: vec![
                module("core", "crates/core", 80, 9),
                module("ui", "crates/ui", 40, 4),
                module("infra", "crates/infra", 15, 2),
            ],
            central_symbols: vec![symbol("s1", "Bus", "crates/core/bus.rs")],
            entry_points: vec![symbol("s2", "main", "crates/ui/main.rs")],
            tests: vec![symbol("t1", "bus_dispatches", "crates/core/bus.rs")],
            ..Default::default()
        }
    }

    fn of_kind(g: &MemoryGraph, kind: NodeKind) -> Vec<&GraphNode> {
        g.nodes.iter().filter(|n| n.kind == kind).collect()
    }

    #[test]
    fn los_carriles_cubren_la_linea_de_tiempo_sin_huecos() {
        let mut previous = 0.0;
        for lane in Lane::ALL {
            let (start, end) = lane.window();
            assert!((start - previous).abs() < f64::EPSILON, "{lane:?}");
            assert!(end > start);
            previous = end;
        }
        assert!((previous - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn un_nodo_esta_oculto_activo_y_luego_terminado() {
        assert_eq!(node_state(0.3, 0.2), NodeState::Hidden);
        assert_eq!(node_state(0.3, 0.31), NodeState::Active);
        assert_eq!(node_state(0.3, 0.3 + ACTIVE_SPAN + 0.01), NodeState::Done);
        // Al final de la línea de tiempo nada queda «trabajando».
        assert_eq!(node_state(0.99, 1.0), NodeState::Done);
    }

    #[test]
    fn construye_un_nodo_por_modulo_con_nombre_y_ruta() {
        let g = build(&status(), Some(&map()), "arka");
        let modules = of_kind(&g, NodeKind::Module);
        assert_eq!(modules.len(), 3);
        let names: Vec<_> = modules.iter().filter_map(|m| m.label.clone()).collect();
        assert_eq!(names, ["core", "infra", "ui"]);
        assert!(modules.iter().all(|m| m.lane == Lane::Scan));
        let root = &of_kind(&g, NodeKind::Root)[0];
        assert_eq!(root.label.as_deref(), Some("arka"));
    }

    #[test]
    fn sin_repo_map_dibuja_modulos_de_relleno_sin_nombre() {
        let g = build(&MemoryStatusDto::default(), None, "nuevo");
        let modules = of_kind(&g, NodeKind::Module);
        assert_eq!(modules.len(), PLACEHOLDER_MODULES);
        assert!(modules.iter().all(|m| m.label.is_none()));
        assert!(!of_kind(&g, NodeKind::Symbol).is_empty());
    }

    #[test]
    fn los_simbolos_se_acotan_y_se_reparten_por_peso() {
        let mut s = status();
        s.symbols = 10_000;
        let g = build(&s, Some(&map()), "arka");
        let symbols = of_kind(&g, NodeKind::Symbol);
        assert!(symbols.len() <= MAX_SYMBOLS);
        // `core` (80 símbolos) recibe más puntos que `infra` (15).
        let core_x = g
            .nodes
            .iter()
            .find(|n| n.label.as_deref() == Some("core"))
            .unwrap()
            .x;
        let infra_x = g
            .nodes
            .iter()
            .find(|n| n.label.as_deref() == Some("infra"))
            .unwrap()
            .x;
        let near = |x: f64| {
            g.links
                .iter()
                .filter(|l| !l.cross && g.nodes[l.to].kind == NodeKind::Symbol)
                .filter(|l| (g.nodes[l.from].x - x).abs() < 0.1)
                .count()
        };
        assert!(near(core_x) > near(infra_x));
    }

    #[test]
    fn los_simbolos_centrales_se_convierten_en_concentradores_con_su_id() {
        let g = build(&status(), Some(&map()), "arka");
        let hubs = of_kind(&g, NodeKind::Hub);
        let ids: Vec<_> = hubs.iter().filter_map(|h| h.symbol_id.clone()).collect();
        assert!(ids.contains(&"s1".to_string()));
        assert!(ids.contains(&"s2".to_string()));
        assert!(hubs.iter().all(|h| h.lane == Lane::Link));
        // Cada concentrador cuelga del símbolo extraído con el mismo id.
        for (i, hub) in g
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == NodeKind::Hub)
        {
            let parent = g.links.iter().find(|l| l.to == i).unwrap().from;
            assert_eq!(g.nodes[parent].symbol_id, hub.symbol_id);
        }
    }

    #[test]
    fn los_concentradores_de_un_mismo_modulo_no_se_solapan() {
        let mut m = map();
        m.central_symbols = (0..4)
            .map(|i| symbol(&format!("c{i}"), &format!("Sym{i}"), "crates/core/x.rs"))
            .collect();
        let g = build(&status(), Some(&m), "arka");
        let mut xs: Vec<f64> = of_kind(&g, NodeKind::Hub).iter().map(|h| h.x).collect();
        xs.sort_by(f64::total_cmp);
        // Cuatro centrales de `core` más el punto de entrada `main` de `ui`.
        assert_eq!(xs.len(), 5);
        for pair in xs.windows(2) {
            assert!(pair[1] - pair[0] > 12.0, "{xs:?}");
        }
    }

    #[test]
    fn cada_nodo_aparece_dentro_del_tramo_de_su_carril() {
        let g = build(&status(), Some(&map()), "arka");
        for n in &g.nodes {
            let (start, end) = n.lane.window();
            assert!(
                n.appear >= start && n.appear < end,
                "{:?} aparece en {} fuera de {start}..{end}",
                n.kind,
                n.appear
            );
        }
    }

    #[test]
    fn las_aristas_aparecen_cuando_aparece_su_destino_o_despues() {
        let g = build(&status(), Some(&map()), "arka");
        for l in g.links.iter().filter(|l| !l.cross) {
            assert!(l.appear >= g.nodes[l.from].appear);
        }
        let cross = g.links.iter().filter(|l| l.cross).count();
        assert!(cross > 0 && cross <= MAX_CROSS);
    }

    #[test]
    fn la_publicacion_recoge_todos_los_concentradores_y_el_mcp() {
        let g = build(&status(), Some(&map()), "arka");
        let store = g
            .nodes
            .iter()
            .position(|n| n.kind == NodeKind::Store)
            .unwrap();
        let hubs = of_kind(&g, NodeKind::Hub).len();
        assert_eq!(g.links.iter().filter(|l| l.to == store).count(), hubs);
        let mcp = g.nodes.iter().find(|n| n.kind == NodeKind::Mcp).unwrap();
        assert_eq!(mcp.label.as_deref(), Some("MCP :7411"));

        let mut off = status();
        off.mcp_enabled = false;
        let g = build(&off, Some(&map()), "arka");
        assert!(of_kind(&g, NodeKind::Mcp).is_empty());
    }

    #[test]
    fn los_tests_cuelgan_de_un_simbolo() {
        let g = build(&status(), Some(&map()), "arka");
        let tests: Vec<usize> = g
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == NodeKind::Test)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(tests.len(), 4);
        assert_eq!(g.nodes[tests[0]].label.as_deref(), Some("bus_dispatches"));
        for t in tests {
            let parent = g.links.iter().find(|l| l.to == t).unwrap().from;
            assert_eq!(g.nodes[parent].kind, NodeKind::Symbol);
        }
    }

    #[test]
    fn el_recuento_del_carril_escala_al_total_real() {
        let g = build(&status(), Some(&map()), "arka");
        assert_eq!(lane_count(&g, Lane::Extract, 0.0), (0, 135));
        let (start, end) = Lane::Extract.window();
        let (done, total) = lane_count(&g, Lane::Extract, (start + end) / 2.0);
        assert_eq!(total, 135);
        assert!(done > 50 && done < 85);
        assert_eq!(lane_count(&g, Lane::Extract, 1.0), (135, 135));
    }

    #[test]
    fn en_reposo_el_grafo_esta_completo() {
        assert_eq!(live_t(&status()), 1.0);
        let g = build(&status(), Some(&map()), "arka");
        let (active, done) = activity(&g, 1.0);
        assert_eq!(active, 0);
        assert_eq!(done, g.nodes.len());
    }

    #[test]
    fn en_directo_la_fase_fija_el_carril_aunque_el_progreso_vaya_por_detras() {
        let mut s = status();
        s.running = true;
        s.phase = MemoryPhaseDto::Linking;
        s.progress = Some(70);
        assert_eq!(current_lane(live_t(&s)), Lane::Link);
        // El indexador informa 2 % al escanear, pero el carril es el de escaneo.
        s.phase = MemoryPhaseDto::Scanning;
        s.progress = Some(2);
        assert_eq!(current_lane(live_t(&s)), Lane::Scan);
        s.phase = MemoryPhaseDto::Extracting;
        s.progress = Some(33);
        assert!((live_t(&s) - 0.33).abs() < 1e-9);
    }

    #[test]
    fn el_avance_en_directo_persigue_el_objetivo_sin_salirse_del_carril() {
        let mut t = 0.1;
        for _ in 0..240 {
            t = ease_towards(t, 0.33, 1.0 / 60.0);
        }
        assert!(t > 0.32, "{t}");
        // Ya alcanzado, sigue arrastrándose pero sin pasar al carril siguiente.
        for _ in 0..100_000 {
            t = ease_towards(t, 0.33, 1.0 / 60.0);
        }
        assert_eq!(current_lane(t), Lane::Extract);
        // Si el objetivo retrocede (reindexación nueva), salta a él.
        assert_eq!(ease_towards(0.9, 0.05, 0.016), 0.05);
    }

    #[test]
    fn localiza_el_modulo_del_archivo_que_se_esta_indexando() {
        let g = build(&status(), Some(&map()), "arka");
        let i = module_for_file(&g, "crates/ui/src/app.rs").unwrap();
        assert_eq!(g.nodes[i].label.as_deref(), Some("ui"));
        assert!(module_for_file(&g, "docs/readme.md").is_none());
        // `crates/core` no debe casar con `crates/core-extra/x.rs`.
        assert!(module_for_file(&g, "crates/core-extra/x.rs").is_none());
    }

    #[test]
    fn el_feed_lista_lo_ocurrido_del_mas_reciente_al_mas_antiguo() {
        let g = build(&status(), Some(&map()), "arka");
        assert!(feed(&g, 0.0, 10).is_empty());
        let all = feed(&g, 1.0, 50);
        assert!(!all.is_empty());
        assert_eq!(g.nodes[all[0]].kind, NodeKind::Mcp);
        for pair in all.windows(2) {
            assert!(g.nodes[pair[0]].appear >= g.nodes[pair[1]].appear);
        }
        assert!(all.iter().all(|&i| g.nodes[i].kind != NodeKind::Symbol));
        assert_eq!(feed(&g, 1.0, 3).len(), 3);
    }

    #[test]
    fn marcas_curvas_y_reloj() {
        let g = build(&status(), Some(&map()), "arka");
        let marks = markers(&g);
        assert!(marks.iter().all(|m| (0.0..=1.0).contains(m)));
        assert!(!marks.is_empty());
        let vertical = g.links.iter().find(|l| !l.cross).unwrap();
        assert!(link_path(&g, vertical).starts_with('M') && link_path(&g, vertical).contains('C'));
        let arc = g.links.iter().find(|l| l.cross).unwrap();
        assert!(link_path(&g, arc).contains('Q'));
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(1.0), format!("00:{:02}", REPLAY_SECONDS as u64));
    }
}
