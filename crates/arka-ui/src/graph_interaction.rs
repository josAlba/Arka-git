//! F-02.5 (#173): decisiones puras de interacción del grafo inmersivo.
//!
//! Dónde se coloca la tarjeta, qué etiqueta lleva cada estación según el zoom (LOD), a qué
//! estación lleva cada tecla y cómo se traduce el minimapa al mundo. Sin DOM: el componente
//! `GraphFocusModal` solo llama a estas funciones.

use std::collections::HashMap;

use arka_contract::{GraphLabelDensityDto, GraphRowDto};

use crate::graph_camera::{Point, Rect};
use crate::metro_map::{MetroMap, StationKind, first_child, first_parent};

/// Separación entre la estación y la tarjeta.
pub const CARD_GAP: f64 = 14.0;
/// Margen mínimo entre la tarjeta y el borde del viewport.
pub const EDGE: f64 = 8.0;

/// Lado en el que se abre la tarjeta respecto a la estación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardSide {
    Right,
    Left,
    Below,
}

impl CardSide {
    pub fn class(self) -> &'static str {
        match self {
            Self::Right => "side-right",
            Self::Left => "side-left",
            Self::Below => "side-below",
        }
    }
}

/// Esquina superior izquierda de la tarjeta (coordenadas del viewport) para que nunca
/// tape la estación: a la derecha si cabe, si no a la izquierda y, si tampoco, debajo.
pub fn place_card(
    anchor: Point,
    radius: f64,
    card: (f64, f64),
    viewport: (f64, f64),
) -> (Point, CardSide) {
    let (cw, ch) = card;
    let (vw, vh) = viewport;
    let top = (anchor.y - ch / 2.0).clamp(EDGE, (vh - ch - EDGE).max(EDGE));
    let right_x = anchor.x + radius + CARD_GAP;
    if right_x + cw + EDGE <= vw {
        return (Point::new(right_x, top), CardSide::Right);
    }
    let left_x = anchor.x - radius - CARD_GAP - cw;
    if left_x >= EDGE {
        return (Point::new(left_x, top), CardSide::Left);
    }
    let x = (anchor.x - cw / 2.0).clamp(EDGE, (vw - cw - EDGE).max(EDGE));
    let below = anchor.y + radius + CARD_GAP;
    let y = if below + ch + EDGE <= vh {
        below
    } else {
        (anchor.y - radius - CARD_GAP - ch).max(EDGE)
    };
    (Point::new(x, y), CardSide::Below)
}

/// Nivel de detalle según el zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lod {
    /// Solo líneas, estaciones y etiquetas de rama.
    Low,
    /// Avatares y mensajes cortos.
    Mid,
    /// Además autor y hash en la etiqueta.
    High,
}

impl Lod {
    pub fn for_zoom(k: f64) -> Self {
        if k < 0.45 {
            Self::Low
        } else if k < 1.6 {
            Self::Mid
        } else {
            Self::High
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Low => "lod-low",
            Self::Mid => "lod-mid",
            Self::High => "lod-high",
        }
    }
}

/// Mensaje corto para el canvas (sin cortar caracteres multibyte).
pub fn short_message(summary: &str, max: usize) -> String {
    let trimmed = summary.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max.saturating_sub(1)).collect();
    out = out.trim_end().to_string();
    out.push('…');
    out
}

/// Etiqueta junto a una estación: rama (terminal/transbordo) y mensaje corto. Nunca autor,
/// fecha ni hash salvo a zoom alto. `None` = sin etiqueta.
pub fn station_label(
    row: &GraphRowDto,
    kind: StationKind,
    branches: &[String],
    lod: Lod,
    density: GraphLabelDensityDto,
    selected: bool,
) -> Option<String> {
    let branch = (kind != StationKind::Stop)
        .then(|| branches.first().cloned())
        .flatten();
    if density == GraphLabelDensityDto::Hidden && !selected {
        return None;
    }
    if lod == Lod::Low && !selected {
        return branch;
    }
    let max = if density == GraphLabelDensityDto::Compact {
        32
    } else {
        64
    };
    let msg = short_message(&row.summary, max);
    let mut out = match branch {
        Some(b) => format!("{b} · {msg}"),
        None => msg,
    };
    if lod == Lod::High && density == GraphLabelDensityDto::Full {
        out = format!("{out} — {} · {}", row.author_name, row.short_hash);
    }
    Some(out)
}

