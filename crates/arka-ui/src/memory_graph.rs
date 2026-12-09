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
const MAX_TESTS: usize = 18;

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
    /// Nombre visible.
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

impl MemoryGraph {
    /// No hay nada indexado que pintar.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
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
/// Módulo de un símbolo: por su nombre de módulo si el índice lo trae; si no, por carpeta.
fn symbol_owner(modules: &[(String, String)], symbol: &RepoMapSymbolDto) -> Option<usize> {
    if !symbol.module.is_empty() {
        if let Some(i) = modules.iter().position(|(name, _)| *name == symbol.module) {
            return Some(i);
        }
    }
    owner(modules, &symbol.path)
}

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

/// Construye el grafo a partir del estado del índice y del repo map.
///
/// Solo pinta lo que de verdad hay en el índice: sin repo map (o sin módulos) el grafo
/// queda vacío y la UI muestra el estado «sin indexar» en vez de un dibujo inventado.
pub fn build(status: &MemoryStatusDto, map: Option<&RepoMapDto>, repo_name: &str) -> MemoryGraph {
    let Some(map) = map.filter(|m| !m.modules.is_empty()) else {
        return MemoryGraph::default();
    };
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

    // 01 · Escanear: los módulos más centrales del repo map, en orden de lectura.
    let mut modules = map.modules.clone();
    modules.sort_by(|a, b| b.centrality.cmp(&a.centrality).then(a.path.cmp(&b.path)));
    modules.truncate(MAX_MODULES);
    modules.sort_by(|a, b| a.path.cmp(&b.path));
    let module_keys: Vec<(String, String)> = modules
        .iter()
        .map(|m| (m.name.clone(), m.path.clone()))
        .collect();
    let xs = columns(modules.len());
    let module_nodes: Vec<usize> = modules
        .iter()
        .enumerate()
        .map(|(i, module)| {
            let idx = nodes.len();
            let appear = spread(Lane::Scan, i, modules.len());
            nodes.push(GraphNode {
                kind: NodeKind::Module,
                lane: Lane::Scan,
                x: xs[i],
                y: Lane::Scan.y(),
                appear,
                label: Some(module.name.clone()),
                path: Some(module.path.clone()),
                symbol_id: None,
            });
            links.push(GraphLink {
                from: root,
                to: idx,
                appear,
            });
            idx
        })
        .collect();

    // 02 · Extraer: los símbolos centrales y los puntos de entrada, bajo su módulo.
    let mut seen = std::collections::HashSet::new();
    let mut by_module: Vec<Vec<RepoMapSymbolDto>> = vec![Vec::new(); modules.len()];
    for symbol in map.central_symbols.iter().chain(&map.entry_points) {
        if by_module.iter().map(Vec::len).sum::<usize>() >= MAX_SYMBOLS {
            break;
        }
        if !seen.insert(symbol.id.clone()) {
            continue;
        }
        if let Some(m) = symbol_owner(&module_keys, symbol) {
            by_module[m].push(symbol.clone());
        }
    }
    let slot = if modules.len() > 1 {
        (xs[1] - xs[0]) * 0.8
    } else {
        (WIDTH - GUTTER - RIGHT_PAD) * 0.6
    };
    let total_symbols: usize = by_module.iter().map(Vec::len).sum();
    let mut order = 0usize;
    let mut symbol_nodes: Vec<usize> = Vec::new();
    let mut symbol_module: Vec<usize> = Vec::new();
    for (m, list) in by_module.iter().enumerate() {
        let parent = module_nodes[m];
        let cx = nodes[parent].x;
        let count = list.len();
        // Abanico compacto (24 u por símbolo hasta el hueco del módulo), desplazado lo justo
        // para no salirse del carril en los módulos de los extremos.
        let fan = (24.0 * count.saturating_sub(1) as f64).min(slot);
        let (lo, hi) = (GUTTER + 12.0, WIDTH - RIGHT_PAD - 12.0);
        let center = cx.clamp(lo + fan / 2.0, hi - fan / 2.0);
        for (k, symbol) in list.iter().enumerate() {
            let offset = if count == 1 {
                0.0
            } else {
                -fan / 2.0 + fan * k as f64 / (count - 1) as f64
            };
            let appear = spread(Lane::Extract, order, total_symbols);
            order += 1;
            let idx = nodes.len();
            nodes.push(GraphNode {
                kind: NodeKind::Symbol,
                lane: Lane::Extract,
                x: center + offset,
                y: Lane::Extract.y(),
                appear,
                label: Some(symbol.name.clone()),
                path: Some(symbol.path.clone()),
                symbol_id: Some(symbol.id.clone()),
            });
            links.push(GraphLink {
                from: parent,
                to: idx,
                appear,
            });
            symbol_nodes.push(idx);
            symbol_module.push(m);
        }
    }

    // 03 · Enlazar: los símbolos centrales (los que concentran relaciones resueltas)
    // se convierten en concentradores.
    let central: std::collections::HashSet<&str> =
        map.central_symbols.iter().map(|s| s.id.as_str()).collect();
    let mut hub_sources: Vec<usize> = symbol_nodes
        .iter()
        .copied()
        .filter(|&n| {
            nodes[n]
                .symbol_id
                .as_deref()
                .is_some_and(|id| central.contains(id))
        })
        .take(MAX_HUBS)
        .collect();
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
            });
            idx
        })
        .collect();

    // 04 · Tests: los tests del repo map, colgando de un símbolo de su módulo (o del módulo).
    let tests: Vec<(usize, &RepoMapSymbolDto)> = map
        .tests
        .iter()
        .filter_map(|t| symbol_owner(&module_keys, t).map(|m| (m, t)))
        .take(MAX_TESTS)
        .collect();
    for (i, (m, test)) in tests.iter().enumerate() {
        let in_module: Vec<usize> = symbol_nodes
            .iter()
            .zip(&symbol_module)
            .filter(|(_, owner)| *owner == m)
            .map(|(&n, _)| n)
            .collect();
        let target = in_module
            .iter()
            .copied()
            .find(|&n| nodes[n].path.as_deref() == Some(test.path.as_str()))
            .or_else(|| in_module.first().copied())
            .unwrap_or(module_nodes[*m]);
        let siblings = tests[..i].iter().filter(|(mm, _)| mm == m).count();
        let appear = spread(Lane::Test, i, tests.len());
        let idx = nodes.len();
        let x = (nodes[target].x + siblings as f64 * 10.0)
            .clamp(GUTTER + 12.0, WIDTH - RIGHT_PAD - 12.0);
        nodes.push(GraphNode {
            kind: NodeKind::Test,
            lane: Lane::Test,
            x,
            y: Lane::Test.y(),
            appear,
            label: Some(test.name.clone()),
            path: Some(test.path.clone()),
            symbol_id: Some(test.id.clone()),
        });
        links.push(GraphLink {
            from: target,
            to: idx,
            appear,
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

/// Curva de la arista entre un nodo y el que cuelga de él en el carril siguiente.
pub fn link_path(graph: &MemoryGraph, link: &GraphLink) -> String {
    let a = &graph.nodes[link.from];
    let b = &graph.nodes[link.to];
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

/// Ancho mínimo (px) de la vista Memoria para escenario y panel lateral en dos columnas.
pub const COMPACT_WIDTH: f64 = 900.0;

/// La vista se apila en una columna cuando su propio ancho (no el de la ventana) no da
/// para las dos: p. ej. con el asistente o el terminal abiertos. `0` = aún sin medir.
pub fn is_compact(view_width: f64) -> bool {
    view_width > 0.0 && view_width < COMPACT_WIDTH
}

/// Encuadre del lienzo: zoom (1 = todo el grafo) y esquina superior izquierda visible.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
}

/// Zoom máximo del lienzo.
pub const MAX_ZOOM: f64 = 8.0;

impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            x: 0.0,
            y: 0.0,
        }
    }
}

