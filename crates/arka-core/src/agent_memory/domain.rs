//! Reglas puras de la vista de memoria de agentes.

use arka_contract::EngramObservationDto;

/// Observaciones que se piden si la consulta no indica límite.
pub const DEFAULT_LIMIT: u32 = 50;
/// Tope por consulta: la vista no pagina.
pub const MAX_LIMIT: u32 = 200;

/// Límite efectivo: 0 es «por defecto» y nunca se supera [`MAX_LIMIT`].
pub fn effective_limit(limit: u32) -> u32 {
    if limit == 0 {
        DEFAULT_LIMIT
    } else {
        limit.min(MAX_LIMIT)
    }
}

/// Búsqueda normalizada: `None` si solo hay espacios.
pub fn normalized_query(query: Option<&str>) -> Option<String> {
    query
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_string)
}

/// Más recientes primero; a igual fecha, el id mayor (el último guardado).
pub fn newest_first(list: &mut [EngramObservationDto]) {
    list.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.cmp(&a.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(id: i64, created_at: &str) -> EngramObservationDto {
        EngramObservationDto {
            id,
            created_at: created_at.into(),
            ..Default::default()
        }
    }

    #[test]
    fn f_44_limite_por_defecto_y_tope() {
        assert_eq!(effective_limit(0), DEFAULT_LIMIT);
        assert_eq!(effective_limit(5), 5);
        assert_eq!(effective_limit(10_000), MAX_LIMIT);
    }

    #[test]
    fn f_44_una_busqueda_en_blanco_es_ver_las_recientes() {
        assert_eq!(normalized_query(None), None);
        assert_eq!(normalized_query(Some("   ")), None);
        assert_eq!(normalized_query(Some(" flash ")).as_deref(), Some("flash"));
    }

    #[test]
    fn f_44_ordena_las_mas_recientes_primero() {
        let mut list = vec![
            obs(1, "2026-05-11 06:13:00"),
            obs(3, "2026-12-15 15:19:00"),
            obs(2, "2026-05-11 06:13:00"),
        ];
        newest_first(&mut list);
        let ids: Vec<_> = list.iter().map(|o| o.id).collect();
        assert_eq!(ids, [3, 2, 1]);
    }
}
