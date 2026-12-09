//! #156 (F-05): un clic en una rama revela su tip en el grafo completo, sin filtrarlo.
//!
//! Como en GitKraken, el grafo no cambia: solo se selecciona el commit y se desplaza hasta él.
//! Sin DOM: aquí se decide si hay que quitar un filtro que lo esconda y si hay que cargar
//! más historial para encontrarlo; el grafo y la barra lateral solo aplican la decisión.

use arka_contract::HistoryFilterDto;

/// Tope de páginas extra que se cargan para encontrar el tip de una rama.
pub const REVEAL_MAX_PAGES: u32 = 25;

/// `true` si el filtro de ramas activo deja fuera a `branch` (y hay que quitarlo).
#[must_use]
pub fn filter_hides_branch(filter: &HistoryFilterDto, branch: &str) -> bool {
    !filter.branches.is_empty() && !filter.branches.iter().any(|b| b == branch)
}

/// Qué hacer mientras se busca el tip de la rama en el historial cargado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealStep {
    /// Encontrado, no hay más historial o se alcanzó el tope: se deja de buscar.
    Stop,
    /// Pedir la siguiente página.
    LoadMore,
}

/// Decide el siguiente paso tras cargar `pages` páginas extra.
#[must_use]
pub fn reveal_step(found: bool, has_more: bool, pages: u32) -> RevealStep {
    if found || !has_more || pages >= REVEAL_MAX_PAGES {
        RevealStep::Stop
    } else {
        RevealStep::LoadMore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(branches: &[&str]) -> HistoryFilterDto {
        HistoryFilterDto {
            branches: branches.iter().map(ToString::to_string).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn sin_filtro_de_ramas_no_hay_nada_que_quitar() {
        assert!(!filter_hides_branch(&filter(&[]), "main"));
    }

    #[test]
    fn un_filtro_que_incluye_la_rama_se_conserva() {
        assert!(!filter_hides_branch(
            &filter(&["main", "develop"]),
            "develop"
        ));
    }

    #[test]
    fn un_filtro_que_deja_fuera_la_rama_se_quita() {
        assert!(filter_hides_branch(&filter(&["main"]), "feature/arka-db"));
    }

    #[test]
    fn deja_de_buscar_al_encontrar_el_commit() {
        assert_eq!(reveal_step(true, true, 0), RevealStep::Stop);
    }

    #[test]
    fn carga_otra_pagina_si_no_esta_y_hay_mas_historial() {
        assert_eq!(reveal_step(false, true, 3), RevealStep::LoadMore);
    }

    #[test]
    fn deja_de_buscar_sin_mas_historial_o_en_el_tope() {
        assert_eq!(reveal_step(false, false, 0), RevealStep::Stop);
        assert_eq!(reveal_step(false, true, REVEAL_MAX_PAGES), RevealStep::Stop);
    }
}
