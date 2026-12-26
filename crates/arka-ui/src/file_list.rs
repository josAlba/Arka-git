//! F-04.1: listas de archivos de Cambios (lógica pura): cuántas filas se pintan y cómo se recorren
//! con el teclado.

/// Filas que se pintan de golpe y que añade cada «Mostrar más».
pub const FILE_PAGE: usize = 500;

/// `(filas que se pintan, filas ocultas)`. El archivo elegido (`selected`) siempre se pinta, aunque
/// caiga más allá del límite.
pub fn shown_files(total: usize, limit: usize, selected: Option<usize>) -> (usize, usize) {
    let needed = selected.map_or(0, |index| index + 1);
    let shown = limit.max(needed).min(total);
    (shown, total - shown)
}

/// Fila a la que lleva una tecla desde `current`; `None` si la tecla no mueve el foco.
pub fn next_row(key: &str, current: usize, shown: usize) -> Option<usize> {
    let last = shown.checked_sub(1)?;
    let target = match key {
        "ArrowDown" => (current + 1).min(last),
        "ArrowUp" => current.saturating_sub(1),
        "Home" => 0,
        "End" => last,
        _ => return None,
    };
    (target != current).then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_04_1_una_lista_enorme_se_pinta_por_tramos() {
        assert_eq!(shown_files(20, FILE_PAGE, None), (20, 0));
        assert_eq!(shown_files(1_200, FILE_PAGE, None), (500, 700));
        assert_eq!(shown_files(1_200, 3 * FILE_PAGE, None), (1_200, 0));
    }

    #[test]
    fn f_04_1_el_archivo_elegido_siempre_se_pinta() {
        assert_eq!(shown_files(1_200, FILE_PAGE, Some(800)), (801, 399));
        assert_eq!(shown_files(1_200, FILE_PAGE, Some(3)), (500, 700));
    }

    #[test]
    fn f_54_las_flechas_recorren_la_lista_sin_salirse() {
        assert_eq!(next_row("ArrowDown", 0, 3), Some(1));
        assert_eq!(next_row("ArrowDown", 2, 3), None);
        assert_eq!(next_row("ArrowUp", 0, 3), None);
        assert_eq!(next_row("End", 0, 3), Some(2));
        assert_eq!(next_row("Home", 2, 3), Some(0));
        assert_eq!(next_row("Enter", 1, 3), None);
        assert_eq!(next_row("ArrowDown", 0, 0), None);
    }
}