impl Viewport {
    /// Ancho y alto del mundo visibles con este zoom.
    pub fn size(self) -> (f64, f64) {
        (WIDTH / self.zoom, height() / self.zoom)
    }

    /// Atributo `viewBox` del SVG.
    pub fn view_box(self) -> String {
        let (w, h) = self.size();
        format!("{:.2} {:.2} {:.2} {:.2}", self.x, self.y, w, h)
    }

    /// Mantiene el encuadre dentro del mundo.
    fn clamped(self) -> Self {
        let zoom = self.zoom.clamp(1.0, MAX_ZOOM);
        let (w, h) = (WIDTH / zoom, height() / zoom);
        Self {
            zoom,
            x: self.x.clamp(0.0, WIDTH - w),
            y: self.y.clamp(0.0, height() - h),
        }
    }

    /// Zoom por `factor` dejando fijo el punto bajo el cursor (`fx`, `fy` en 0..=1 del lienzo).
    pub fn zoom_at(self, factor: f64, fx: f64, fy: f64) -> Self {
        let (w, h) = self.size();
        let (px, py) = (self.x + fx * w, self.y + fy * h);
        let zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        let (nw, nh) = (WIDTH / zoom, height() / zoom);
        Self {
            zoom,
            x: px - fx * nw,
            y: py - fy * nh,
        }
        .clamped()
    }

