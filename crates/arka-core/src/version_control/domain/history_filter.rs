//! Value object `HistoryFilter` (F-02.2).

use arka_contract::{FilterChipDto, FilterKey, HistoryFilterDto, MergesFilter};

use crate::shared::{AppResult, fail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryFilter(HistoryFilterDto);

fn clean(s: &Option<String>) -> Option<String> {
    s.as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// `AAAA-MM-DD` (solo forma, como la validación original).
fn is_day(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

impl HistoryFilter {
    pub fn new(input: &HistoryFilterDto) -> AppResult<Self> {
        let props = HistoryFilterDto {
            text: clean(&input.text),
            author: clean(&input.author),
            branches: input
                .branches
                .iter()
                .map(|b| b.trim())
                .filter(|b| !b.is_empty())
                .map(str::to_string)
                .collect(),
            since: clean(&input.since),
            until: clean(&input.until),
            path: clean(&input.path),
            hash: clean(&input.hash),
            merges: input.merges,
        };
        for d in [&props.since, &props.until].into_iter().flatten() {
            if !is_day(d) {
                return fail(
                    "filter.invalid-date",
                    format!("Fecha no válida: {d} (usa AAAA-MM-DD)"),
                );
            }
        }
        if let (Some(s), Some(u)) = (&props.since, &props.until)
            && s > u
        {
            return fail(
                "filter.invalid-range",
                "La fecha \"desde\" no puede ser posterior a \"hasta\"",
            );
        }
        Ok(Self(props))
    }

    pub fn is_empty(&self) -> bool {
        self.0 == HistoryFilterDto::default()
    }

    pub fn value(&self) -> &HistoryFilterDto {
        &self.0
    }

    pub fn to_dto(&self) -> HistoryFilterDto {
        self.0.clone()
    }

    pub fn chips(&self) -> Vec<FilterChipDto> {
        let p = &self.0;
        let mut chips = Vec::new();
        let mut push = |key, label: String| chips.push(FilterChipDto { key, label });
        if let Some(t) = &p.text {
            push(FilterKey::Text, format!("Mensaje: {t}"));
        }
        if let Some(a) = &p.author {
            push(FilterKey::Author, format!("Autor: {a}"));
        }
        if !p.branches.is_empty() {
            push(
                FilterKey::Branches,
                format!("Rama: {}", p.branches.join(", ")),
            );
        }
        if let Some(s) = &p.since {
            push(FilterKey::Since, format!("Desde: {s}"));
        }
        if let Some(u) = &p.until {
            push(FilterKey::Until, format!("Hasta: {u}"));
        }
        if let Some(x) = &p.path {
            push(FilterKey::Path, format!("Ruta: {x}"));
        }
        if let Some(h) = &p.hash {
            push(FilterKey::Hash, format!("Hash: {h}"));
        }
        match p.merges {
            MergesFilter::Only => push(FilterKey::Merges, "Solo merges".into()),
            MergesFilter::Exclude => push(FilterKey::Merges, "Sin merges".into()),
            MergesFilter::All => {}
        }
        chips
    }

    /// Fija `since` y `until` a un día (clic en el heatmap, F-03).
    pub fn with_day(&self, day: &str) -> Self {
        Self(HistoryFilterDto {
            since: Some(day.to_string()),
            until: Some(day.to_string()),
            ..self.0.clone()
        })
    }

    /// Quita un criterio.
    pub fn without(&self, key: FilterKey) -> Self {
        let mut next = self.0.clone();
        match key {
            FilterKey::Text => next.text = None,
            FilterKey::Author => next.author = None,
            FilterKey::Branches => next.branches.clear(),
            FilterKey::Since => next.since = None,
            FilterKey::Until => next.until = None,
            FilterKey::Path => next.path = None,
            FilterKey::Hash => next.hash = None,
            FilterKey::Merges => next.merges = MergesFilter::All,
        }
        Self(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip(key: FilterKey, label: &str) -> FilterChipDto {
        FilterChipDto {
            key,
            label: label.into(),
        }
    }

    #[test]
    fn f_02_2_vacio_por_defecto() {
        assert!(
            HistoryFilter::new(&HistoryFilterDto::default())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn f_02_2_rechaza_since_posterior_a_until() {
        let dto = HistoryFilterDto {
            since: Some("2026-05-02".into()),
            until: Some("2026-05-01".into()),
            ..Default::default()
        };
        assert_eq!(
            HistoryFilter::new(&dto).unwrap_err().code,
            "filter.invalid-range"
        );
    }

    #[test]
    fn f_02_2_rechaza_fechas_mal_formadas() {
        let dto = HistoryFilterDto {
            since: Some("02/05/2026".into()),
            ..Default::default()
        };
        assert_eq!(
            HistoryFilter::new(&dto).unwrap_err().code,
            "filter.invalid-date"
        );
    }

    #[test]
    fn f_02_2_genera_chips_eliminables() {
        let dto = HistoryFilterDto {
            author: Some("ana@x.com".into()),
            text: Some("login".into()),
            branches: vec!["main".into()],
            merges: MergesFilter::Exclude,
            ..Default::default()
        };
        assert_eq!(
            HistoryFilter::new(&dto).unwrap().chips(),
            vec![
                chip(FilterKey::Text, "Mensaje: login"),
                chip(FilterKey::Author, "Autor: ana@x.com"),
                chip(FilterKey::Branches, "Rama: main"),
                chip(FilterKey::Merges, "Sin merges"),
            ]
        );
    }

    #[test]
    fn f_02_2_chips_de_todos_los_criterios() {
        let dto = HistoryFilterDto {
            branches: vec!["a".into(), "b".into()],
            since: Some("2026-01-01".into()),
            until: Some("2026-02-01".into()),
            path: Some("src".into()),
            hash: Some("abc".into()),
            merges: MergesFilter::Only,
            ..Default::default()
        };
        assert_eq!(
            HistoryFilter::new(&dto).unwrap().chips(),
            vec![
                chip(FilterKey::Branches, "Rama: a, b"),
                chip(FilterKey::Since, "Desde: 2026-01-01"),
                chip(FilterKey::Until, "Hasta: 2026-02-01"),
                chip(FilterKey::Path, "Ruta: src"),
                chip(FilterKey::Hash, "Hash: abc"),
                chip(FilterKey::Merges, "Solo merges"),
            ]
        );
    }

    #[test]
    fn f_03_with_day_fija_since_y_until_a_ese_dia() {
        let f = HistoryFilter::new(&HistoryFilterDto {
            author: Some("ana".into()),
            ..Default::default()
        })
        .unwrap();
        let d = f.with_day("2026-03-12").to_dto();
        assert_eq!(d.author.as_deref(), Some("ana"));
        assert_eq!(d.since.as_deref(), Some("2026-03-12"));
        assert_eq!(d.until.as_deref(), Some("2026-03-12"));
    }

    #[test]
    fn f_02_2_without_quita_un_criterio() {
        let f = HistoryFilter::new(&HistoryFilterDto {
            author: Some("ana".into()),
            text: Some("x".into()),
            branches: vec!["main".into()],
            merges: MergesFilter::Only,
            ..Default::default()
        })
        .unwrap();
        let sin_autor = f
            .without(FilterKey::Author)
            .without(FilterKey::Branches)
            .without(FilterKey::Merges);
        assert_eq!(
            sin_autor.to_dto(),
            HistoryFilterDto {
                text: Some("x".into()),
                ..Default::default()
            }
        );
        assert!(sin_autor.without(FilterKey::Text).is_empty());
    }

    #[test]
    fn f_02_2_ignora_strings_vacios() {
        let dto = HistoryFilterDto {
            author: Some("  ".into()),
            text: Some(String::new()),
            branches: vec![" ".into()],
            ..Default::default()
        };
        let f = HistoryFilter::new(&dto).unwrap();
        assert!(f.is_empty());
        assert_eq!(f.value(), &HistoryFilterDto::default());
    }
}
