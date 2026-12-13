//! F-02.5 (#173): layout «plano de metro» del grafo inmersivo.
//!
//! Convierte las filas de `GraphLayout` (carriles y aristas por fila) en un mapa de
//! estaciones (commits), vías (aristas octilineales a 0°, 45° y 90° con esquinas
//! redondeadas), transbordos (merges o commits con varias ramas) y líneas (ramas con
//! badge `M1`, `M2`…). Lógica pura: se prueba en nativo y la UI solo pinta.

use std::collections::HashMap;
use std::fmt::Write as _;

use arka_contract::{EdgeKind, GraphRowDto, RefKind};

pub use crate::graph_camera::Point;

/// Separación vertical entre estaciones (px del mundo).
pub const ROW_GAP: f64 = 52.0;
/// Separación horizontal entre carriles.
pub const LANE_GAP: f64 = 36.0;
/// Margen alrededor del mapa.
pub const MARGIN: f64 = 48.0;
/// Radio de una estación normal (el avatar mide `2 * STATION_R`).
pub const STATION_R: f64 = 12.0;
/// Radio de un transbordo.
pub const INTERCHANGE_R: f64 = 15.0;
/// Distancia entre la última vía y la rail de etiquetas.
pub const RAIL_GAP: f64 = 44.0;
/// Ancho reservado para las etiquetas en la rail.
pub const RAIL_WIDTH: f64 = 560.0;
/// Radio de las esquinas de las vías.
pub const CORNER_R: f64 = 10.0;
/// Filas por bloque de virtualización.
pub const CHUNK: usize = 48;

/// Estilo de trazado de las vías.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapStyle {
    /// Octilineal (0°, 45°, 90°) con esquinas redondeadas.
    Metro,
    /// Curvas Bézier como el Historial clásico.
    Topological,
}

/// Tipo de estación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationKind {
    Stop,
    /// Merge o commit apuntado por varias ramas.
    Interchange,
    /// Tip de una rama.
    Terminal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    /// Índice de la fila en el historial cargado.
    pub index: usize,
    pub pos: Point,
    pub lane: u32,
    /// Índice de paleta (`--lane-N`).
    pub color: u32,
    pub kind: StationKind,
    pub is_head: bool,
    pub tags: Vec<String>,
    /// Ramas locales y remotas que apuntan aquí.
    pub branches: Vec<String>,
    /// Badges de línea (`M1`…) de las ramas que terminan aquí.
    pub badges: Vec<String>,
}

impl Station {
    pub fn radius(&self) -> f64 {
        if self.kind == StationKind::Interchange {
            INTERCHANGE_R
        } else {
            STATION_R
        }
    }
}

/// Vía que sale de la fila `row`. Los tramos rectos consecutivos de un mismo dueño se
/// funden en una sola vía hasta el final de su bloque de `CHUNK` filas.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub row: usize,
    pub from_lane: u32,
    pub to_lane: u32,
    pub kind: EdgeKind,
    pub color: u32,
    pub points: Vec<Point>,
    /// Trazado SVG (`d`).
    pub d: String,
    /// Commit hijo dueño de la vía (índice de fila).
    pub child: usize,
    /// Hash del padre al que lleva la vía.
    pub parent: Option<String>,
}

/// Línea de metro: una rama con su badge.
#[derive(Debug, Clone, PartialEq)]
pub struct MetroLine {
    pub badge: String,
    pub name: String,
    pub color: u32,
    /// Fila del tip de la rama.
    pub tip: usize,
    pub remote: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MetroMap {
    pub stations: Vec<Station>,
    pub tracks: Vec<Track>,
    /// Índice de la primera vía de cada fila (las vías van ordenadas por fila).
    pub track_start: Vec<usize>,
    pub lines: Vec<MetroLine>,
    pub width: f64,
    pub height: f64,
    /// X de la rail de etiquetas.
    pub rail_x: f64,
    pub max_lanes: u32,
}

/// Posición de la estación de la fila `row` en el carril `lane`.
pub fn station_pos(row: usize, lane: u32) -> Point {
    Point::new(
        MARGIN + f64::from(lane) * LANE_GAP,
        MARGIN + row as f64 * ROW_GAP,
    )
}

/// Fila aproximada para una coordenada `y` del mundo.
pub fn row_of_y(y: f64) -> usize {
    ((y - MARGIN) / ROW_GAP).floor().max(0.0) as usize
}

/// Rango de filas `[first, last)` a pintar para la franja `[top, bottom]` del mundo.
/// Se redondea a bloques de `CHUNK` con un bloque de margen, para que el paneo
/// no vuelva a renderizar hasta cruzar un bloque.
pub fn visible_rows(top: f64, bottom: f64, len: usize) -> (usize, usize) {
    let a = row_of_y(top) / CHUNK;
    let b = row_of_y(bottom.max(top)) / CHUNK + 1;
    let first = (a.saturating_sub(1) * CHUNK).min(len);
    let last = ((b + 1) * CHUNK).min(len);
    (first, last.max(first))
}

/// Dónde se dobla una vía entre dos carriles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bend {
    /// Justo al salir (merge: la vía sale del transbordo hacia el otro carril).
    Start,
    /// Justo al llegar (fork: la vía converge en la estación de abajo).
    End,
}

