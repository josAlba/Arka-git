//! Mapa de actividad ("cuadraditos"). Trabaja con días `AAAA-MM-DD` ya en la zona horaria del usuario (F-03).

use std::collections::{BTreeMap, HashSet};

use arka_contract::{ActivityCellDto, BusiestDayDto, StreaksDto};
use chrono::{Datelike, Days, NaiveDate};

use crate::shared::{AppResult, fail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityCalendar {
    pub weeks: Vec<Vec<ActivityCellDto>>,
    pub total: u32,
    pub max: u32,
    pub busiest_day: Option<BusiestDayDto>,
    pub streaks: StreaksDto,
}

pub fn parse_day(day: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d").or_else(|_| {
        fail(
            "insights.invalid-date",
            format!("Fecha no válida: {day} (usa AAAA-MM-DD)"),
        )
    })
}

pub fn to_day(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Suma (o resta) días; satura en los extremos del calendario en vez de fallar.
pub fn add_days(d: NaiveDate, n: i64) -> NaiveDate {
    let days = Days::new(n.unsigned_abs());
    let shifted = if n >= 0 {
        d.checked_add_days(days)
    } else {
        d.checked_sub_days(days)
    };
    shifted.unwrap_or(if n >= 0 {
        NaiveDate::MAX
    } else {
        NaiveDate::MIN
    })
}

/// Nivel 0..4 proporcional al máximo (0 solo si no hay commits).
fn level(count: u32, max: u32) -> u8 {
    if count == 0 || max == 0 {
        return 0;
    }
    (4 * count).div_ceil(max).clamp(1, 4) as u8
}

pub fn build_activity_calendar(
    commit_days: &[&str],
    end: NaiveDate,
    weeks: u32,
) -> ActivityCalendar {
    let start = add_days(
        end,
        -i64::from(end.weekday().num_days_from_sunday()) - i64::from(weeks.saturating_sub(1)) * 7,
    );
    let (start_s, end_s) = (to_day(start), to_day(end));
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for d in commit_days
        .iter()
        .copied()
        .filter(|d| *d >= start_s.as_str() && *d <= end_s.as_str())
    {
        *counts.entry(d).or_default() += 1;
    }
    let max = counts.values().copied().max().unwrap_or(0);
    // BTreeMap recorre por fecha: ante empate gana el día más antiguo.
    let busiest_day = counts
        .iter()
        .fold(None::<(&str, u32)>, |best, (d, c)| match best {
            Some((_, bc)) if bc >= *c => best,
            _ => Some((d, *c)),
        })
        .map(|(date, count)| BusiestDayDto {
            date: date.to_string(),
            count,
        });

    let weeks = (0..weeks)
        .map(|w| {
            (0..7)
                .map(|d| {
                    let date = to_day(add_days(start, i64::from(w) * 7 + d));
                    let count = counts.get(date.as_str()).copied().unwrap_or(0);
                    let in_range = date <= end_s;
                    ActivityCellDto {
                        level: level(count, max),
                        count,
                        in_range,
                        date,
                    }
                })
                .collect()
        })
        .collect();

    let days: Vec<&str> = counts.keys().copied().collect();
    ActivityCalendar {
        weeks,
        total: counts.values().sum(),
        max,
        busiest_day,
        streaks: compute_streaks(&days, end),
    }
}

/// Racha actual (hoy o ayer cuentan como vigentes) y racha más larga. Ignora días mal formados.
pub fn compute_streaks(days: &[&str], today: NaiveDate) -> StreaksDto {
    let set: HashSet<NaiveDate> = days.iter().filter_map(|d| parse_day(d).ok()).collect();
    let run_from = |start: NaiveDate, step: i64| {
        let mut len = 0u32;
        let mut cursor = start;
        while set.contains(&cursor) {
            len += 1;
            cursor = add_days(cursor, step);
        }
        len
    };
    let longest = set
        .iter()
        .filter(|d| !set.contains(&add_days(**d, -1)))
        .map(|d| run_from(*d, 1))
        .max()
        .unwrap_or(0);
    let yesterday = add_days(today, -1);
    let current = if set.contains(&today) {
        run_from(today, -1)
    } else {
        run_from(yesterday, -1)
    };
    StreaksDto { current, longest }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end() -> NaiveDate {
        parse_day("2026-11-29").unwrap() // domingo
    }

    fn streaks(current: u32, longest: u32) -> StreaksDto {
        StreaksDto { current, longest }
    }

    #[test]
    fn f_03_1_genera_53_semanas_de_7_dias_terminando_en_la_semana_del_fin() {
        let cal = build_activity_calendar(&[], end(), 53);
        assert_eq!(cal.weeks.len(), 53);
        assert!(cal.weeks.iter().all(|w| w.len() == 7));
        let last = cal.weeks.last().unwrap();
        assert_eq!(last[0].date, "2026-11-29"); // las columnas empiezan en domingo
        assert!(last[0].in_range);
        assert!(!last[1].in_range); // días futuros fuera de rango
        assert_eq!(cal.busiest_day, None);
        assert_eq!((cal.total, cal.max), (0, 0));
    }

    #[test]
    fn f_03_1_un_fin_a_mitad_de_semana_alinea_la_columna_en_domingo() {
        let cal = build_activity_calendar(&[], parse_day("2026-11-25").unwrap(), 2);
        assert_eq!(cal.weeks[1][0].date, "2026-11-22");
        assert_eq!(cal.weeks[0][0].date, "2026-11-15");
    }

    #[test]
    fn f_03_1_calcula_niveles_0_a_4_respecto_al_maximo() {
        let mut days = vec!["2026-11-02"];
        days.extend(["2026-11-03"; 4]);
        days.extend(["2026-11-04"; 10]);
        let cal = build_activity_calendar(&days, end(), 5);
        let level = |d: &str| {
            cal.weeks
                .iter()
                .flatten()
                .find(|c| c.date == d)
                .unwrap()
                .level
        };
        assert_eq!(level("2026-11-01"), 0);
        assert_eq!(level("2026-11-02"), 1);
        assert_eq!(level("2026-11-03"), 2);
        assert_eq!(level("2026-11-04"), 4);
        assert_eq!((cal.total, cal.max), (15, 10));
    }

    #[test]
    fn f_03_1_ignora_commits_fuera_del_rango() {
        assert_eq!(
            build_activity_calendar(&["2020-01-01", "2026-11-28", "2026-12-01"], end(), 2).total,
            1
        );
    }

    #[test]
    fn f_03_2_calcula_racha_actual_y_mas_larga() {
        let t = end();
        assert_eq!(
            compute_streaks(
                &[
                    "2026-11-29",
                    "2026-11-28",
                    "2026-11-27",
                    "2026-11-20",
                    "2026-11-19"
                ],
                t
            ),
            streaks(3, 3)
        );
        assert_eq!(compute_streaks(&["2026-11-28"], t), streaks(1, 1)); // ayer cuenta
        assert_eq!(
            compute_streaks(&["2026-11-20", "2026-11-21", "2026-11-22", "2026-11-23"], t),
            streaks(0, 4)
        );
        assert_eq!(compute_streaks(&[], t), streaks(0, 0));
        assert_eq!(compute_streaks(&["basura", "2026-11-29"], t), streaks(1, 1));
    }

    #[test]
    fn f_03_2_cuenta_el_dia_mas_activo() {
        let cal = build_activity_calendar(
            &[
                "2026-11-04",
                "2026-11-03",
                "2026-11-03",
                "2026-11-04",
                "2026-11-05",
            ],
            end(),
            5,
        );
        assert_eq!(
            cal.busiest_day,
            Some(BusiestDayDto {
                date: "2026-11-03".into(),
                count: 2
            })
        );
    }

    #[test]
    fn utilidades_de_fecha() {
        assert_eq!(to_day(add_days(end(), 3)), "2026-12-02");
        assert_eq!(
            parse_day("29/11/2026").unwrap_err().code,
            "insights.invalid-date"
        );
    }
}