    /// Desplaza el encuadre una fracción (`dx`, `dy`) del lienzo visible (arrastre).
    pub fn pan_by(self, dx: f64, dy: f64) -> Self {
        let (w, h) = self.size();
        Self {
            x: self.x - dx * w,
            y: self.y - dy * h,
            ..self
        }
        .clamped()
    }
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
            ..Default::default()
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
    fn sin_nada_indexado_no_hay_grafo() {
        assert!(build(&MemoryStatusDto::default(), None, "nuevo").is_empty());
        // Un repo map sin módulos tampoco dibuja nada (ni datos de relleno).
        let vacio = RepoMapDto::default();
        assert!(build(&status(), Some(&vacio), "arka").is_empty());
        assert!(!build(&status(), Some(&map()), "arka").is_empty());
    }

    #[test]
    fn solo_dibuja_simbolos_reales_aunque_el_indice_tenga_miles() {
        let mut s = status();
        s.symbols = 10_000;
        s.edges = 9_000;
        let g = build(&s, Some(&map()), "arka");
        let symbols = of_kind(&g, NodeKind::Symbol);
        let ids: Vec<_> = symbols.iter().filter_map(|n| n.symbol_id.clone()).collect();
        assert_eq!(ids, ["s1", "s2"]);
        // Ni arcos inventados entre símbolos: ninguna arista une dos símbolos.
        assert!(g.links.iter().all(|l| {
            !(g.nodes[l.from].kind == NodeKind::Symbol && g.nodes[l.to].kind == NodeKind::Symbol)
        }));
        assert!(g.links.iter().all(|l| g.nodes[l.to].y >= g.nodes[l.from].y));
    }

    #[test]
    fn todo_nodo_salvo_la_raiz_y_la_publicacion_es_seleccionable() {
        let g = build(&status(), Some(&map()), "arka");
        for n in &g.nodes {
            match n.kind {
                NodeKind::Module => assert!(n.path.is_some(), "{n:?}"),
                NodeKind::Symbol | NodeKind::Hub | NodeKind::Test => {
                    assert!(n.symbol_id.is_some() && n.label.is_some(), "{n:?}")
                }
                _ => {}
            }
        }
    }

    #[test]
    fn ningun_nodo_se_sale_del_carril() {
        let mut m = map();
        m.central_symbols = (0..9)
            .map(|i| symbol(&format!("c{i}"), &format!("Sym{i}"), "crates/ui/x.rs"))
            .collect();
        let g = build(&status(), Some(&m), "arka");
        for n in &g.nodes {
            assert!(
                n.x >= GUTTER && n.x <= WIDTH - RIGHT_PAD,
                "{:?} en x={}",
                n.kind,
                n.x
            );
        }
    }

    #[test]
    fn los_simbolos_que_no_pertenecen_a_ningun_modulo_dibujado_se_omiten() {
        let mut m = map();
        m.entry_points.push(symbol("x", "fuera", "otro/sitio.rs"));
        let g = build(&status(), Some(&m), "arka");
        assert!(
            of_kind(&g, NodeKind::Symbol)
                .iter()
                .all(|n| n.symbol_id.as_deref() != Some("x"))
        );
    }