/// Puntos de una vía octilineal de `a` a `b` (con `b` debajo de `a`).
pub fn octilinear(a: Point, b: Point, bend: Bend) -> Vec<Point> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx.abs() < 1e-9 {
        return vec![a, b];
    }
    let s = dx.signum();
    if dx.abs() <= dy {
        let d = dx.abs();
        return match bend {
            Bend::Start => vec![a, Point::new(b.x, a.y + d), b],
            Bend::End => vec![a, Point::new(a.x, b.y - d), b],
        };
    }
    // Salto más ancho que alto: diagonal, tramo horizontal y diagonal.
    let h = dy / 2.0;
    vec![
        a,
        Point::new(a.x + s * h, a.y + h),
        Point::new(b.x - s * h, a.y + h),
        b,
    ]
}

fn fmt_num(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r}")
    }
}

/// Trazado SVG de una polilínea con las esquinas redondeadas (radio máximo `r`).
pub fn rounded_path(points: &[Point], r: f64) -> String {
    let mut d = String::new();
    let Some(first) = points.first() else {
        return d;
    };
    let _ = write!(d, "M{} {}", fmt_num(first.x), fmt_num(first.y));
    if points.len() == 1 {
        return d;
    }
    for i in 1..points.len() - 1 {
        let (p0, p1, p2) = (points[i - 1], points[i], points[i + 1]);
        let l1 = (p1.x - p0.x).hypot(p1.y - p0.y);
        let l2 = (p2.x - p1.x).hypot(p2.y - p1.y);
        let rr = r.min(l1 / 2.0).min(l2 / 2.0);
        if rr <= 0.0 {
            let _ = write!(d, " L{} {}", fmt_num(p1.x), fmt_num(p1.y));
            continue;
        }
        let a = Point::new(
            p1.x - (p1.x - p0.x) / l1 * rr,
            p1.y - (p1.y - p0.y) / l1 * rr,
        );
        let b = Point::new(
            p1.x + (p2.x - p1.x) / l2 * rr,
            p1.y + (p2.y - p1.y) / l2 * rr,
        );
        let _ = write!(
            d,
            " L{} {} Q{} {} {} {}",
            fmt_num(a.x),
            fmt_num(a.y),
            fmt_num(p1.x),
            fmt_num(p1.y),
            fmt_num(b.x),
            fmt_num(b.y)
        );
    }
    let last = points[points.len() - 1];
    let _ = write!(d, " L{} {}", fmt_num(last.x), fmt_num(last.y));
    d
}

/// Curva Bézier del Historial clásico (modo Topológico).
fn topological_path(a: Point, b: Point) -> String {
    if (a.x - b.x).abs() < 1e-9 {
        return rounded_path(&[a, b], 0.0);
    }
    let k = (b.y - a.y) * 0.6;
    format!(
        "M{} {} C{} {}, {} {}, {} {}",
        fmt_num(a.x),
        fmt_num(a.y),
        fmt_num(a.x),
        fmt_num(a.y + k),
        fmt_num(b.x),
        fmt_num(b.y - k),
        fmt_num(b.x),
        fmt_num(b.y)
    )
}

/// Índice hash → fila.
pub fn index_by_hash(rows: &[GraphRowDto]) -> HashMap<String, usize> {
    rows.iter()
        .enumerate()
        .map(|(i, r)| (r.hash.clone(), i))
        .collect()
}

