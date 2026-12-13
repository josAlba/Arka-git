//! F-02 (#374): geometría de las aristas del grafo, compartida por el Historial y el grafo
//! inmersivo (modo Topológico).
//!
//! Cada cambio de carril es un **codo de radio fijo**: vertical → arco → tramo horizontal →
//! arco → vertical. El radio no depende de la distancia entre carriles (solo se reduce si
//! los carriles están tan cerca que dos arcos no caben), así que el ángulo es siempre el
//! mismo y no se forma el abanico de Bézier casi horizontales. Lógica pura: se prueba en
//! nativo y la UI solo pinta el `d`.

use std::fmt::Write as _;

use arka_contract::{EdgeKind, GraphEdgeDto};

use crate::graph_scale::{LANE, lane_x};

/// Dónde gira un codo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bend {
    /// Junto al punto de salida: el merge sale del nodo y baja por el carril destino.
    Start,
    /// Junto al punto de llegada: la rama baja por su carril y entra en el nodo padre.
    End,
}

/// Codo que corresponde a cada tipo de arista: los merges giran en la fila del commit de
/// merge y las bifurcaciones en la fila del padre, así la unión queda en la fila del nodo.
pub fn bend_for(kind: EdgeKind) -> Bend {
    match kind {
        EdgeKind::Merge => Bend::Start,
        EdgeKind::Fork | EdgeKind::Straight => Bend::End,
    }
}

/// Número con dos decimales como máximo y sin ceros sobrantes (`7.5`, `12`).
pub fn fmt_num(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r}")
    }
}

/// Radio del codo: medio carril, sin pasar de un cuarto del alto del tramo (así los dos
/// arcos caben en la media fila del nodo).
pub fn corner_radius(lane_gap: f64, dy: f64) -> f64 {
    (lane_gap / 2.0).min(dy.abs() / 4.0)
}

/// Trazado de `(x1, y1)` a `(x2, y2)` (hacia abajo) con codos de radio `r`.
pub fn elbow_path(x1: f64, y1: f64, x2: f64, y2: f64, r: f64, bend: Bend) -> String {
    let mut d = format!("M{} {}", fmt_num(x1), fmt_num(y1));
    let dx = x2 - x1;
    if dx.abs() < 1e-9 {
        let _ = write!(d, " L{} {}", fmt_num(x2), fmt_num(y2));
        return d;
    }
    let dir = dx.signum();
    // Si los carriles están muy cerca, el radio baja para que los dos arcos no se solapen.
    let r = r.min(dx.abs() / 2.0).min((y2 - y1).abs() / 2.0).max(0.0);
    let yh = match bend {
        Bend::Start => y1 + r,
        Bend::End => y2 - r,
    };
    if yh - r > y1 + 1e-9 {
        let _ = write!(d, " V{}", fmt_num(yh - r));
    }
    // Hacia la derecha, el primer arco gira en sentido antihorario (sweep 0) y el segundo
    // en horario; hacia la izquierda, al revés.
    let (first, second) = if dir > 0.0 { (0, 1) } else { (1, 0) };
    if r > 0.0 {
        write_arc(&mut d, r, first, x1 + dir * r, yh);
    } else {
        let _ = write!(d, " V{}", fmt_num(yh));
    }
    if dx.abs() > 2.0 * r + 1e-9 {
        let _ = write!(d, " H{}", fmt_num(x2 - dir * r));
    }
    if r > 0.0 {
        write_arc(&mut d, r, second, x2, yh + r);
    }
    if y2 > yh + r + 1e-9 {
        let _ = write!(d, " V{}", fmt_num(y2));
    }
    d
}

/// Trazado de una arista del Historial entre la fila `y1` y la siguiente `y2`, a escala `s`.
pub fn edge_path(e: &GraphEdgeDto, y1: f64, y2: f64, s: f64) -> String {
    elbow_path(
        lane_x(e.from, s),
        y1,
        lane_x(e.to, s),
        y2,
        corner_radius(LANE * s, y2 - y1),
        bend_for(e.kind),
    )
}

/// Los commits de merge (dos o más padres) se pintan huecos (anillo); el resto, macizos.
pub fn is_ring_node(parents: usize) -> bool {
    parents > 1
}

