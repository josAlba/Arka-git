//! F-02.3 (#428): reparto de la barra de cambios del detalle de commit.
//!
//! Lógica pura, sin DOM: 5 cuadros en total, verdes (líneas añadidas), rojos
//! (líneas eliminadas) y grises (el resto), como el resumen de un PR de GitHub.

/// Cuadros que tiene la barra decorativa.
pub const CHANGE_BAR_CELLS: usize = 5;

/// Color de un cuadro de la barra de cambios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeCell {
    Added,
    Removed,
    Neutral,
}

/// Reparto de la barra para `additions` líneas añadidas y `deletions` eliminadas.
///
/// Con `total = additions + deletions`:
/// - si `total > 5`, verdes = `floor(5 × additions / total)`, rojos = `floor(5 × deletions / total)`
///   y grises = `5 − verdes − rojos`;
/// - si `total ≤ 5`, un cuadro por línea cambiada y el resto grises.
///
/// El orden es siempre verdes, rojos y grises.
pub fn change_bar(additions: u32, deletions: u32) -> [ChangeCell; CHANGE_BAR_CELLS] {
    let added = u64::from(additions);
    let removed = u64::from(deletions);
    let total = added + removed;
    let (green, red) = if total > CHANGE_BAR_CELLS as u64 {
        let cells = CHANGE_BAR_CELLS as u64;
        ((cells * added) / total, (cells * removed) / total)
    } else {
        (added, removed)
    };
    let green = green as usize;
    let red = red as usize;
    std::array::from_fn(|index| {
        if index < green {
            ChangeCell::Added
        } else if index < green + red {
            ChangeCell::Removed
        } else {
            ChangeCell::Neutral
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{ChangeCell, change_bar};

    use ChangeCell::{Added as A, Neutral as N, Removed as R};

    #[test]
    fn issue_428_ejemplos_de_github() {
        assert_eq!(change_bar(3296, 361), [A, A, A, A, N]);
        assert_eq!(change_bar(28900, 13458), [A, A, A, R, N]);
        assert_eq!(change_bar(2, 1), [A, A, R, N, N]);
        assert_eq!(change_bar(0, 0), [N, N, N, N, N]);
    }

    #[test]
    fn issue_428_pequenos_van_linea_a_linea() {
        assert_eq!(change_bar(5, 0), [A, A, A, A, A]);
        assert_eq!(change_bar(0, 4), [R, R, R, R, N]);
        assert_eq!(change_bar(1, 4), [A, R, R, R, R]);
        assert_eq!(change_bar(3, 2), [A, A, A, R, R]);
    }

    #[test]
    fn issue_428_proporcion_mayor_que_cinco_redondea_a_la_baja() {
        // 1 + 5 = 6: verde floor(5/6)=0, rojo floor(25/6)=4, gris 1.
        assert_eq!(change_bar(1, 5), [R, R, R, R, N]);
        // 3 + 3 = 6: 2 verdes, 2 rojos, 1 gris.
        assert_eq!(change_bar(3, 3), [A, A, R, R, N]);
        // Solo añadidas: 5 verdes.
        assert_eq!(change_bar(10, 0), [A, A, A, A, A]);
        // Solo eliminadas: 5 rojos.
        assert_eq!(change_bar(0, 10), [R, R, R, R, R]);
    }

    #[test]
    fn issue_428_no_desborda_con_valores_grandes() {
        let max = u32::MAX;
        assert_eq!(change_bar(max, max), [A, A, R, R, N]);
        assert_eq!(change_bar(max, 0), [A, A, A, A, A]);
        assert_eq!(change_bar(0, max), [R, R, R, R, R]);
    }
}