fn kind_of(r: &GraphRowDto) -> StationKind {
    let branches = r
        .refs
        .iter()
        .filter(|x| matches!(x.kind, RefKind::Local | RefKind::Remote))
        .count();
    let locals = r.refs.iter().filter(|x| x.kind == RefKind::Local).count();
    if r.parents.len() > 1 || locals > 1 || (locals == 0 && branches > 1) {
        StationKind::Interchange
    } else if branches > 0 {
        StationKind::Terminal
    } else {
        StationKind::Stop
    }
}

/// Escribe `v` en el carril `lane`, ampliando el vector si hace falta.
fn set_lane<T: Clone>(lanes: &mut Vec<Option<T>>, lane: u32, v: T) {
    let l = lane as usize;
    if lanes.len() <= l {
        lanes.resize(l + 1, None);
    }
    lanes[l] = Some(v);
}

/// Construye el mapa completo de las filas cargadas.
pub fn build(rows: &[GraphRowDto], style: MapStyle) -> MetroMap {
    let mut lines: Vec<MetroLine> = Vec::new();
    let mut stations = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let mut badges = Vec::new();
        let mut branches = Vec::new();
        let mut tags = Vec::new();
        let mut is_head = false;
        for rf in &r.refs {
            match rf.kind {
                RefKind::Head => is_head = true,
                RefKind::Tag => tags.push(rf.name.clone()),
                RefKind::Local | RefKind::Remote => {
                    if rf.is_current {
                        is_head = true;
                    }
                    branches.push(rf.name.clone());
                    // Una rama remota con la misma rama local en el mismo commit no crea línea nueva.
                    let short = rf.name.split_once('/').map_or(rf.name.as_str(), |x| x.1);
                    let dup = rf.kind == RefKind::Remote
                        && r.refs
                            .iter()
                            .any(|o| o.kind == RefKind::Local && o.name == short);
                    if !dup {
                        let badge = format!("M{}", lines.len() + 1);
                        badges.push(badge.clone());
                        lines.push(MetroLine {
                            badge,
                            name: rf.name.clone(),
                            color: r.color,
                            tip: i,
                            remote: rf.kind == RefKind::Remote,
                        });
                    }
                }
            }
        }
        stations.push(Station {
            index: i,
            pos: station_pos(i, r.lane),
            lane: r.lane,
            color: r.color,
            kind: kind_of(r),
            is_head,
            tags,
            branches,
            badges,
        });
    }

    // Dueño de cada carril: (fila hija, hash del padre al que espera).
    let mut owner: Vec<Option<(usize, String)>> = Vec::new();
    // Tramo recto abierto que llega a la fila actual por cada carril (índice en `tracks`).
    let mut open: Vec<Option<usize>> = Vec::new();
    let mut tracks: Vec<Track> = Vec::new();
    let mut track_start = Vec::with_capacity(rows.len());
    let mut max_lanes = 1u32;
    for (i, r) in rows.iter().enumerate() {
        track_start.push(tracks.len());
        max_lanes = max_lanes.max(r.width).max(r.lane + 1);
        // Sin clonar: la fila anterior solo se lee y la siguiente se construye aparte.
        let prev_owner = std::mem::take(&mut owner);
        let prev_open = std::mem::take(&mut open);
        let mut next_owner: Vec<Option<(usize, String)>> = Vec::new();
        let mut next_open: Vec<Option<usize>> = Vec::new();
        let mut merge_k = 1usize;
        for e in &r.edges {
            let (child, parent) = if e.from == r.lane {
                let p = if e.kind == EdgeKind::Merge {
                    let p = r.parents.get(merge_k).cloned();
                    merge_k += 1;
                    p
                } else {
                    r.parents.first().cloned()
                };
                (i, p)
            } else {
                match prev_owner.get(e.from as usize).cloned().flatten() {
                    Some((c, p)) => (c, Some(p)),
                    None => (i, None),
                }
            };
            if let Some(p) = &parent {
                set_lane(&mut next_owner, e.to, (child, p.clone()));
            }
            let a = station_pos(i, e.from);
            let b = station_pos(i + 1, e.to);
            let color = if e.kind == EdgeKind::Merge {
                e.to
            } else {
                e.from
            } % 8;
            let straight = e.from == e.to;
            // Los carriles pasantes emiten un tramo recto por fila: se funden en una sola
            // vía por bloque de virtualización (con 40 carriles serían 40 nodos SVG por fila).
            let run = straight && i % CHUNK != 0;
            let joined = run
                .then(|| prev_open.get(e.from as usize).copied().flatten())
                .flatten()
                .filter(|&j| {
                    let t = &tracks[j];
                    t.child == child && t.parent == parent && t.color == color
                });
            let at = match joined {
                Some(j) => {
                    if let Some(end) = tracks[j].points.last_mut() {
                        *end = b;
                    }
                    j
                }
                None => {
                    let points = match style {
                        MapStyle::Metro => {
                            let bend = if e.kind == EdgeKind::Fork {
                                Bend::End
                            } else {
                                Bend::Start
                            };
                            octilinear(a, b, bend)
                        }
                        MapStyle::Topological => vec![a, b],
                    };
                    tracks.push(Track {
                        row: i,
                        from_lane: e.from,
                        to_lane: e.to,
                        kind: e.kind,
                        color,
                        points,
                        d: String::new(),
                        child,
                        parent,
                    });
                    tracks.len() - 1
                }
            };
            if straight {
                set_lane(&mut next_open, e.to, at);
            }
        }
        owner = next_owner;
        open = next_open;
    }
    // El trazado se calcula una vez por vía, ya con los tramos rectos fundidos.
    for t in &mut tracks {
        t.d = match style {
            MapStyle::Metro => rounded_path(&t.points, CORNER_R),
            MapStyle::Topological => match (t.points.first(), t.points.last()) {
                (Some(&a), Some(&b)) => topological_path(a, b),
                _ => String::new(),
            },
        };
    }

    let rail_x = MARGIN + f64::from(max_lanes.saturating_sub(1)) * LANE_GAP + RAIL_GAP;
    let height = if rows.is_empty() {
        MARGIN * 2.0
    } else {
        station_pos(rows.len() - 1, 0).y + MARGIN
    };
    MetroMap {
        stations,
        tracks,
        track_start,
        lines,
        width: rail_x + RAIL_WIDTH,
        height,
        rail_x,
        max_lanes,
    }
}