fn write_arc(d: &mut String, r: f64, sweep: u8, x: f64, y: f64) {
    let _ = write!(
        d,
        " A{} {} 0 0 {sweep} {} {}",
        fmt_num(r),
        fmt_num(r),
        fmt_num(x),
        fmt_num(y)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f64 = 30.0;

    fn e(from: u32, to: u32, kind: EdgeKind) -> GraphEdgeDto {
        GraphEdgeDto { from, to, kind }
    }

    #[test]
    fn i374_un_carril_recto_es_una_linea_vertical() {
        assert_eq!(
            edge_path(&e(0, 0, EdgeKind::Straight), 15.0, 45.0, 1.0),
            "M12 15 L12 45"
        );
    }

    #[test]
    fn i374_merge_a_carril_adyacente_gira_en_la_fila_del_merge() {
        assert_eq!(
            edge_path(&e(0, 1, EdgeKind::Merge), 15.0, 45.0, 1.0),
            "M12 15 A7.5 7.5 0 0 0 19.5 22.5 H20.5 A7.5 7.5 0 0 1 28 30 V45"
        );
    }

    #[test]
    fn i374_rama_lejana_baja_y_gira_en_la_fila_del_padre_con_el_mismo_radio() {
        // Escenario de la issue: unión a 4 carriles de distancia → dos arcos y un tramo
        // horizontal en la fila del nodo, sin diagonal.
        assert_eq!(
            edge_path(&e(4, 0, EdgeKind::Fork), 15.0, 45.0, 1.0),
            "M76 15 V30 A7.5 7.5 0 0 1 68.5 37.5 H19.5 A7.5 7.5 0 0 0 12 45"
        );
    }

    #[test]
    fn i374_el_radio_no_depende_de_la_distancia_entre_carriles() {
        let arcs = |to: u32| {
            edge_path(&e(0, to, EdgeKind::Merge), 15.0, 45.0, 1.0)
                .matches("A7.5 7.5")
                .count()
        };
        for to in 1..10 {
            assert_eq!(arcs(to), 2, "carril {to}");
        }
    }

    #[test]
    fn i374_con_poca_distancia_el_radio_se_reduce_para_no_solaparse() {
        assert_eq!(
            elbow_path(0.0, 0.0, 6.0, 40.0, 7.5, Bend::Start),
            "M0 0 A3 3 0 0 0 3 3 A3 3 0 0 1 6 6 V40"
        );
    }

    #[test]
    fn i374_el_codo_escala_con_el_tamano_del_grafo() {
        // A 60 %: carriles a 9,6 px y radio 4,8 px (medio carril).
        assert_eq!(
            edge_path(&e(0, 1, EdgeKind::Merge), 15.0, 45.0, 0.6),
            "M7.2 15 A4.8 4.8 0 0 0 12 19.8 A4.8 4.8 0 0 1 16.8 24.6 V45"
        );
    }

    #[test]
    fn i374_hacia_la_izquierda_los_arcos_invierten_el_sentido() {
        assert_eq!(
            elbow_path(40.0, 0.0, 0.0, 30.0, 5.0, Bend::Start),
            "M40 0 A5 5 0 0 1 35 5 H5 A5 5 0 0 0 0 10 V30"
        );
    }

    #[test]
    fn i374_el_tramo_horizontal_queda_en_la_media_fila_del_nodo() {
        for percent in [60, 80, 100, 120, 140, 160] {
            let s = f64::from(percent) / 100.0;
            for to in 1..8 {
                let merge = edge_path(&e(0, to, EdgeKind::Merge), 15.0, 45.0, s);
                let fork = edge_path(&e(to, 0, EdgeKind::Fork), 15.0, 45.0, s);
                let h_y = |d: &str| -> f64 {
                    // y del final del primer arco = y del tramo horizontal.
                    let arc = d.split(" A").nth(1).unwrap();
                    arc.split(' ').nth(6).unwrap().parse().unwrap()
                };
                assert!(h_y(&merge) <= 15.0 + ROW / 2.0, "{merge}");
                assert!(h_y(&fork) >= 45.0 - ROW / 2.0, "{fork}");
            }
        }
    }

    #[test]
    fn i374_merges_giran_al_salir_y_ramas_al_llegar() {
        assert_eq!(bend_for(EdgeKind::Merge), Bend::Start);
        assert_eq!(bend_for(EdgeKind::Fork), Bend::End);
        assert_eq!(bend_for(EdgeKind::Straight), Bend::End);
    }

    #[test]
    fn i374_radio_medio_carril_acotado_por_la_fila() {
        assert_eq!(corner_radius(16.0, 30.0), 7.5);
        assert_eq!(corner_radius(9.6, 30.0), 4.8);
        assert_eq!(corner_radius(36.0, 52.0), 13.0);
    }

    #[test]
    fn i374_los_merges_son_anillos_y_los_commits_normales_macizos() {
        assert!(!is_ring_node(0));
        assert!(!is_ring_node(1));
        assert!(is_ring_node(2));
        assert!(is_ring_node(3));
    }
}
