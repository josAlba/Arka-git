//! F-11 (#372): lógica pura de la vista «Historial del archivo».
//!
//! Escala temporal proporcional, agrupación de puntos muy próximos, selección sincronizada
//! entre línea de vida, lista y teclado, y etiqueta de la rama/ref leída. Sin Leptos ni DOM:
//! se prueba en nativo con `cargo test -p arka-ui`.

use arka_contract::FileHistoryEntryDto;

/// Ancho virtual de la línea de vida para agrupar puntos por proximidad visual.
pub const TIMELINE_WIDTH: f64 = 1000.0;
/// Distancia mínima (en px del ancho virtual) entre dos puntos para no agruparlos.
pub const TIMELINE_MIN_GAP: f64 = 54.0;

/// Un punto de la línea de vida: un commit o un grupo de commits muy próximos.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelinePoint {
    /// Posición proporcional 0..=1 entre el primer y el último commit (eje izquierda→derecha).
    pub ratio: f64,
    /// Commit que se selecciona al pulsar el punto (el más reciente del grupo).
    pub primary: usize,
    /// Índices (en la lista de commits, 0 = más reciente) que agrupa este punto.
    pub indices: Vec<usize>,
}

impl TimelinePoint {
    pub fn count(&self) -> usize {
        self.indices.len()
    }