    #[test]
    fn los_simbolos_centrales_se_convierten_en_concentradores_con_su_id() {
        let g = build(&status(), Some(&map()), "arka");
        let hubs = of_kind(&g, NodeKind::Hub);
        let ids: Vec<_> = hubs.iter().filter_map(|h| h.symbol_id.clone()).collect();
        // Solo los centrales concentran relaciones; el punto de entrada `main` no.
        assert_eq!(ids, ["s1"]);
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
        // Los cuatro centrales de `core`.
        assert_eq!(xs.len(), 4);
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
        for l in &g.links {
            assert!(l.appear >= g.nodes[l.from].appear);
        }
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
    fn los_tests_reales_cuelgan_de_un_simbolo_de_su_modulo() {
        let g = build(&status(), Some(&map()), "arka");
        let tests: Vec<usize> = g
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == NodeKind::Test)
            .map(|(i, _)| i)
            .collect();
        // Solo el test que trae el repo map, aunque el índice cuente 4.
        assert_eq!(tests.len(), 1);
        assert_eq!(g.nodes[tests[0]].label.as_deref(), Some("bus_dispatches"));
        let parent = g.links.iter().find(|l| l.to == tests[0]).unwrap().from;
        assert_eq!(g.nodes[parent].symbol_id.as_deref(), Some("s1"));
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
        let vertical = g.links.first().unwrap();
        assert!(link_path(&g, vertical).starts_with('M') && link_path(&g, vertical).contains('C'));
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(1.0), format!("00:{:02}", REPLAY_SECONDS as u64));
    }

    #[test]
    fn el_encuadre_inicial_muestra_todo_el_grafo() {
        let v = Viewport::default();
        assert_eq!(
            v.view_box(),
            format!("0.00 0.00 {WIDTH:.2} {:.2}", height())
        );
    }

    #[test]
    fn el_zoom_deja_fijo_el_punto_bajo_el_cursor_y_se_acota() {
        let v = Viewport::default().zoom_at(2.0, 0.25, 0.5);
        assert_eq!(v.zoom, 2.0);
        // El punto que estaba al 25 % del ancho sigue al 25 % tras el zoom.
        let (w, _) = v.size();
        assert!((v.x + 0.25 * w - 0.25 * WIDTH).abs() < 1e-9);
        assert_eq!(
            Viewport::default().zoom_at(0.5, 0.5, 0.5),
            Viewport::default()
        );
        assert_eq!(Viewport::default().zoom_at(100.0, 0.5, 0.5).zoom, MAX_ZOOM);
    }

    #[test]
    fn arrastrar_mueve_el_encuadre_sin_salirse_del_mundo() {
        let v = Viewport::default().zoom_at(4.0, 0.5, 0.5);
        let moved = v.pan_by(0.1, 0.0);
        let (w, _) = v.size();
        assert!((moved.x - (v.x - 0.1 * w)).abs() < 1e-9);
        let far = v.pan_by(-100.0, -100.0);
        let (w, h) = far.size();
        assert!((far.x - (WIDTH - w)).abs() < 1e-9 && (far.y - (height() - h)).abs() < 1e-9);
        // Sin zoom no hay a dónde moverse.
        assert_eq!(Viewport::default().pan_by(0.3, 0.3), Viewport::default());
    }

    #[test]
    fn la_vista_se_apila_cuando_el_panel_es_estrecho_aunque_la_ventana_sea_ancha() {
        // Con el asistente u otro panel lateral abierto la vista mide menos que la ventana:
        // el criterio es el ancho de la propia vista, no el del viewport.
        assert!(is_compact(COMPACT_WIDTH - 1.0));
        assert!(is_compact(320.0));
        assert!(!is_compact(COMPACT_WIDTH));
        assert!(!is_compact(1400.0));
        // Sin medida todavía (0) no se fuerza el modo compacto.
        assert!(!is_compact(0.0));
    }

    #[test]
    fn los_simbolos_cuelgan_de_su_modulo_aunque_la_ruta_del_modulo_sea_un_archivo() {
        // Índices anteriores guardan como ruta del módulo la de su primer archivo.
        let mut sym = symbol("s1", "Api", "modules/mrwcarrier/classes/Api.php");
        sym.module = "mrwcarrier".into();
        let map = RepoMapDto {
            modules: vec![
                module("mrwcarrier", "modules/mrwcarrier/mrwcarrier.php", 30, 5),
                module("tema", "themes/tema/index.php", 10, 1),
            ],
            central_symbols: vec![sym],
            ..Default::default()
        };
        let g = build(&status(), Some(&map), "shop");
        let symbols = of_kind(&g, NodeKind::Symbol);
        assert_eq!(symbols.len(), 1);
        let parent = g
            .links
            .iter()
            .find(|l| g.nodes[l.to].symbol_id.as_deref() == Some("s1"))
            .map(|l| &g.nodes[l.from])
            .expect("enlace al módulo");
        assert_eq!(parent.label.as_deref(), Some("mrwcarrier"));
    }
}
