//! #230 / #256: lógica pura de la barra de pestañas del repositorio.
//!
//! La barra nunca parte ni corta una pestaña: muestra las que caben en el ancho disponible
//! y agrupa el resto en un menú «Más ▾», con la pestaña activa siempre a la vista. Aquí vive
//! lo que no necesita el DOM: navegación con flechas (patrones ARIA *tabs* y *menu*) y el
//! reparto entre pestañas visibles y desbordadas a partir de los anchos medidos.

/// Tolerancia (px) de redondeo entre anchos fraccionarios.
const EPSILON: f64 = 0.5;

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

/// Como [`key_target`], pero saltando las pestañas deshabilitadas (#288).
///
/// `ArrowRight`/`ArrowLeft` van a la siguiente/anterior habilitada (circulando);
/// `Home`/`End`, a la primera/última habilitada. `None` si no hay otra a la que ir.
pub fn enabled_key_target(key: &str, current: usize, enabled: &[bool]) -> Option<usize> {
    let len = enabled.len();
    if len == 0 {
        return None;
    }
    let current = current.min(len - 1);
    let target = match key {
        "ArrowRight" => (1..len).map(|d| (current + d) % len).find(|&i| enabled[i]),
        "ArrowLeft" => (1..len)
            .map(|d| (current + len - d) % len)
            .find(|&i| enabled[i]),
        "Home" => (0..len).find(|&i| enabled[i]),
        "End" => (0..len).rev().find(|&i| enabled[i]),
        _ => None,
    };
    target.filter(|&i| i != current)
}

/// Elemento destino para una tecla del patrón ARIA *menu* (vertical).
///
/// `ArrowDown`/`ArrowUp` circulan (sin foco previo van al primero o al último);
/// `Home`/`End` van a los extremos. Otras teclas devuelven `None`.
pub fn menu_key_target(key: &str, current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let current = current.map(|c| c.min(len - 1));
    match key {
        "ArrowDown" => Some(current.map_or(0, |c| (c + 1) % len)),
        "ArrowUp" => Some(current.map_or(len - 1, |c| (c + len - 1) % len)),
        "Home" => Some(0),
        "End" => Some(len - 1),
        _ => None,
    }
}

/// Reparto de las pestañas entre la barra y el menú «Más».
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TabFit {
    /// Índices visibles en la barra, en orden.
    pub visible: Vec<usize>,
    /// Índices que van al menú «Más», en orden.
    pub overflow: Vec<usize>,
}

impl TabFit {
    /// Todas a la vista (sin medir todavía o cuando caben).
    pub fn all(len: usize) -> Self {
        Self {
            visible: (0..len).collect(),
            overflow: Vec::new(),
        }
    }

    pub fn is_overflowed(&self, i: usize) -> bool {
        self.overflow.contains(&i)
    }
}

/// Ancho que ocupan las pestañas `indices` puestas en fila con `gap` entre ellas.
fn row_width(widths: &[f64], indices: &[usize], gap: f64) -> f64 {
    let sum: f64 = indices.iter().map(|&i| widths[i]).sum();
    sum + gap * indices.len().saturating_sub(1) as f64
}

/// Decide qué pestañas caben en la barra.
///
/// - `widths`: ancho de cada pestaña; `gap`: separación entre pestañas.
/// - `available`: ancho útil de la barra para pestañas y botón «Más».
/// - `more`: ancho del botón «Más» (con su separación), que solo se reserva si hace falta.
/// - `active`: pestaña activa, que siempre queda visible. Si no cabía, sustituye a las
///   últimas visibles hasta que entra.
/// - `primary`: solo las `primary` primeras pestañas (las principales) optan a la barra; el
///   resto va siempre al menú «Más» salvo la activa, que se añade tras las principales.
///
/// Las pestañas se muestran enteras o no se muestran: nunca se cortan.
pub fn fit_tabs(
    widths: &[f64],
    gap: f64,
    available: f64,
    more: f64,
    active: usize,
    primary: usize,
) -> TabFit {
    let len = widths.len();
    if len == 0 {
        return TabFit::default();
    }
    let all: Vec<usize> = (0..len).collect();
    if primary >= len && row_width(widths, &all, gap) <= available + EPSILON {
        return TabFit::all(len);
    }
    let active = active.min(len - 1);
    let budget = available - more;
    let fits = |indices: &[usize]| row_width(widths, indices, gap) <= budget + EPSILON;

    let mut visible: Vec<usize> = Vec::new();
    for i in 0..len.min(primary) {
        visible.push(i);
        if !fits(&visible) {
            visible.pop();
            break;
        }
    }
    if !visible.contains(&active) {
        // La activa ocupa el sitio de las últimas visibles hasta que cabe.
        loop {
            visible.push(active);
            if fits(&visible) || visible.len() == 1 {
                break;
            }
            visible.pop();
            visible.pop();
        }
    }
    let overflow = all.into_iter().filter(|i| !visible.contains(i)).collect();
    TabFit { visible, overflow }
}