/// Estación destino de una tecla de navegación. `None` = la tecla no navega o no hay destino.
pub fn nav_target(
    key: &str,
    shift: bool,
    current: Option<usize>,
    rows: &[GraphRowDto],
    idx: &HashMap<String, usize>,
    map: &MetroMap,
    route: &[bool],
) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let Some(cur) = current.filter(|&c| c < rows.len()) else {
        return matches!(
            key,
            "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" | "Home" | "End" | "Tab"
        )
        .then_some(0);
    };
    match key {
        "ArrowDown" => first_parent(rows, idx, cur),
        "ArrowUp" | "ArrowLeft" => first_child(rows, idx, cur),
        "ArrowRight" => rows[cur]
            .parents
            .get(1)
            .and_then(|p| idx.get(p).copied())
            .or_else(|| first_parent(rows, idx, cur)),
        "Home" => route.iter().position(|&on| on).or(Some(0)),
        "End" => route.iter().rposition(|&on| on).or(Some(rows.len() - 1)),
        "Tab" => next_line_tip(map, cur, shift),
        _ => None,
    }
}

/// Tip de la línea siguiente (o anterior con `back`) respecto a la estación actual.
pub fn next_line_tip(map: &MetroMap, current: usize, back: bool) -> Option<usize> {
    let mut tips: Vec<usize> = map.lines.iter().map(|l| l.tip).collect();
    tips.sort_unstable();
    tips.dedup();
    if tips.is_empty() {
        return None;
    }
    if back {
        tips.iter()
            .rev()
            .find(|&&t| t < current)
            .or_else(|| tips.last())
            .copied()
    } else {
        tips.iter()
            .find(|&&t| t > current)
            .or_else(|| tips.first())
            .copied()
    }
}

/// Tip de la línea a la que pertenece la fila `i`: sube por hijos de primer padre
/// mientras sigan en el mismo carril.
///
/// Una sola pasada hacia arriba (O(n)): los hijos siempre están encima, así que el
/// siguiente eslabón está por encima del actual. Antes se llamaba a `first_child` por
/// eslabón (O(n) cada uno) y un clic en una vía larga era O(n²).
pub fn line_tip_of(rows: &[GraphRowDto], idx: &HashMap<String, usize>, i: usize) -> usize {
    let _ = idx;
    let Some(mut cur) = (!rows.is_empty()).then(|| i.min(rows.len() - 1)) else {
        return 0;
    };
    for j in (0..cur).rev() {
        let r = &rows[j];
        if r.lane == rows[cur].lane && r.parents.first() == Some(&rows[cur].hash) {
            cur = j;
        }
    }
    cur
}

/// Punto del mundo bajo un punto del minimapa de tamaño `mini` que representa `world`.
pub fn minimap_to_world(p: Point, mini: (f64, f64), world: (f64, f64)) -> Point {
    let (mw, mh) = (mini.0.max(1.0), mini.1.max(1.0));
    Point::new(
        (p.x / mw).clamp(0.0, 1.0) * world.0,
        (p.y / mh).clamp(0.0, 1.0) * world.1,
    )
}

/// Rectángulo visible traducido a coordenadas del minimapa.
pub fn world_to_minimap(r: Rect, mini: (f64, f64), world: (f64, f64)) -> Rect {
    let sx = mini.0 / world.0.max(1.0);
    let sy = mini.1 / world.1.max(1.0);
    Rect::new(r.x * sx, r.y * sy, r.w * sx, r.h * sy)
}

/// ¿Hay que pedir otra página? Solo cuando lo pintado (`last`, exclusivo) se acerca a
/// menos de un bloque del final de lo cargado (`len`).
pub fn wants_more(last: usize, len: usize) -> bool {
    len > 0 && last + crate::metro_map::CHUNK >= len
}