    pub fn contains(&self, index: usize) -> bool {
        self.indices.contains(&index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisUnit {
    Month,
    Year,
}

/// Marca del eje temporal. Los años se distinguen de los meses para pintar sus etiquetas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisTick {
    pub ratio: f64,
    pub year: i32,
    pub month: u32,
    pub unit: AxisUnit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryKey {
    /// Commit anterior en el tiempo (índice + 1).
    Older,
    /// Commit posterior en el tiempo (índice - 1).
    Newer,
    First,
    Last,
    Close,
}

/// Días desde 1970-01-01 a partir de una fecha civil (algoritmo de Howard Hinnant).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Fecha civil (año, mes 1..=12, día) a partir de días desde 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn parse_u(part: &str) -> Option<i64> {
    (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        .then(|| part.parse().ok())
        .flatten()
}

/// ISO 8601 (`2020-12-15T10:00:00Z`, `+01:00`, `+0100`, con o sin fracción) a milisegundos UTC.
pub fn parse_iso_millis(iso: &str) -> Option<i64> {
    let s = iso.trim();
    if s.len() < 19 || !s.is_char_boundary(19) {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || !(bytes[10] == b'T' || bytes[10] == b' ') {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let year = parse_u(&s[0..4])?;
    let month = parse_u(&s[5..7])? as u32;
    let day = parse_u(&s[8..10])? as u32;
    let hour = parse_u(&s[11..13])?;
    let minute = parse_u(&s[14..16])?;
    let second = parse_u(&s[17..19])?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let mut rest = &s[19..];
    let mut millis = 0i64;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let frac = &after_dot[..digits.min(3)];
        let mut value = parse_u(frac)?;
        for _ in frac.len()..3 {
            value *= 10;
        }
        millis = value;
        rest = &after_dot[digits..];
    }
    let offset_secs = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let tz = &rest[1..];
            let (hh, mm) = if tz.len() == 5 && tz.as_bytes()[2] == b':' {
                (parse_u(&tz[0..2])?, parse_u(&tz[3..5])?)
            } else if tz.len() == 4 {
                (parse_u(&tz[0..2])?, parse_u(&tz[2..4])?)
            } else {
                return None;
            };
            if !(0..=23).contains(&hh) || !(0..=59).contains(&mm) {
                return None;
            }
            sign * (hh * 3600 + mm * 60)
        }
    };
    let days = days_from_civil(year, month, day);
    let local = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some((local - offset_secs) * 1000 + millis)
}

/// Primer y último instante (ms UTC) con fecha válida en el historial.
pub fn timeline_bounds(entries: &[FileHistoryEntryDto]) -> Option<(i64, i64)> {
    let mut bounds: Option<(i64, i64)> = None;
    for entry in entries {
        let Some(ms) = parse_iso_millis(&entry.date) else {
            continue;
        };
        bounds = Some(match bounds {
            Some((lo, hi)) => (lo.min(ms), hi.max(ms)),
            None => (ms, ms),
        });
    }
    bounds
}

/// Marcas de mes (y año) entre dos instantes, con posición proporcional.
pub fn axis_ticks(first_ms: i64, last_ms: i64) -> Vec<AxisTick> {
    if last_ms <= first_ms {
        return Vec::new();
    }
    let first_day = first_ms.div_euclid(86_400_000);
    let last_day = last_ms.div_euclid(86_400_000);
    let (mut year, mut month, _) = civil_from_days(first_day);
    let span = (last_ms - first_ms) as f64;
    let mut ticks = Vec::new();
    loop {
        let start = days_from_civil(year, month, 1) * 86_400_000;
        if start > last_ms {
            break;
        }
        if start >= first_ms {
            let unit = if month == 1 {
                AxisUnit::Year
            } else {
                AxisUnit::Month
            };
            ticks.push(AxisTick {
                ratio: ((start - first_ms) as f64 / span).clamp(0.0, 1.0),
                year: year as i32,
                month,
                unit,
            });
        }
        if month == 12 {
            year += 1;
            month = 1;
        } else {
            month += 1;
        }
        if start >= last_day * 86_400_000 && year > 999_999 {
            break;
        }
    }
    // Rangos enormes: solo años para no pintar miles de marcas mensuales.
    if ticks.len() > 240 {
        ticks.retain(|t| t.unit == AxisUnit::Year);
    }
    ticks
}

pub fn axis_ticks_for(entries: &[FileHistoryEntryDto]) -> Vec<AxisTick> {
    timeline_bounds(entries)
        .map(|(first, last)| axis_ticks(first, last))
        .unwrap_or_default()
}

/// Puntos de la línea de vida agrupando commits a menos de `min_gap` px (sobre `width`).
/// Se devuelven en orden cronológico (antiguo → reciente).
pub fn timeline_points(
    entries: &[FileHistoryEntryDto],
    width: f64,
    min_gap: f64,
) -> Vec<TimelinePoint> {
    if entries.is_empty() {
        return Vec::new();
    }
    let Some((first, last)) = timeline_bounds(entries) else {
        return entries
            .iter()
            .enumerate()
            .rev()
            .map(|(i, _)| TimelinePoint {
                ratio: 0.5,
                primary: i,
                indices: vec![i],
            })
            .collect();
    };
    let span = (last - first) as f64;
    let mut raw: Vec<(f64, usize)> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let ms = parse_iso_millis(&e.date).unwrap_or(first);
            let ratio = if span <= 0.0 {
                0.5
            } else {
                ((ms - first) as f64 / span).clamp(0.0, 1.0)
            };
            (ratio, i)
        })
        .collect();
    // Antiguo → reciente; a igual fecha, el índice mayor es más antiguo.
    raw.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.1.cmp(&a.1))
    });
    let width = if width.is_finite() && width > 0.0 {
        width
    } else {
        TIMELINE_WIDTH
    };
    let min_gap = if min_gap.is_finite() && min_gap >= 0.0 {
        min_gap
    } else {
        TIMELINE_MIN_GAP
    };
    let gap_ratio = min_gap / width;
    let mut clusters: Vec<Vec<(f64, usize)>> = Vec::new();
    for item in raw {
        let joins = clusters.last().is_some_and(|cluster| {
            let anchor = cluster.first().map_or(item.0, |c| c.0);
            item.0 - anchor < gap_ratio
        });
        if joins {
            if let Some(cluster) = clusters.last_mut() {
                cluster.push(item);
            }
        } else {
            clusters.push(vec![item]);
        }
    }
    clusters
        .into_iter()
        .map(|cluster| {
            let ratio = cluster.iter().map(|(r, _)| r).sum::<f64>() / cluster.len() as f64;
            let mut indices: Vec<usize> = cluster.iter().map(|(_, i)| *i).collect();
            indices.sort_unstable();
            let primary = indices.first().copied().unwrap_or(0);
            TimelinePoint {
                ratio,
                primary,
                indices,
            }
        })
        .collect()
}

pub fn selected_point(points: &[TimelinePoint], selected: Option<usize>) -> Option<usize> {
    let selected = selected?;
    points.iter().position(|p| p.contains(selected))
}

pub fn initial_selection(len: usize) -> Option<usize> {
    (len > 0).then_some(0)
}

pub fn step_selection(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let Some(current) = current else {
        return Some(0);
    };
    let current = current.min(len - 1);
    let next = if delta >= 0 {
        current.saturating_add(delta as usize).min(len - 1)
    } else {
        current.saturating_sub(delta.unsigned_abs())
    };
    Some(next)
}