/// Filas de la ruta de un commit: sus primeros padres hacia abajo, sus descendientes por
/// primer padre hacia arriba y, si es un merge, la rama integrada hasta su base.
pub fn route_of(rows: &[GraphRowDto], idx: &HashMap<String, usize>, start: usize) -> Vec<bool> {
    route_with(rows, idx, &first_parent_children(rows, idx), start)
}

/// Filas que son primer padre de alguna otra. No depende del commit de partida: el
/// grafo inmersivo lo calcula una vez por historial y no en cada hover (#338).
pub fn first_parent_children(rows: &[GraphRowDto], idx: &HashMap<String, usize>) -> Vec<bool> {
    let mut has_fp_child = vec![false; rows.len()];
    for j in 0..rows.len() {
        if let Some(p) = first_parent(rows, idx, j) {
            has_fp_child[p] = true;
        }
    }
    has_fp_child
}

/// [`route_of`] con el índice de [`first_parent_children`] ya calculado.
pub fn route_with(
    rows: &[GraphRowDto],
    idx: &HashMap<String, usize>,
    has_fp_child: &[bool],
    start: usize,
) -> Vec<bool> {
    let mut on = vec![false; rows.len()];
    if start >= rows.len() {
        return on;
    }
    let follow = |from: usize, on: &mut Vec<bool>| {
        let mut cur = Some(from);
        while let Some(i) = cur {
            if on[i] && i != from {
                break;
            }
            on[i] = true;
            cur = first_parent(rows, idx, i);
        }
    };
    follow(start, &mut on);
    for p in rows[start].parents.iter().skip(1) {
        if let Some(&pi) = idx.get(p) {
            follow(pi, &mut on);
        }
    }
    // Descendientes hacia los tips: por primer padre y, cuando una rama termina en un
    // merge (su último commit no tiene hijo por primer padre), por el merge que la integra.
    let mut desc = vec![false; rows.len()];
    desc[start] = true;
    for i in (0..start).rev() {
        let reaches = rows[i].parents.iter().enumerate().any(|(k, p)| {
            idx.get(p)
                .is_some_and(|&pi| pi <= start && desc[pi] && (k == 0 || !has_fp_child[pi]))
        });
        if reaches {
            desc[i] = true;
            on[i] = true;
        }
    }
    on
}

