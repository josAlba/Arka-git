//! F-02.7: tamaño del grafo del Historial (ajuste «Tamaño del grafo» del menú Columnas).
//!
//! La altura de fila no cambia (la lista es virtual y la comparten las columnas); el tamaño
//! escala la separación entre carriles, los nodos, el anillo de selección y los avatares,
//! sin que un nodo se salga de su fila.

use arka_contract::{GRAPH_SCALE_MAX, GRAPH_SCALE_MIN, GRAPH_SCALE_STEP};

/// Separación base entre carriles (px a 100 %).
pub const LANE: f64 = 16.0;
/// Margen base a cada lado del grafo (px a 100 %).
pub const PAD: f64 = 12.0;

/// Factor (1.0 = 100 %) a partir del porcentaje guardado, acotado.
pub fn scale_factor(percent: u32) -> f64 {
    f64::from(percent.clamp(GRAPH_SCALE_MIN, GRAPH_SCALE_MAX)) / 100.0
}

/// Centro horizontal de un carril.
pub fn lane_x(lane: u32, scale: f64) -> f64 {
    (PAD + f64::from(lane) * LANE) * scale
}

/// Ancho que necesitan `lanes` carriles.
pub fn lanes_width(lanes: u32, scale: f64) -> f64 {
    (PAD * 2.0 + f64::from(lanes.max(1)) * LANE) * scale
}

/// Radio (u otra medida del nodo) escalado, sin pasar de la mitad de la fila menos 1 px.
pub fn node_size(base: f64, scale: f64, row: f64) -> f64 {
    (base * scale).min(row / 2.0 - 1.0)
}

/// Avatar del nodo escalado, en píxeles enteros y dentro de la fila.
pub fn avatar_size(base: u32, scale: f64, row: f64) -> u32 {
    let max = (row - 4.0).max(1.0);
    (f64::from(base) * scale).round().clamp(1.0, max) as u32
}

/// Siguiente tamaño al pulsar «−» (`grow = false`) o «+» (`grow = true`).
pub fn step(percent: u32, grow: bool) -> u32 {
    let next = if grow {
        percent.saturating_add(GRAPH_SCALE_STEP)
    } else {
        percent.saturating_sub(GRAPH_SCALE_STEP)
    };
    next.clamp(GRAPH_SCALE_MIN, GRAPH_SCALE_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_100_por_cien_la_geometria_es_la_de_siempre() {
        let s = scale_factor(100);
        assert_eq!(lane_x(0, s), 12.0);
        assert_eq!(lane_x(2, s), 44.0);
        assert_eq!(lanes_width(3, s), 72.0);
        assert_eq!(node_size(6.0, s, 30.0), 6.0);
        assert_eq!(avatar_size(14, s, 30.0), 14);
    }

    #[test]
    fn el_grafo_grande_separa_carriles_y_agranda_nodos() {
        let s = scale_factor(140);
        assert!((lane_x(2, s) - 61.6).abs() < 1e-9);
        assert!((node_size(6.0, s, 30.0) - 8.4).abs() < 1e-9);
        assert_eq!(avatar_size(14, s, 30.0), 20);
    }

    #[test]
    fn ningun_nodo_se_sale_de_la_fila() {
        let s = scale_factor(160);
        assert_eq!(node_size(9.5, s, 30.0), 14.0);
        assert_eq!(avatar_size(20, s, 30.0), 26);
    }

    #[test]
    fn el_porcentaje_se_acota_y_avanza_por_pasos() {
        assert_eq!(scale_factor(5), 0.6);
        assert_eq!(scale_factor(999), 1.6);
        assert_eq!(step(100, true), 120);
        assert_eq!(step(100, false), 80);
        assert_eq!(step(160, true), 160);
        assert_eq!(step(60, false), 60);
    }
}