/// Paso de muestreo para pintar como mucho `max` puntos de `n`.
pub fn sample_stride(n: usize, max: usize) -> usize {
    if max == 0 {
        n.max(1)
    } else {
        n.div_ceil(max).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metro_map::{MapStyle, build, index_by_hash, route_of};
    use arka_contract::{EdgeKind, GraphEdgeDto, RefKind, RefLabelDto};

    fn row(hash: &str, parents: &[&str], lane: u32, edges: Vec<GraphEdgeDto>) -> GraphRowDto {
        GraphRowDto {
            hash: hash.into(),
            short_hash: hash.chars().take(7).collect(),
            parents: parents.iter().map(|p| (*p).to_string()).collect(),
            summary: format!("commit {hash}"),
            author_name: "Ana Pruebas".into(),
            author_email: "ana@x.com".into(),
            date: "2026-01-01T00:00:00Z".into(),
            refs: Vec::new(),
            lane,
            color: lane,
            edges,
            width: 2,
            worktrees: Vec::new(),
            unpushed: false,
            remote_only: false,
        }
    }

    fn edge(from: u32, to: u32, kind: EdgeKind) -> GraphEdgeDto {
        GraphEdgeDto { from, to, kind }
    }

    /// m (merge de a y b) → a → base ; b → base.
    fn topology() -> Vec<GraphRowDto> {
        let mut m = row(
            "m",
            &["a", "b"],
            0,
            vec![edge(0, 0, EdgeKind::Straight), edge(0, 1, EdgeKind::Merge)],
        );
        m.refs.push(RefLabelDto {
            name: "main".into(),
            kind: RefKind::Local,
            is_current: true,
            location: None,
        });
        let a = row(
            "a",
            &["base"],
            0,
            vec![
                edge(0, 0, EdgeKind::Straight),
                edge(1, 1, EdgeKind::Straight),
            ],
        );
        let mut b = row(
            "b",
            &["base"],
            1,
            vec![edge(0, 0, EdgeKind::Straight), edge(1, 0, EdgeKind::Fork)],
        );
        b.refs.push(RefLabelDto {
            name: "feature".into(),
            kind: RefKind::Local,
            is_current: false,
            location: None,
        });
        let base = row("base", &[], 0, Vec::new());
        vec![m, a, b, base]
    }

    #[test]
    fn f_02_5_la_tarjeta_va_a_la_derecha_si_cabe() {
        let (p, side) = place_card(
            Point::new(100.0, 300.0),
            12.0,
            (300.0, 200.0),
            (1000.0, 800.0),
        );
        assert_eq!(side, CardSide::Right);
        assert!(p.x > 100.0 + 12.0);
        assert!((p.y - 200.0).abs() < 1e-9);
    }

    #[test]
    fn f_02_5_la_tarjeta_pasa_a_la_izquierda_y_nunca_tapa_la_estacion() {
        let (p, side) = place_card(
            Point::new(900.0, 300.0),
            12.0,
            (300.0, 200.0),
            (1000.0, 800.0),
        );
        assert_eq!(side, CardSide::Left);
        assert!(p.x + 300.0 <= 900.0 - 12.0);
    }

    #[test]
    fn f_02_5_la_tarjeta_va_debajo_en_pantallas_estrechas() {
        let (p, side) = place_card(
            Point::new(180.0, 100.0),
            12.0,
            (300.0, 200.0),
            (360.0, 800.0),
        );
        assert_eq!(side, CardSide::Below);
        assert!(p.y >= 100.0 + 12.0);
        assert!(p.x >= EDGE && p.x + 300.0 <= 360.0);
    }

    #[test]
    fn f_02_5_la_tarjeta_se_mantiene_dentro_en_vertical() {
        let (p, _) = place_card(
            Point::new(100.0, 790.0),
            12.0,
            (300.0, 200.0),
            (1000.0, 800.0),
        );
        assert!(p.y + 200.0 <= 800.0 - EDGE + 1e-9);
    }

    #[test]
    fn f_02_5_niveles_de_detalle_por_zoom() {
        assert_eq!(Lod::for_zoom(0.2), Lod::Low);
        assert_eq!(Lod::for_zoom(1.0), Lod::Mid);
        assert_eq!(Lod::for_zoom(3.0), Lod::High);
        assert!(Lod::Low < Lod::High);
    }

    #[test]
    fn f_02_5_mensaje_corto_respeta_multibyte() {
        assert_eq!(short_message("  hola  ", 10), "hola");
        assert_eq!(short_message("añadir ñandú", 7), "añadir…");
    }

    #[test]
    fn f_02_5_etiquetas_solo_lo_esencial() {
        let rows = topology();
        let m = build(&rows, MapStyle::Metro);
        let s = &m.stations[0];
        let full = station_label(
            &rows[0],
            s.kind,
            &s.branches,
            Lod::Mid,
            GraphLabelDensityDto::Full,
            false,
        )
        .unwrap();
        assert_eq!(full, "main · commit m");
        assert!(!full.contains("Ana"));
        // A zoom bajo solo queda la rama; una estación normal no lleva etiqueta.
        let low = station_label(
            &rows[0],
            s.kind,
            &s.branches,
            Lod::Low,
            GraphLabelDensityDto::Full,
            false,
        );
        assert_eq!(low.as_deref(), Some("main"));
        let stop = &m.stations[1];
        assert_eq!(
            station_label(
                &rows[1],
                stop.kind,
                &stop.branches,
                Lod::Low,
                GraphLabelDensityDto::Full,
                false
            ),
            None
        );
        // A zoom alto se añaden autor y hash.
        let high = station_label(
            &rows[1],
            stop.kind,
            &stop.branches,
            Lod::High,
            GraphLabelDensityDto::Full,
            false,
        )
        .unwrap();
        assert!(high.contains("Ana Pruebas") && high.contains(&rows[1].short_hash));
        // Ocultas: solo la seleccionada.
        assert_eq!(
            station_label(
                &rows[1],
                stop.kind,
                &stop.branches,
                Lod::Mid,
                GraphLabelDensityDto::Hidden,
                false
            ),
            None
        );
        assert!(
            station_label(
                &rows[1],
                stop.kind,
                &stop.branches,
                Lod::Mid,
                GraphLabelDensityDto::Hidden,
                true
            )
            .is_some()
        );
    }

    #[test]
    fn f_02_5_las_flechas_recorren_estaciones_conectadas() {
        let rows = topology();
        let idx = index_by_hash(&rows);
        let map = build(&rows, MapStyle::Metro);
        let route = route_of(&rows, &idx, 0);
        let nav = |k: &str, cur| nav_target(k, false, cur, &rows, &idx, &map, &route);
        assert_eq!(nav("ArrowDown", Some(0)), Some(1));
        assert_eq!(
            nav("ArrowRight", Some(0)),
            Some(2),
            "→ en un merge va a la rama integrada"
        );
        assert_eq!(nav("ArrowUp", Some(1)), Some(0));
        assert_eq!(nav("ArrowDown", Some(3)), None);
        assert_eq!(nav("ArrowDown", None), Some(0));
        assert_eq!(nav("End", Some(0)), Some(3));
        assert_eq!(nav("Home", Some(3)), Some(0));
        assert_eq!(nav("x", Some(0)), None);
    }

    #[test]
    fn f_02_5_clic_en_una_via_aisla_la_linea_de_su_tip() {
        let rows = topology();
        let idx = index_by_hash(&rows);
        assert_eq!(line_tip_of(&rows, &idx, 3), 0, "la base sube por main");
        assert_eq!(line_tip_of(&rows, &idx, 1), 0);
        assert_eq!(
            line_tip_of(&rows, &idx, 2),
            2,
            "feature acaba en su propio tip"
        );
    }

    #[test]
    fn f_02_5_solo_se_pide_pagina_cerca_del_final() {
        use crate::metro_map::CHUNK;
        assert!(!wants_more(0, 0), "sin filas no se pagina");
        assert!(!wants_more(3 * CHUNK, 400), "lejos del final");
        assert!(wants_more(400 - CHUNK, 400));
        assert!(wants_more(400, 400));
    }

    #[test]
    fn f_02_5_el_tip_de_una_linea_larga_se_encuentra_en_una_pasada() {
        // Cadena lineal de 5000 commits con una rama lateral en otro carril.
        let n = 5000;
        let mut rows: Vec<GraphRowDto> = (0..n)
            .map(|k| {
                let parent = format!("c{}", k + 1);
                row(&format!("c{k}"), &[parent.as_str()], 0, vec![])
            })
            .collect();
        rows.insert(10, row("side", &["c2000"], 1, vec![]));
        let idx = index_by_hash(&rows);
        assert_eq!(line_tip_of(&rows, &idx, n), 0);
        assert_eq!(
            line_tip_of(&rows, &idx, 10),
            10,
            "otro carril, su propio tip"
        );
        assert_eq!(line_tip_of(&[], &idx, 3), 0);
    }

    #[test]
    fn f_02_5_tab_cambia_de_linea_en_ciclo() {
        let rows = topology();
        let map = build(&rows, MapStyle::Metro);
        assert_eq!(next_line_tip(&map, 0, false), Some(2));
        assert_eq!(next_line_tip(&map, 2, false), Some(0));
        assert_eq!(next_line_tip(&map, 2, true), Some(0));
        assert_eq!(next_line_tip(&map, 0, true), Some(2));
    }

    #[test]
    fn f_02_5_minimapa_y_mundo_son_proporcionales() {
        let w = minimap_to_world(Point::new(50.0, 100.0), (100.0, 200.0), (1000.0, 4000.0));
        assert_eq!(w, Point::new(500.0, 2000.0));
        let r = world_to_minimap(
            Rect::new(0.0, 2000.0, 500.0, 400.0),
            (100.0, 200.0),
            (1000.0, 4000.0),
        );
        assert_eq!(r, Rect::new(0.0, 100.0, 50.0, 20.0));
        let out = minimap_to_world(Point::new(-5.0, 999.0), (100.0, 200.0), (1000.0, 4000.0));
        assert_eq!(out, Point::new(0.0, 4000.0));
    }

    #[test]
    fn f_02_5_muestreo_del_minimapa() {
        assert_eq!(sample_stride(50_000, 2000), 25);
        assert_eq!(sample_stride(10, 2000), 1);
        assert_eq!(sample_stride(0, 2000), 1);
    }
}