/// Filas de una línea: el tip y sus primeros padres.
pub fn line_rows(rows: &[GraphRowDto], idx: &HashMap<String, usize>, tip: usize) -> Vec<bool> {
    let mut on = vec![false; rows.len()];
    let mut cur = (tip < rows.len()).then_some(tip);
    while let Some(i) = cur {
        if on[i] {
            break;
        }
        on[i] = true;
        cur = first_parent(rows, idx, i);
    }
    on
}

/// Todos los ancestros cargados de `start` (incluido).
pub fn ancestors(rows: &[GraphRowDto], idx: &HashMap<String, usize>, start: usize) -> Vec<bool> {
    let mut on = vec![false; rows.len()];
    let mut stack = vec![start];
    while let Some(i) = stack.pop() {
        if i >= rows.len() || on[i] {
            continue;
        }
        on[i] = true;
        stack.extend(rows[i].parents.iter().filter_map(|p| idx.get(p).copied()));
    }
    on
}

/// Primer padre cargado.
pub fn first_parent(rows: &[GraphRowDto], idx: &HashMap<String, usize>, i: usize) -> Option<usize> {
    rows.get(i)?
        .parents
        .first()
        .and_then(|p| idx.get(p).copied())
}

/// Hijo por primer padre más cercano (encima), prefiriendo el del mismo carril; si no
/// hay ninguno, cualquier hijo.
pub fn first_child(rows: &[GraphRowDto], idx: &HashMap<String, usize>, i: usize) -> Option<usize> {
    let _ = idx;
    let me = rows.get(i)?;
    let mut nearest = None;
    let mut any = None;
    for j in (0..i).rev() {
        let r = &rows[j];
        if r.parents.first() == Some(&me.hash) {
            if r.lane == me.lane {
                return Some(j);
            }
            nearest.get_or_insert(j);
        } else if r.parents.iter().any(|p| p == &me.hash) {
            any.get_or_insert(j);
        }
    }
    nearest.or(any)
}