pub fn history_key(key: &str) -> Option<HistoryKey> {
    match key {
        "ArrowLeft" | "[" => Some(HistoryKey::Older),
        "ArrowRight" | "]" => Some(HistoryKey::Newer),
        "Home" => Some(HistoryKey::First),
        "End" => Some(HistoryKey::Last),
        "Escape" => Some(HistoryKey::Close),
        _ => None,
    }
}

pub fn should_load_more(selected: Option<usize>, loaded: usize, has_more: bool) -> bool {
    has_more && loaded > 0 && selected.is_some_and(|i| i + 1 >= loaded)
}

pub fn history_reference_label(
    branch: Option<&str>,
    _detached: bool,
    head: Option<&str>,
) -> String {
    if let Some(branch) = branch.map(str::trim).filter(|b| !b.is_empty()) {
        return branch.to_string();
    }
    match head.map(str::trim).filter(|h| !h.is_empty()) {
        Some(head) => head.chars().take(7).collect(),
        None => "HEAD".to_string(),
    }
}

pub fn row_path_label<'a>(entry: &'a FileHistoryEntryDto, current: &str) -> Option<&'a str> {
    (!entry.path.is_empty() && entry.path != current).then_some(entry.path.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(
        hash: &str,
        date: &str,
        status: &str,
        path: &str,
        previous_path: Option<&str>,
    ) -> FileHistoryEntryDto {
        FileHistoryEntryDto {
            hash: hash.into(),
            short_hash: hash.chars().take(7).collect(),
            summary: format!("msg {hash}"),
            author_name: "Ana".into(),
            author_email: "ana@x.com".into(),
            date: date.into(),
            status: status.into(),
            path: path.into(),
            previous_path: previous_path.map(str::to_string),
        }
    }

    #[test]
    fn agrupa_avatares_al_estrechar_sin_perder_el_commit_activo() {
        let rows = vec![
            entry("c3", "2024-01-01T00:00:00Z", "M", "a", None),
            entry("c2", "2023-12-01T00:00:00Z", "M", "a", None),
            entry("c1", "2023-01-01T00:00:00Z", "A", "a", None),
        ];
        let narrow = timeline_points(&rows, 320.0, TIMELINE_MIN_GAP);
        assert_eq!(narrow.len(), 2);
        assert_eq!(selected_point(&narrow, Some(1)), Some(1));
        assert_eq!(timeline_points(&rows, 900.0, TIMELINE_MIN_GAP).len(), 3);
    }

    #[test]
    fn s10_parsea_iso_con_z_y_con_huso() {
        let z = parse_iso_millis("2020-12-15T10:00:00Z").expect("z");
        let offset = parse_iso_millis("2020-12-15T11:00:00+01:00").expect("offset");
        assert_eq!(z, offset);
        assert!(parse_iso_millis("no-es-fecha").is_none());
        assert!(parse_iso_millis("").is_none());
    }

    #[test]
    fn s10_la_linea_de_vida_es_proporcional_y_ordenada() {
        let rows = vec![
            entry("c3", "2023-01-01T00:00:00Z", "M", "a.rs", None),
            entry("c2", "2020-12-15T12:00:00Z", "M", "a.rs", None),
            entry("c1", "2018-01-01T00:00:00Z", "A", "a.rs", None),
        ];
        let points = timeline_points(&rows, TIMELINE_WIDTH, TIMELINE_MIN_GAP);
        assert_eq!(points.len(), 3);
        // De más antiguo a más reciente: izquierda → derecha.
        assert_eq!(
            points.iter().map(|p| p.primary).collect::<Vec<_>>(),
            vec![2, 1, 0]
        );
        assert!(points[0].ratio.abs() < 1e-9);
        assert!((points[2].ratio - 1.0).abs() < 1e-9);
        assert!(points[0].ratio < points[1].ratio && points[1].ratio < points[2].ratio);
        assert!(points.iter().all(|p| p.count() == 1));
    }

    #[test]
    fn s10_los_commits_muy_proximos_se_agrupan_con_contador() {
        let rows = vec![
            entry("c4", "2023-01-02T00:00:00Z", "M", "a.rs", None),
            entry("c3", "2023-01-01T00:00:00Z", "M", "a.rs", None),
            entry("c2", "2020-12-15T12:00:00Z", "M", "a.rs", None),
            entry("c1", "2018-01-01T00:00:00Z", "A", "a.rs", None),
        ];
        let points = timeline_points(&rows, TIMELINE_WIDTH, TIMELINE_MIN_GAP);
        assert_eq!(points.len(), 3);
        let grouped = points.last().expect("punto reciente");
        assert_eq!(grouped.count(), 2);
        assert!(grouped.contains(0) && grouped.contains(1));
        assert_eq!(grouped.primary, 0);
        assert!((grouped.ratio - 1.0).abs() < 0.01);
        assert_eq!(selected_point(&points, Some(0)), Some(2));
        assert_eq!(selected_point(&points, Some(2)), Some(1));
        assert_eq!(selected_point(&points, None), None);
    }

    #[test]
    fn s10_el_eje_marca_meses_y_anos_con_ratios_proporcionales() {
        let rows = vec![
            entry("c2", "2023-01-01T00:00:00Z", "M", "a.rs", None),
            entry("c1", "2018-01-01T00:00:00Z", "A", "a.rs", None),
        ];
        let ticks = axis_ticks_for(&rows);
        assert!(!ticks.is_empty());
        assert!(ticks.windows(2).all(|w| w[0].ratio <= w[1].ratio));
        assert!(ticks.iter().all(|t| (0.0..=1.0).contains(&t.ratio)));
        let year_2019 = ticks
            .iter()
            .find(|t| t.year == 2019 && t.month == 1)
            .expect("enero 2019");
        assert_eq!(year_2019.unit, AxisUnit::Year);
        assert!((year_2019.ratio - 0.2).abs() < 0.01);
        let month_2020 = ticks
            .iter()
            .find(|t| t.year == 2020 && t.month == 3)
            .expect("marzo 2020");
        assert_eq!(month_2020.unit, AxisUnit::Month);
        assert_eq!(
            timeline_bounds(&rows),
            Some((
                parse_iso_millis("2018-01-01T00:00:00Z").unwrap(),
                parse_iso_millis("2023-01-01T00:00:00Z").unwrap()
            ))
        );
    }

    #[test]
    fn s10_la_seleccion_inicial_y_el_paso_no_dan_vuelta() {
        assert_eq!(initial_selection(0), None);
        assert_eq!(initial_selection(4), Some(0));
        assert_eq!(step_selection(None, 3, 1), Some(0));
        assert_eq!(step_selection(None, 3, -1), Some(0));
        assert_eq!(step_selection(Some(0), 3, 1), Some(1));
        assert_eq!(step_selection(Some(2), 3, 1), Some(2));
        assert_eq!(step_selection(Some(2), 3, -1), Some(1));
        assert_eq!(step_selection(Some(0), 3, -1), Some(0));
        assert_eq!(step_selection(Some(0), 0, 1), None);
    }

    #[test]
    fn s10_teclado_de_la_linea_de_vida() {
        assert_eq!(history_key("ArrowLeft"), Some(HistoryKey::Older));
        assert_eq!(history_key("["), Some(HistoryKey::Older));
        assert_eq!(history_key("ArrowRight"), Some(HistoryKey::Newer));
        assert_eq!(history_key("]"), Some(HistoryKey::Newer));
        assert_eq!(history_key("Home"), Some(HistoryKey::First));
        assert_eq!(history_key("End"), Some(HistoryKey::Last));
        assert_eq!(history_key("Escape"), Some(HistoryKey::Close));
        assert_eq!(history_key("a"), None);
    }

    #[test]
    fn s10_pide_mas_paginas_al_llegar_al_final() {
        assert!(should_load_more(Some(2), 3, true));
        assert!(!should_load_more(Some(1), 3, true));
        assert!(!should_load_more(Some(2), 3, false));
        assert!(!should_load_more(None, 3, true));
        assert!(!should_load_more(Some(2), 0, true));
    }

    #[test]
    fn s10_etiqueta_de_rama_o_ref_y_ruta_anterior() {
        assert_eq!(
            history_reference_label(Some("origin/next"), false, None),
            "origin/next"
        );
        assert_eq!(
            history_reference_label(None, true, Some("abcdef1234567890")),
            "abcdef1"
        );
        assert_eq!(history_reference_label(None, false, None), "HEAD");
        let old = entry(
            "c1",
            "2020-01-01T00:00:00Z",
            "R",
            "nuevo.rs",
            Some("viejo.rs"),
        );
        assert_eq!(row_path_label(&old, "nuevo.rs"), None);
        let before = entry("c0", "2019-01-01T00:00:00Z", "M", "viejo.rs", None);
        assert_eq!(row_path_label(&before, "nuevo.rs"), Some("viejo.rs"));
        assert_eq!(row_path_label(&before, "viejo.rs"), None);
    }
}
