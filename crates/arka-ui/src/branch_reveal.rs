//! #156 (F-05): un clic en una rama revela su tip en el grafo completo, sin filtrarlo.
//!
//! Como en GitKraken, el grafo no cambia: solo se selecciona el commit y se desplaza hasta él.
//! Sin DOM: aquí se decide si hay que quitar un filtro que lo esconda, cuándo empezar a
//! buscarlo, si hay que cargar más historial y qué aviso dar si no aparece; el grafo y la
//! barra lateral solo aplican la decisión.

use arka_contract::{HistoryFilterDto, MergesFilter};

/// Tope de páginas extra que se cargan para encontrar el tip de una rama.
pub const REVEAL_MAX_PAGES: u32 = 25;

/// `true` si el filtro de ramas activo deja fuera a `branch` (y hay que quitarlo).
#[must_use]
pub fn filter_hides_branch(filter: &HistoryFilterDto, branch: &str) -> bool {
    !filter.branches.is_empty() && !filter.branches.iter().any(|b| b == branch)
}

/// `true` si hay una petición de revelar (`tick`) aún sin atender (`seen`).
///
/// El grafo puede montarse después del clic (clic en una rama desde otra vista): por eso el
/// último tick atendido vive en el store y no en el componente.
#[must_use]
pub fn should_arm_reveal(tick: u32, seen: u32) -> bool {
    tick > seen
}

/// `true` si, al montar el grafo, hay que volver al desplazamiento guardado (F-42.6).
///
/// El grafo se vuelve a montar al cambiar de vista o al recargar tras revelar una rama: si
/// el commit seleccionado (`selected_row`, índice de fila) no se vería con el desplazamiento
/// guardado, manda la selección y no se restaura (si no, pisaría el scroll al tip).
#[must_use]
pub fn restore_saved_scroll(
    saved_top: f64,
    selected_row: Option<usize>,
    row: f64,
    viewport: f64,
) -> bool {
    if saved_top <= 0.0 {
        return false;
    }
    let Some(idx) = selected_row else {
        return true;
    };
    let top = idx as f64 * row;
    top >= saved_top && top + row <= saved_top + viewport.max(row)
}

/// #332: `true` si el grafo debe desplazarse hasta la selección.
///
/// Solo cuando la selección cambia respecto a la última ya revelada (`revealed`) y su fila
/// está cargada (`found`). Anexar una página no cambia la selección, así que no mueve el
/// scroll aunque el usuario esté lejos de ella.
#[must_use]
pub fn should_reveal_selection(
    selected: Option<&str>,
    revealed: Option<&str>,
    found: bool,
) -> bool {
    selected.is_some_and(|hash| found && revealed != Some(hash))
}

/// Qué hacer mientras se busca el tip de la rama en el historial cargado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealStep {
    /// Hay una carga en curso: se espera a que termine para decidir.
    Wait,
    /// Encontrado, no hay más historial o se alcanzó el tope: se deja de buscar.
    Stop,
    /// Pedir la siguiente página.
    LoadMore,
}

/// Decide el siguiente paso tras cargar `pages` páginas extra.
#[must_use]
pub fn reveal_step(found: bool, busy: bool, has_more: bool, pages: u32) -> RevealStep {
    if busy {
        RevealStep::Wait
    } else if found || !has_more || pages >= REVEAL_MAX_PAGES {
        RevealStep::Stop
    } else {
        RevealStep::LoadMore
    }
}

/// ¿Se puede pedir la página siguiente? Nunca durante una recarga: la petición nueva invalidaría la
/// de la primera página y se añadirían filas del historial nuevo a las del viejo.
#[must_use]
pub fn can_load_more(has_more: bool, reloading: bool, loading_more: bool) -> bool {
    has_more && !reloading && !loading_more
}

/// `true` si, aparte del de ramas, hay algún filtro activo que pueda dejar fuera el tip.
#[must_use]
pub fn other_filters_active(filter: &HistoryFilterDto) -> bool {
    let set = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.trim().is_empty());
    set(&filter.text)
        || set(&filter.author)
        || set(&filter.since)
        || set(&filter.until)
        || set(&filter.path)
        || set(&filter.hash)
        || filter.merges != MergesFilter::All
}

/// Aviso cuando la búsqueda termina sin encontrar el tip de la rama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealMiss {
    /// Otros filtros activos (autor, texto, fechas, ruta, hash, merges) lo dejan fuera.
    Filtered,
    /// Sin otros filtros: no está en el historial cargado (tope de páginas alcanzado).
    NotFound,
}