/// Iniciales del autor para la estación sin avatar.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = |w: &str| {
        w.chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
    };
    match words.as_slice() {
        [] => "?".into(),
        [one] => first(one).unwrap_or_else(|| "?".into()),
        [a, .., b] => format!(
            "{}{}",
            first(a).unwrap_or_default(),
            first(b).unwrap_or_default()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{EdgeKind, GraphEdgeDto, GraphRowDto, RefKind, RefLabelDto, RefLocation};

    fn e(from: u32, to: u32, kind: EdgeKind) -> GraphEdgeDto {
        GraphEdgeDto { from, to, kind }
    }

    fn branch(name: &str) -> RefLabelDto {
        RefLabelDto {
            name: name.into(),
            kind: RefKind::Local,
            location: Some(RefLocation::Both),
            is_current: false,
        }
    }

    fn row(hash: &str, parents: &[&str], lane: u32, edges: Vec<GraphEdgeDto>) -> GraphRowDto {
        GraphRowDto {
            hash: hash.into(),
            short_hash: hash.chars().take(7).collect(),
            parents: parents.iter().map(|p| (*p).to_string()).collect(),
            summary: format!("commit {hash}"),
            author_name: "Ana".into(),
            author_email: "ana@x.com".into(),
            date: "2026-12-01T10:00:00Z".into(),
            refs: vec![],
            lane,
            color: lane % 8,
            edges,
            width: 2,
            worktrees: vec![],
            unpushed: false,
            remote_only: false,
        }
    }

    /// m (merge de main y feature) ← a (main) / f (feature) ← base
    fn merge_topology() -> Vec<GraphRowDto> {
        let mut m = row(
            "m",
            &["a", "f"],
            0,
            vec![e(0, 0, EdgeKind::Straight), e(0, 1, EdgeKind::Merge)],
        );
        m.refs = vec![
            RefLabelDto {
                name: "HEAD".into(),
                kind: RefKind::Head,
                location: None,
                is_current: false,
            },
            RefLabelDto {
                is_current: true,
                ..branch("main")
            },
        ];
        let a = row(
            "a",
            &["base"],
            0,
            vec![e(0, 0, EdgeKind::Straight), e(1, 1, EdgeKind::Straight)],
        );
        let mut f = row(
            "f",
            &["base"],
            1,
            vec![e(0, 0, EdgeKind::Straight), e(1, 0, EdgeKind::Fork)],
        );
        f.refs = vec![branch("feature")];
        let mut base = row("base", &[], 0, vec![]);
        base.refs = vec![RefLabelDto {
            name: "v1.0".into(),
            kind: RefKind::Tag,
            location: None,
            is_current: false,
        }];
        vec![m, a, f, base]
    }

    #[test]
    fn f_02_5_cada_commit_es_una_estacion_en_su_carril() {
        let map = build(&merge_topology(), MapStyle::Metro);
        assert_eq!(map.stations.len(), 4);
        let s0 = &map.stations[0];
        let s2 = &map.stations[2];
        assert_eq!(s0.pos, station_pos(0, 0));
        assert_eq!(s2.pos, station_pos(2, 1));
        assert!(s2.pos.x > s0.pos.x, "el carril 1 va a la derecha");
        assert!(map.stations[3].pos.y > s0.pos.y, "lo antiguo queda abajo");
    }

    #[test]
    fn f_02_5_los_merges_son_transbordos_y_los_tips_terminales() {
        let map = build(&merge_topology(), MapStyle::Metro);
        assert_eq!(map.stations[0].kind, StationKind::Interchange);
        assert_eq!(map.stations[1].kind, StationKind::Stop);
        assert_eq!(map.stations[2].kind, StationKind::Terminal);
        assert!(map.stations[0].is_head);
        assert_eq!(map.stations[3].tags, vec!["v1.0".to_string()]);
        assert_eq!(map.stations[3].kind, StationKind::Stop);
    }

    #[test]
    fn f_02_5_varias_ramas_en_un_commit_tambien_son_transbordo() {
        let mut rows = merge_topology();
        rows[1].refs = vec![branch("release"), branch("hotfix")];
        let map = build(&rows, MapStyle::Metro);
        assert_eq!(map.stations[1].kind, StationKind::Interchange);
    }

    #[test]
    fn f_02_5_las_lineas_tienen_badge_estable_por_orden_de_aparicion() {
        let map = build(&merge_topology(), MapStyle::Metro);
        let names: Vec<_> = map
            .lines
            .iter()
            .map(|l| (l.badge.as_str(), l.name.as_str(), l.tip))
            .collect();
        assert_eq!(names, vec![("M1", "main", 0), ("M2", "feature", 2)]);
        assert_eq!(map.lines[1].color, 1);
        assert_eq!(map.stations[2].badges, vec!["M2".to_string()]);
    }

    #[test]
    fn f_02_5_las_vias_son_octilineales() {
        let map = build(&merge_topology(), MapStyle::Metro);
        assert!(!map.tracks.is_empty());
        for t in &map.tracks {
            for w in t.points.windows(2) {
                let dx = (w[1].x - w[0].x).abs();
                let dy = (w[1].y - w[0].y).abs();
                let ok = dx < 1e-6 || dy < 1e-6 || (dx - dy).abs() < 1e-6;
                assert!(ok, "segmento no octilineal: {w:?}");
            }
        }
    }

    #[test]
    fn f_02_5_las_vias_conectan_estaciones() {
        let map = build(&merge_topology(), MapStyle::Metro);
        let merge = map
            .tracks
            .iter()
            .find(|t| t.kind == EdgeKind::Merge)
            .expect("vía de merge");
        assert_eq!(merge.points.first().copied(), Some(station_pos(0, 0)));
        assert_eq!(merge.points.last().copied(), Some(station_pos(1, 1)));
        assert_eq!(merge.child, 0);
        assert_eq!(merge.parent.as_deref(), Some("f"));
        let fork = map
            .tracks
            .iter()
            .find(|t| t.kind == EdgeKind::Fork)
            .expect("vía de fork");
        assert_eq!(fork.points.last().copied(), Some(station_pos(3, 0)));
        assert_eq!(fork.child, 2, "la vía que converge pertenece a feature");
        assert_eq!(fork.parent.as_deref(), Some("base"));
    }

    #[test]
    fn f_02_5_el_tramo_pasante_hereda_su_dueno() {
        let map = build(&merge_topology(), MapStyle::Metro);
        // Fila 1, carril 1: tramo pasante de la vía m → f.
        let pass = map
            .tracks
            .iter()
            .find(|t| t.row == 1 && t.from_lane == 1)
            .expect("tramo pasante");
        assert_eq!(pass.child, 0);
        assert_eq!(pass.parent.as_deref(), Some("f"));
    }

    /// `lanes` ramas abiertas en paralelo y `n` commits de main debajo: como los
    /// historiales grandes con decenas de carriles pasantes por fila.
    fn wide_history(lanes: u32, n: usize) -> Vec<GraphRowDto> {
        let mut rows = Vec::new();
        for k in 0..lanes {
            let edges = (0..=k).map(|l| e(l, l, EdgeKind::Straight)).collect();
            let parent = if k == 0 {
                "c0".to_string()
            } else {
                format!("x{k}")
            };
            rows.push(row(&format!("tip{k}"), &[parent.as_str()], k, edges));
        }
        for c in 0..n {
            let edges = (0..lanes).map(|l| e(l, l, EdgeKind::Straight)).collect();
            let parent = format!("c{}", c + 1);
            rows.push(row(&format!("c{c}"), &[parent.as_str()], 0, edges));
        }
        rows
    }

    #[test]
    fn f_02_5_los_carriles_pasantes_se_funden_por_bloque() {
        // Antes: una vía SVG por carril y fila (40 × 1000). Ahora: una por carril y bloque.
        let rows = wide_history(40, 1000);
        let map = build(&rows, MapStyle::Metro);
        let blocks = rows.len().div_ceil(CHUNK);
        assert!(
            map.tracks.len() <= 40 * blocks + rows.len(),
            "{} vías para {} filas",
            map.tracks.len(),
            rows.len()
        );
        // Ninguna vía cruza un límite de bloque: el recorte por filas sigue siendo exacto.
        for t in &map.tracks {
            let end_row = row_of_y(t.points.last().unwrap().y + 1.0);
            assert!(end_row <= (t.row / CHUNK + 1) * CHUNK, "{t:?}");
        }
        // track_start sigue ordenado y apunta a vías que empiezan en su fila o después.
        assert!(map.track_start.windows(2).all(|w| w[0] <= w[1]));
        for (r, &s) in map.track_start.iter().enumerate() {
            assert!(map.tracks[s..].iter().all(|t| t.row >= r));
        }
    }

    #[test]
    fn f_02_5_la_via_fundida_conserva_dueno_y_trazado() {
        let rows = wide_history(3, 10);
        let map = build(&rows, MapStyle::Metro);
        // Carril 1: desde tip1 (fila 1) hasta el final de lo cargado, una sola vía.
        let lane1: Vec<_> = map
            .tracks
            .iter()
            .filter(|t| t.from_lane == 1 && t.to_lane == 1)
            .collect();
        assert_eq!(lane1.len(), 1, "{lane1:?}");
        let t = lane1[0];
        assert_eq!(t.child, 1);
        assert_eq!(t.parent.as_deref(), Some("x1"));
        assert_eq!(
            t.points,
            vec![station_pos(1, 1), station_pos(rows.len(), 1)]
        );
        assert_eq!(t.d, rounded_path(&t.points, CORNER_R));
        // Los tramos de dueños distintos no se funden: main cambia de hijo en cada commit
        // (una vía por commit) y la vía de tip0 hasta c0 es una sola.
        let lane0 = map.tracks.iter().filter(|t| t.from_lane == 0).count();
        assert_eq!(lane0, 1 + 10);
    }

    #[test]
    fn f_02_5_el_ultimo_commit_sin_padre_no_tiene_vias() {
        let map = build(&merge_topology(), MapStyle::Metro);
        assert!(map.tracks.iter().all(|t| t.row != 3));
    }

    #[test]
    fn f_02_5_el_modo_topologico_usa_curvas() {
        let map = build(&merge_topology(), MapStyle::Topological);
        let merge = map
            .tracks
            .iter()
            .find(|t| t.kind == EdgeKind::Merge)
            .unwrap();
        assert!(merge.d.contains('C'), "{}", merge.d);
        let metro = build(&merge_topology(), MapStyle::Metro);
        let merge = metro
            .tracks
            .iter()
            .find(|t| t.kind == EdgeKind::Merge)
            .unwrap();
        assert!(!merge.d.contains('C'), "{}", merge.d);
    }

    #[test]
    fn f_02_5_las_esquinas_se_redondean() {
        let pts = [
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
            Point::new(10.0, 20.0),
        ];
        let d = rounded_path(&pts, 4.0);
        assert!(d.starts_with("M0 0"), "{d}");
        assert!(d.contains('Q'), "{d}");
        assert!(d.ends_with("L10 20"), "{d}");
        assert_eq!(rounded_path(&pts[..1], 4.0), "M0 0");
    }

    #[test]
    fn f_02_5_salto_largo_entre_carriles_usa_tramo_horizontal() {
        let pts = octilinear(Point::new(0.0, 0.0), Point::new(200.0, 40.0), Bend::Start);
        assert_eq!(pts.first().copied(), Some(Point::new(0.0, 0.0)));
        assert_eq!(pts.last().copied(), Some(Point::new(200.0, 40.0)));
        assert!(
            pts.windows(2)
                .any(|w| (w[0].y - w[1].y).abs() < 1e-6 && w[0].x != w[1].x)
        );
    }

    #[test]
    fn f_02_5_el_mapa_reserva_la_rail_de_etiquetas_a_la_derecha() {
        let map = build(&merge_topology(), MapStyle::Metro);
        let max_x = map.stations.iter().map(|s| s.pos.x).fold(0.0, f64::max);
        assert!(map.rail_x > max_x + STATION_R);
        assert!(map.width > map.rail_x);
        assert!(map.height >= map.stations[3].pos.y);
    }

    #[test]
    fn f_02_5_la_ruta_sigue_primeros_padres_y_descendientes() {
        let rows = merge_topology();
        let idx = index_by_hash(&rows);
        // Desde feature: sube hasta el merge que la integra y baja hasta base.
        let route = route_of(&rows, &idx, 2);
        assert_eq!(route, vec![true, false, true, true]);
        // Desde el merge: incluye las dos ramas que une.
        let route = route_of(&rows, &idx, 0);
        assert_eq!(route, vec![true, true, true, true]);
    }

    #[test]
    fn issue_338_la_ruta_con_indice_precalculado_coincide() {
        let rows = merge_topology();
        let idx = index_by_hash(&rows);
        let fp = first_parent_children(&rows, &idx);
        for start in 0..rows.len() {
            assert_eq!(
                route_with(&rows, &idx, &fp, start),
                route_of(&rows, &idx, start)
            );
        }
    }

    #[test]
    fn f_02_5_aislar_una_linea_recorre_sus_primeros_padres() {
        let rows = merge_topology();
        let idx = index_by_hash(&rows);
        assert_eq!(line_rows(&rows, &idx, 2), vec![false, false, true, true]);
        assert_eq!(line_rows(&rows, &idx, 0), vec![true, true, false, true]);
    }

    #[test]
    fn f_02_5_los_ancestros_incluyen_todos_los_padres() {
        let rows = merge_topology();
        let idx = index_by_hash(&rows);
        assert_eq!(ancestors(&rows, &idx, 0), vec![true, true, true, true]);
        assert_eq!(ancestors(&rows, &idx, 1), vec![false, true, false, true]);
    }

    #[test]
    fn f_02_5_vecinos_para_el_teclado() {
        let rows = merge_topology();
        let idx = index_by_hash(&rows);
        assert_eq!(first_parent(&rows, &idx, 0), Some(1));
        assert_eq!(first_parent(&rows, &idx, 3), None);
        assert_eq!(first_child(&rows, &idx, 1), Some(0));
        assert_eq!(first_child(&rows, &idx, 3), Some(1));
        assert_eq!(first_child(&rows, &idx, 0), None);
    }

    #[test]
    fn f_02_5_rango_visible_por_bloques() {
        // Bloques de CHUNK filas: mover un poco la cámara no cambia el rango.
        let a = visible_rows(100.0, 600.0, 1000);
        let b = visible_rows(110.0, 610.0, 1000);
        assert_eq!(a, b);
        assert_eq!(a.0, 0);
        assert!(a.1 > row_of_y(600.0));
        let (first, last) = visible_rows(1e9, 1e9 + 100.0, 50);
        assert!(first <= last && last <= 50);
    }

    #[test]
    fn f_02_5_iniciales_del_autor() {
        assert_eq!(initials("Ana Pruebas"), "AP");
        assert_eq!(initials("luis"), "L");
        assert_eq!(initials("  "), "?");
        assert_eq!(initials("élena de la docs"), "ÉD");
    }
}