/// #396: reparto de las pestañas de repositorio de la barra superior entre la barra y el
/// listado «›».
///
/// Como [`fit_tabs`] (todas optan a la barra), pero sin pestaña de repositorio activa
/// (`None`, p. ej. en Inicio) no se fuerza ninguna: entran las primeras que caben.
pub fn fit_repo_tabs(
    widths: &[f64],
    gap: f64,
    available: f64,
    more: f64,
    active: Option<usize>,
) -> TabFit {
    if let Some(active) = active {
        return fit_tabs(widths, gap, available, more, active, usize::MAX);
    }
    let len = widths.len();
    let all: Vec<usize> = (0..len).collect();
    if row_width(widths, &all, gap) <= available + EPSILON {
        return TabFit::all(len);
    }
    let budget = available - more;
    let mut visible: Vec<usize> = Vec::new();
    for i in 0..len {
        visible.push(i);
        if row_width(widths, &visible, gap) > budget + EPSILON {
            visible.pop();
            break;
        }
    }
    let overflow = all.into_iter().filter(|i| !visible.contains(i)).collect();
    TabFit { visible, overflow }
}

/// #375: como [`fit_tabs`], pero solo con las pestañas que se muestran (`shown`).
///
/// Las ocultas no van ni a la barra ni al menú «Herramientas», y no cuentan entre las
/// principales: si se oculta una principal, la barra simplemente tiene una menos. Los índices
/// devueltos son los de `widths`. Si la activa está oculta, no se fuerza a la vista.
pub fn fit_shown_tabs(
    widths: &[f64],
    shown: &[bool],
    gap: f64,
    available: f64,
    more: f64,
    active: usize,
    primary: usize,
) -> TabFit {
    let map: Vec<usize> = (0..widths.len())
        .filter(|&i| shown.get(i).copied().unwrap_or(true))
        .collect();
    let compact: Vec<f64> = map.iter().map(|&i| widths[i]).collect();
    let primary = map.iter().filter(|&&i| i < primary).count();
    let active = map.iter().position(|&i| i == active).unwrap_or(0);
    let fit = fit_tabs(&compact, gap, available, more, active, primary);
    TabFit {
        visible: fit.visible.into_iter().map(|i| map[i]).collect(),
        overflow: fit.overflow.into_iter().map(|i| map[i]).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i375_hidden_tabs_are_neither_in_the_bar_nor_in_the_menu() {
        let shown = [true, false, true, true, true, true];
        let fit = fit_shown_tabs(&[100.0; 6], &shown, 2.0, 2000.0, 80.0, 0, 3);
        // La principal oculta (1) no la sustituye una secundaria: la barra tiene una menos.
        assert_eq!(fit.visible, [0, 2]);
        assert_eq!(fit.overflow, [3, 4, 5]);
    }

    #[test]
    fn i375_all_shown_behaves_like_fit_tabs() {
        let shown = [true; 5];
        assert_eq!(
            fit_shown_tabs(&[100.0; 5], &shown, 2.0, 400.0, 80.0, 4, usize::MAX),
            fit_tabs(&[100.0; 5], 2.0, 400.0, 80.0, 4, usize::MAX)
        );
    }

    #[test]
    fn i375_a_hidden_active_tab_is_not_forced_into_view() {
        let shown = [true, true, false];
        let fit = fit_shown_tabs(&[100.0; 3], &shown, 2.0, 2000.0, 80.0, 2, 3);
        assert_eq!(fit.visible, [0, 1]);
        assert!(fit.overflow.is_empty());
    }

    #[test]
    fn f13_7_arrows_skip_disabled_tabs() {
        let enabled = [true, false, true, true];
        assert_eq!(enabled_key_target("ArrowRight", 0, &enabled), Some(2));
        assert_eq!(enabled_key_target("ArrowLeft", 2, &enabled), Some(0));
        assert_eq!(enabled_key_target("ArrowLeft", 0, &enabled), Some(3));
    }

    #[test]
    fn f13_7_home_and_end_land_on_enabled_tabs() {
        let enabled = [false, true, true, false];
        assert_eq!(enabled_key_target("Home", 2, &enabled), Some(1));
        assert_eq!(enabled_key_target("End", 1, &enabled), Some(2));
    }

    #[test]
    fn f13_7_no_target_when_nothing_else_is_enabled() {
        assert_eq!(enabled_key_target("ArrowRight", 0, &[true, false]), None);
        assert_eq!(enabled_key_target("ArrowRight", 0, &[]), None);
        assert_eq!(enabled_key_target("Enter", 0, &[true, true]), None);
    }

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
    fn menu_arrows_cycle_vertically() {
        assert_eq!(menu_key_target("ArrowDown", Some(0), 3), Some(1));
        assert_eq!(menu_key_target("ArrowDown", Some(2), 3), Some(0));
        assert_eq!(menu_key_target("ArrowUp", Some(0), 3), Some(2));
        assert_eq!(menu_key_target("ArrowUp", Some(2), 3), Some(1));
    }

    #[test]
    fn menu_without_focus_starts_at_the_matching_edge() {
        assert_eq!(menu_key_target("ArrowDown", None, 3), Some(0));
        assert_eq!(menu_key_target("ArrowUp", None, 3), Some(2));
    }

    #[test]
    fn menu_home_end_and_other_keys() {
        assert_eq!(menu_key_target("Home", Some(2), 4), Some(0));
        assert_eq!(menu_key_target("End", Some(0), 4), Some(3));
        assert_eq!(menu_key_target("ArrowRight", Some(0), 4), None);
        assert_eq!(menu_key_target("ArrowDown", None, 0), None);
    }

    #[test]
    fn f_256_everything_fits_without_the_more_button() {
        let fit = fit_tabs(&[100.0, 100.0, 100.0], 2.0, 304.0, 80.0, 0, usize::MAX);
        assert_eq!(fit, TabFit::all(3));
        // Medio píxel de redondeo no manda una pestaña al menú.
        assert_eq!(
            fit_tabs(&[100.0, 100.0], 2.0, 201.6, 80.0, 1, usize::MAX),
            TabFit::all(2)
        );
    }

    #[test]
    fn f_256_the_tabs_that_do_not_fit_go_to_the_menu() {
        // 5 × 100 + gaps no caben en 400; con «Más» (80) quedan 320 → 3 pestañas (304).
        let fit = fit_tabs(&[100.0; 5], 2.0, 400.0, 80.0, 0, usize::MAX);
        assert_eq!(fit.visible, [0, 1, 2]);
        assert_eq!(fit.overflow, [3, 4]);
    }

    #[test]
    fn f_256_no_tab_is_cut_in_half() {
        // Con 319 px tras reservar «Más», la tercera pestaña (hasta 304) cabe y la cuarta no.
        let widths = [100.0; 4];
        let fit = fit_tabs(&widths, 2.0, 399.0, 80.0, 0, usize::MAX);
        assert_eq!(fit.visible, [0, 1, 2]);
        assert_eq!(fit.overflow, [3]);
        let used = row_width(&widths, &fit.visible, 2.0) + 80.0;
        assert!(used <= 399.0);
    }

    #[test]
    fn f_256_an_overflowed_active_tab_replaces_the_last_visible() {
        let fit = fit_tabs(&[100.0; 5], 2.0, 400.0, 80.0, 4, usize::MAX);
        assert_eq!(fit.visible, [0, 1, 4]);
        assert_eq!(fit.overflow, [2, 3]);
    }

    #[test]
    fn f_256_a_wide_active_tab_displaces_as_many_tabs_as_needed() {
        // La activa (200) no cabe en el hueco de la última visible: salen dos.
        let widths = [100.0, 100.0, 100.0, 100.0, 200.0];
        let fit = fit_tabs(&widths, 2.0, 400.0, 80.0, 4, usize::MAX);
        assert_eq!(fit.visible, [0, 4]);
        assert_eq!(fit.overflow, [1, 2, 3]);
    }

    #[test]
    fn f_256_the_active_tab_stays_visible_even_without_room() {
        let fit = fit_tabs(&[100.0, 100.0, 300.0], 2.0, 200.0, 80.0, 2, usize::MAX);
        assert_eq!(fit.visible, [2]);
        assert_eq!(fit.overflow, [0, 1]);
    }

    #[test]
    fn f_256_a_visible_active_tab_keeps_the_natural_order() {
        let fit = fit_tabs(&[100.0; 5], 2.0, 400.0, 80.0, 1, usize::MAX);
        assert_eq!(fit.visible, [0, 1, 2]);
        assert!(fit.is_overflowed(4) && !fit.is_overflowed(1));
    }

    #[test]
    fn f_256_an_empty_bar_has_nothing_to_place() {
        assert_eq!(
            fit_tabs(&[], 2.0, 400.0, 80.0, 0, usize::MAX),
            TabFit::default()
        );
    }

    #[test]
    fn only_the_primary_tabs_go_to_the_bar_even_with_room() {
        // Sobra sitio para las 6, pero solo las 3 principales van a la barra.
        let fit = fit_tabs(&[100.0; 6], 2.0, 2000.0, 80.0, 0, 3);
        assert_eq!(fit.visible, [0, 1, 2]);
        assert_eq!(fit.overflow, [3, 4, 5]);
    }

    #[test]
    fn an_active_secondary_tab_is_shown_after_the_primaries() {
        let fit = fit_tabs(&[100.0; 6], 2.0, 2000.0, 80.0, 4, 3);
        assert_eq!(fit.visible, [0, 1, 2, 4]);
        assert_eq!(fit.overflow, [3, 5]);
    }

    #[test]
    fn primary_tabs_still_overflow_when_the_bar_is_narrow() {
        // 3 principales no caben en 250 − 80: solo entra una.
        let fit = fit_tabs(&[100.0; 6], 2.0, 250.0, 80.0, 0, 3);
        assert_eq!(fit.visible, [0]);
        assert_eq!(fit.overflow, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn with_every_tab_primary_and_room_there_is_no_menu() {
        assert_eq!(
            fit_tabs(&[100.0; 3], 2.0, 2000.0, 80.0, 0, 3),
            TabFit::all(3)
        );
    }

    #[test]
    fn f01_6_repo_tabs_that_fit_need_no_menu() {
        assert_eq!(
            fit_repo_tabs(&[100.0; 3], 4.0, 400.0, 40.0, Some(1)),
            TabFit::all(3)
        );
    }

    #[test]
    fn f01_6_without_an_active_repo_the_first_ones_stay_in_the_bar() {
        // En Inicio no hay pestaña de repositorio activa: entran las primeras que caben.
        let fit = fit_repo_tabs(&[100.0; 5], 4.0, 300.0, 40.0, None);
        assert_eq!(fit.visible, [0, 1]);
        assert_eq!(fit.overflow, [2, 3, 4]);
    }

    #[test]
    fn f01_6_without_room_and_without_active_everything_goes_to_the_list() {
        let fit = fit_repo_tabs(&[100.0; 2], 4.0, 90.0, 40.0, None);
        assert!(fit.visible.is_empty());
        assert_eq!(fit.overflow, [0, 1]);
    }

    #[test]
    fn f01_6_the_active_repo_tab_is_always_in_the_bar() {
        let fit = fit_repo_tabs(&[100.0; 5], 4.0, 300.0, 40.0, Some(4));
        assert_eq!(fit.visible, [0, 4]);
        assert_eq!(fit.overflow, [1, 2, 3]);
    }
}