/// Elige el aviso según los filtros activos.
#[must_use]
pub fn reveal_miss(filter: &HistoryFilterDto) -> RevealMiss {
    if other_filters_active(filter) {
        RevealMiss::Filtered
    } else {
        RevealMiss::NotFound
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
    fn f_02_llegar_al_final_durante_una_recarga_no_pide_otra_pagina() {
        assert!(!can_load_more(true, true, false));
        assert!(!can_load_more(true, false, true));
        assert!(!can_load_more(false, false, false));
        assert!(can_load_more(true, false, false));
    }

    #[test]
    fn f_05_sin_filtro_de_ramas_no_hay_nada_que_quitar() {
        assert!(!filter_hides_branch(&filter(&[]), "main"));
    }

    #[test]
    fn f_05_un_filtro_que_incluye_la_rama_se_conserva() {
        assert!(!filter_hides_branch(
            &filter(&["main", "develop"]),
            "develop"
        ));
    }

    #[test]
    fn f_05_un_filtro_que_deja_fuera_la_rama_se_quita() {
        assert!(filter_hides_branch(&filter(&["main"]), "feature/arka-db"));
    }

    #[test]
    fn f_05_el_grafo_montado_tras_el_clic_atiende_la_peticion_pendiente() {
        // Clic desde otra vista: el grafo se monta con el tick ya incrementado.
        assert!(should_arm_reveal(1, 0));
        assert!(should_arm_reveal(5, 4));
    }

    #[test]
    fn f_05_una_peticion_ya_atendida_no_vuelve_a_buscar_al_remontar() {
        assert!(!should_arm_reveal(3, 3));
        assert!(!should_arm_reveal(0, 0));
    }

    #[test]
    fn f_42_sin_seleccion_se_restaura_el_desplazamiento_guardado() {
        assert!(restore_saved_scroll(600.0, None, 30.0, 300.0));
    }

    #[test]
    fn f_42_sin_desplazamiento_guardado_no_hay_nada_que_restaurar() {
        assert!(!restore_saved_scroll(0.0, None, 30.0, 300.0));
        assert!(!restore_saved_scroll(0.0, Some(3), 30.0, 300.0));
    }

    #[test]
    fn f_42_se_restaura_si_la_seleccion_sigue_visible() {
        // Fila 25 (750 px) dentro de [600, 900].
        assert!(restore_saved_scroll(600.0, Some(25), 30.0, 300.0));
    }

    #[test]
    fn f_05_el_reveal_gana_al_desplazamiento_guardado_si_la_seleccion_quedaria_fuera() {
        // Tip revelado arriba (fila 2) con el scroll guardado mucho más abajo.
        assert!(!restore_saved_scroll(3000.0, Some(2), 30.0, 300.0));
        // Y por debajo del viewport guardado.
        assert!(!restore_saved_scroll(600.0, Some(40), 30.0, 300.0));
    }

    #[test]
    fn f_05_espera_mientras_carga_aunque_aun_no_haya_mas_historial() {
        // Al montar, `has_more` aún es `false` hasta que llega la primera página.
        assert_eq!(reveal_step(false, true, false, 0), RevealStep::Wait);
    }

    #[test]
    fn f_05_deja_de_buscar_al_encontrar_el_commit() {
        assert_eq!(reveal_step(true, false, true, 0), RevealStep::Stop);
    }

    #[test]
    fn f_05_carga_otra_pagina_si_no_esta_y_hay_mas_historial() {
        assert_eq!(reveal_step(false, false, true, 3), RevealStep::LoadMore);
    }

    #[test]
    fn f_05_deja_de_buscar_sin_mas_historial_o_en_el_tope() {
        assert_eq!(reveal_step(false, false, false, 0), RevealStep::Stop);
        assert_eq!(
            reveal_step(false, false, true, REVEAL_MAX_PAGES),
            RevealStep::Stop
        );
    }

    #[test]
    fn f_05_sin_otros_filtros_avisa_de_que_no_esta_en_el_historial_cargado() {
        assert_eq!(reveal_miss(&filter(&[])), RevealMiss::NotFound);
        // El filtro de ramas que se conserva incluye la rama: no la deja fuera.
        assert_eq!(reveal_miss(&filter(&["main"])), RevealMiss::NotFound);
        let blank = HistoryFilterDto {
            text: Some("  ".into()),
            ..Default::default()
        };
        assert_eq!(reveal_miss(&blank), RevealMiss::NotFound);
    }

    #[test]
    fn f_05_con_otros_filtros_activos_avisa_de_que_el_tip_queda_fuera() {
        let cases = [
            HistoryFilterDto {
                author: Some("ana".into()),
                ..Default::default()
            },
            HistoryFilterDto {
                text: Some("fix".into()),
                ..Default::default()
            },
            HistoryFilterDto {
                since: Some("2026-01-01".into()),
                ..Default::default()
            },
            HistoryFilterDto {
                until: Some("2026-01-01".into()),
                ..Default::default()
            },
            HistoryFilterDto {
                path: Some("src".into()),
                ..Default::default()
            },
            HistoryFilterDto {
                hash: Some("abc123".into()),
                ..Default::default()
            },
            HistoryFilterDto {
                merges: MergesFilter::Exclude,
                ..Default::default()
            },
        ];
        for f in cases {
            assert_eq!(reveal_miss(&f), RevealMiss::Filtered, "{f:?}");
        }
    }

    #[test]
    fn f_05_los_avisos_estan_traducidos() {
        use crate::i18n::{DICT, Entry};
        for key in ["graph.reveal_filtered", "graph.reveal_not_found"] {
            let entry: &Entry = DICT.iter().find(|e| e.key == key).expect(key);
            assert!(!entry.es.is_empty() && !entry.en.is_empty());
        }
    }

    #[test]
    fn f_02_1_anexar_una_pagina_no_vuelve_a_revelar_la_misma_seleccion() {
        // #332: la selección ya se reveló; llegan más filas y no se mueve el scroll.
        assert!(!should_reveal_selection(Some("a1"), Some("a1"), true));
    }

    #[test]
    fn f_02_1_una_seleccion_nueva_y_visible_en_las_filas_se_revela() {
        assert!(should_reveal_selection(Some("b2"), Some("a1"), true));
        assert!(should_reveal_selection(Some("b2"), None, true));
    }

    #[test]
    fn f_02_1_una_seleccion_aun_no_cargada_espera_a_su_pagina() {
        // #156: el tip de la rama llega en una página posterior; entonces sí se revela.
        assert!(!should_reveal_selection(Some("b2"), None, false));
        assert!(should_reveal_selection(Some("b2"), None, true));
    }

    #[test]
    fn f_02_1_sin_seleccion_no_hay_nada_que_revelar() {
        assert!(!should_reveal_selection(None, Some("a1"), true));
    }
}
