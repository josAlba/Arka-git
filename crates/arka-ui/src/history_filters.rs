//! F-02.2 / #84: estado derivado de los filtros del Historial.
//!
//! Lógica pura (se prueba en nativo) para que el resumen compacto del panel cerrado
//! cuente exactamente los criterios que el backend convierte en chips.

use arka_contract::{HistoryFilterDto, MergesFilter};

use crate::i18n::{t, tf};

/// Número de criterios activos. Las ramas cuentan como un único criterio (AND).
pub fn active_filter_count(filter: &HistoryFilterDto) -> usize {
    usize::from(filter.text.is_some())
        + usize::from(filter.author.is_some())
        + usize::from(!filter.branches.is_empty())
        + usize::from(filter.since.is_some())
        + usize::from(filter.until.is_some())
        + usize::from(filter.path.is_some())
        + usize::from(filter.hash.is_some())
        + usize::from(filter.merges != MergesFilter::All)
}

/// Etiqueta del resumen: singular/plural explícito para lectores de pantalla.
pub fn active_filters_label(count: usize) -> String {
    match count {
        0 => t("history_filters.none"),
        1 => t("history_filters.one"),
        n => tf("history_filters.many", &[("n", n.to_string())]),
    }
}

/// Audit-P1: al recargar el Historial el esqueleto de carga solo se muestra si no hay nada que
/// enseñar todavía o si cambió el filtro (los datos serían de otra consulta). Una recarga por un
/// cambio del repositorio (`tick`) sustituye las filas sin desmontar el grafo.
pub fn reload_shows_skeleton(
    previous: Option<&HistoryFilterDto>,
    filter: &HistoryFilterDto,
    has_rows: bool,
) -> bool {
    !has_rows || previous != Some(filter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_p1_la_recarga_por_tick_no_muestra_el_esqueleto() {
        let all = HistoryFilterDto::default();
        let ana = HistoryFilterDto {
            author: Some("ana".into()),
            ..Default::default()
        };
        assert!(reload_shows_skeleton(None, &all, false), "primera carga");
        assert!(reload_shows_skeleton(None, &all, true), "sin filtro previo");
        assert!(!reload_shows_skeleton(Some(&all), &all, true), "tick");
        assert!(reload_shows_skeleton(Some(&all), &all, false), "vacío");
        assert!(reload_shows_skeleton(Some(&all), &ana, true), "otro filtro");
    }

    fn chip_count(filter: HistoryFilterDto) -> usize {
        active_filter_count(&filter)
    }

    #[test]
    fn f_02_2_sin_filtros_cuenta_cero() {
        assert_eq!(chip_count(HistoryFilterDto::default()), 0);
        assert_eq!(active_filters_label(0), "Sin filtros activos");
    }

    #[test]
    fn f_02_2_cuenta_cada_criterio_una_vez() {
        let filter = HistoryFilterDto {
            text: Some("fix".into()),
            author: Some("ana@x.com".into()),
            branches: vec!["main".into(), "develop".into()],
            since: Some("2026-05-01".into()),
            until: Some("2026-05-02".into()),
            path: Some("src/lib.rs".into()),
            hash: Some("abc1234".into()),
            merges: MergesFilter::Only,
        };
        assert_eq!(chip_count(filter), 8);
    }

    #[test]
    fn f_02_2_merges_solo_cuenta_si_filtra() {
        let all = HistoryFilterDto {
            merges: MergesFilter::All,
            ..Default::default()
        };
        let only = HistoryFilterDto {
            merges: MergesFilter::Only,
            ..Default::default()
        };
        let exclude = HistoryFilterDto {
            merges: MergesFilter::Exclude,
            ..Default::default()
        };
        assert_eq!(chip_count(all), 0);
        assert_eq!(chip_count(only), 1);
        assert_eq!(chip_count(exclude), 1);
    }

    #[test]
    fn f_02_2_etiqueta_singular_y_plural() {
        assert_eq!(active_filters_label(1), "1 filtro activo");
        assert_eq!(active_filters_label(2), "2 filtros activos");
        assert_eq!(active_filters_label(12), "12 filtros activos");
    }
}
