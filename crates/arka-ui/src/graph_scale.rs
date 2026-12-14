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

/// #381: ancho automático máximo de la columna del grafo; lo que sobra se desplaza.
pub const GRAPH_COLUMN_MAX: f64 = 200.0;

/// Ancho de la columna: el de los carriles hasta [`GRAPH_COLUMN_MAX`], más lo que el usuario
/// la haya ensanchado. Si desborda, nunca pasa del contenido.
pub fn column_width(content: f64, extra: u32) -> f64 {
    let extra = f64::from(extra);
    if content > GRAPH_COLUMN_MAX {
        (GRAPH_COLUMN_MAX + extra).min(content)
    } else {
        content + extra
    }
}

/// Desplazamiento horizontal máximo dentro de la columna.
pub fn max_pan(content: f64, width: f64) -> f64 {
    (content - width).max(0.0)
}

pub fn clamp_pan(pan: f64, content: f64, width: f64) -> f64 {
    pan.clamp(0.0, max_pan(content, width))
}

/// Desplazamiento mínimo para que el carril centrado en `x` quede a la vista.
pub fn pan_to_show(pan: f64, x: f64, content: f64, width: f64) -> f64 {
    let next = if x - PAD < pan {
        x - PAD
    } else if x + PAD > pan + width {
        x + PAD - width
    } else {
        pan
    };
    clamp_pan(next, content, width)
}

/// Cuánto desplaza un evento de rueda: el gesto horizontal o la rueda con Shift.
pub fn wheel_pan(dx: f64, dy: f64, shift: bool) -> Option<f64> {
    if dx.abs() > dy.abs() {
        Some(dx)
    } else if shift && dy != 0.0 {
        Some(dy)
    } else {
        None
    }
}

/// ¿El centro de un nodo cae dentro de la parte visible? (avatares HTML, que no recorta el SVG).
pub fn lane_in_view(x: f64, pan: f64, width: f64) -> bool {
    x >= pan && x <= pan + width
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

    #[test]
    fn i381_la_columna_no_pasa_del_maximo_por_muchos_carriles() {
        let content = lanes_width(32, 1.0);
        assert_eq!(column_width(content, 0), GRAPH_COLUMN_MAX);
        assert_eq!(column_width(lanes_width(3, 1.0), 0), 72.0);
    }

    #[test]
    fn i381_ensanchar_la_columna_muestra_mas_sin_pasar_del_contenido() {
        let content = lanes_width(32, 1.0);
        assert_eq!(column_width(content, 100), GRAPH_COLUMN_MAX + 100.0);
        assert_eq!(column_width(content, 600), content);
        // Sin desbordar, el extra sigue añadiendo aire como hasta ahora.
        assert_eq!(column_width(72.0, 40), 112.0);
    }

    #[test]
    fn i381_el_desplazamiento_queda_acotado_al_contenido() {
        assert_eq!(max_pan(536.0, 200.0), 336.0);
        assert_eq!(max_pan(72.0, 200.0), 0.0);
        assert_eq!(clamp_pan(-5.0, 536.0, 200.0), 0.0);
        assert_eq!(clamp_pan(999.0, 536.0, 200.0), 336.0);
    }

    #[test]
    fn i381_la_columna_sigue_al_carril_seleccionado() {
        // Ya visible: no se mueve.
        assert_eq!(pan_to_show(0.0, 44.0, 536.0, 200.0), 0.0);
        // A la derecha: lo justo para que entre con su margen.
        assert_eq!(pan_to_show(0.0, 300.0, 536.0, 200.0), 112.0);
        // A la izquierda.
        assert_eq!(pan_to_show(200.0, 44.0, 536.0, 200.0), 32.0);
    }

    #[test]
    fn i381_solo_el_gesto_horizontal_o_shift_desplaza_el_grafo() {
        assert_eq!(wheel_pan(30.0, 2.0, false), Some(30.0));
        assert_eq!(wheel_pan(0.0, 40.0, true), Some(40.0));
        assert_eq!(wheel_pan(0.0, 40.0, false), None);
        assert_eq!(wheel_pan(5.0, 40.0, false), None);
    }

    #[test]
    fn i381_el_avatar_fuera_de_la_columna_no_se_pinta() {
        assert!(lane_in_view(44.0, 0.0, 200.0));
        assert!(!lane_in_view(300.0, 0.0, 200.0));
        assert!(!lane_in_view(44.0, 100.0, 200.0));
    }
}
