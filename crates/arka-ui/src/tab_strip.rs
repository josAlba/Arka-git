//! #230: lógica pura de la barra de pestañas desplazable del repositorio.
//!
//! La barra nunca parte una pestaña en dos líneas: si no caben todas, se desplaza en
//! horizontal con indicadores de borde y botones. Aquí vive lo que no necesita el DOM:
//! navegación con flechas (patrón ARIA *tabs*), qué bordes desbordan y cuánto desplazar
//! para que la pestaña activa quede siempre a la vista.

/// Margen (px) que se deja libre al revelar una pestaña: el ancho del botón de borde.
pub const EDGE_PAD: f64 = 32.0;

/// Tolerancia (px) de redondeo entre `scrollLeft` y los anchos fraccionarios.
const EPSILON: f64 = 1.0;

/// Índice de la pestaña destino para una tecla del patrón ARIA *tabs*.
///
/// `ArrowLeft`/`ArrowRight` circulan; `Home`/`End` van a los extremos. Cualquier otra
/// tecla (o una barra vacía) devuelve `None` y no se consume.
pub fn key_target(key: &str, current: usize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let current = current.min(len - 1);
    match key {
        "ArrowRight" => Some((current + 1) % len),
        "ArrowLeft" => Some((current + len - 1) % len),
        "Home" => Some(0),
        "End" => Some(len - 1),
        _ => None,
    }
}

/// Qué bordes tienen contenido oculto: `(izquierda, derecha)`.
pub fn overflow_edges(scroll_left: f64, client_width: f64, scroll_width: f64) -> (bool, bool) {
    let left = scroll_left > EPSILON;
    let right = scroll_left + client_width < scroll_width - EPSILON;
    (left, right)
}

/// Nuevo `scrollLeft` para que `[start, end)` (coordenadas del contenido) quede visible,
/// dejando `pad` a cada lado para no quedar bajo los botones de borde.
/// `None` si ya está a la vista y no hay que moverse.
pub fn reveal_offset(
    start: f64,
    end: f64,
    scroll_left: f64,
    client_width: f64,
    scroll_width: f64,
    pad: f64,
) -> Option<f64> {
    let max = (scroll_width - client_width).max(0.0);
    let target = if start - pad < scroll_left {
        start - pad
    } else if end + pad > scroll_left + client_width {
        end + pad - client_width
    } else {
        return None;
    };
    let target = target.clamp(0.0, max);
    ((target - scroll_left).abs() > EPSILON).then_some(target)
}

/// Desplazamiento de un clic en un botón de borde: casi una página, conservando contexto.
pub fn page_step(client_width: f64) -> f64 {
    (client_width * 0.75).max(80.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_cycle_through_the_tabs() {
        assert_eq!(key_target("ArrowRight", 0, 3), Some(1));
        assert_eq!(key_target("ArrowRight", 2, 3), Some(0));
        assert_eq!(key_target("ArrowLeft", 0, 3), Some(2));
        assert_eq!(key_target("ArrowLeft", 2, 3), Some(1));
    }

    #[test]
    fn home_and_end_jump_to_the_edges() {
        assert_eq!(key_target("Home", 2, 5), Some(0));
        assert_eq!(key_target("End", 0, 5), Some(4));
    }

    #[test]
    fn other_keys_and_empty_bars_are_ignored() {
        assert_eq!(key_target("Enter", 1, 3), None);
        assert_eq!(key_target("ArrowDown", 1, 3), None);
        assert_eq!(key_target("ArrowRight", 0, 0), None);
    }

    #[test]
    fn an_out_of_range_current_index_is_clamped() {
        assert_eq!(key_target("ArrowRight", 9, 3), Some(0));
    }

    #[test]
    fn no_overflow_when_everything_fits() {
        assert_eq!(overflow_edges(0.0, 800.0, 800.0), (false, false));
        // Anchos fraccionarios: medio píxel no cuenta como desborde.
        assert_eq!(overflow_edges(0.0, 799.6, 800.0), (false, false));
    }

    #[test]
    fn overflow_is_reported_per_edge() {
        assert_eq!(overflow_edges(0.0, 500.0, 900.0), (false, true));
        assert_eq!(overflow_edges(200.0, 500.0, 900.0), (true, true));
        assert_eq!(overflow_edges(400.0, 500.0, 900.0), (true, false));
    }

    #[test]
    fn a_visible_tab_does_not_move_the_bar() {
        assert_eq!(reveal_offset(100.0, 200.0, 0.0, 500.0, 900.0, 32.0), None);
    }

    #[test]
    fn a_tab_hidden_on_the_right_is_revealed_with_padding() {
        // Pestaña en [700, 800): el borde derecho + margen queda en el borde de la vista.
        assert_eq!(
            reveal_offset(700.0, 800.0, 0.0, 500.0, 1000.0, 32.0),
            Some(332.0)
        );
    }

    #[test]
    fn a_tab_hidden_on_the_left_is_revealed_with_padding() {
        assert_eq!(
            reveal_offset(100.0, 180.0, 300.0, 500.0, 1000.0, 32.0),
            Some(68.0)
        );
    }

    #[test]
    fn reveal_never_scrolls_past_the_content() {
        assert_eq!(
            reveal_offset(10.0, 80.0, 200.0, 500.0, 1000.0, 32.0),
            Some(0.0)
        );
        assert_eq!(
            reveal_offset(900.0, 1000.0, 0.0, 500.0, 1000.0, 32.0),
            Some(500.0)
        );
    }

    #[test]
    fn page_step_keeps_some_context() {
        assert_eq!(page_step(400.0), 300.0);
        assert_eq!(page_step(50.0), 80.0);
    }
}
