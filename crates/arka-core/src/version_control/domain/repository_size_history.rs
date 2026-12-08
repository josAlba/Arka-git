//! Histórico diario del tamaño de cada repositorio (F-17.2 «Evolución del repositorio»).
//!
//! Reglas puras: como mucho una muestra por día y repositorio (la última medición del día
//! prevalece), orden cronológico y un tope de días retenidos para que el documento no crezca
//! sin límite.

use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};

/// Días de histórico que se conservan por repositorio.
pub const SIZE_HISTORY_RETENTION_DAYS: usize = 120;

/// Muestra de un día: tamaños en bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeSample {
    /// Día ISO (`2026-12-08`).
    pub day: String,
    pub total_bytes: u64,
    #[serde(default)]
    pub loose_bytes: u64,
    #[serde(default)]
    pub pack_bytes: u64,
}

/// Documento persistido `ruta del repo → muestras ordenadas por día`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RepositorySizeHistory {
    repos: BTreeMap<String, Vec<SizeSample>>,
}

fn parse_day(day: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()
}

impl RepositorySizeHistory {
    /// Registra la muestra del día: sustituye la de ese mismo día si ya existía.
    pub fn record(&mut self, repo: &str, sample: SizeSample) {
        if parse_day(&sample.day).is_none() {
            return;
        }
        let samples = self.repos.entry(repo.to_string()).or_default();
        match samples.iter_mut().find(|s| s.day == sample.day) {
            Some(existing) => *existing = sample,
            None => samples.push(sample),
        }
        // ISO ordena igual que cronológicamente.
        samples.sort_by(|a, b| a.day.cmp(&b.day));
        if samples.len() > SIZE_HISTORY_RETENTION_DAYS {
            let excess = samples.len() - SIZE_HISTORY_RETENTION_DAYS;
            samples.drain(..excess);
        }
    }

    /// Muestras de los últimos `days` días contando `today` (del más antiguo al más reciente).
    pub fn recent(&self, repo: &str, today: NaiveDate, days: u32) -> Vec<SizeSample> {
        if days == 0 {
            return Vec::new();
        }
        let from = today - Duration::days(i64::from(days) - 1);
        self.repos
            .get(repo)
            .map(|samples| {
                samples
                    .iter()
                    .filter(|s| parse_day(&s.day).is_some_and(|d| d >= from && d <= today))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(day: &str, total: u64) -> SizeSample {
        SizeSample {
            day: day.into(),
            total_bytes: total,
            loose_bytes: 0,
            pack_bytes: total,
        }
    }

    fn day(iso: &str) -> NaiveDate {
        parse_day(iso).unwrap()
    }

    #[test]
    fn f_17_2_una_muestra_por_dia_y_la_ultima_prevalece() {
        let mut h = RepositorySizeHistory::default();
        h.record("/r", sample("2026-12-08", 100));
        h.record("/r", sample("2026-12-08", 120));
        h.record("/r", sample("2026-12-07", 90));
        let got = h.recent("/r", day("2026-12-08"), 7);
        assert_eq!(
            got,
            vec![sample("2026-12-07", 90), sample("2026-12-08", 120)]
        );
    }

    #[test]
    fn f_17_2_recent_filtra_la_ventana_y_separa_repos() {
        let mut h = RepositorySizeHistory::default();
        for (d, v) in [("2026-11-30", 1), ("2026-12-01", 2), ("2026-12-02", 3)] {
            h.record("/a", sample(d, v));
        }
        h.record("/b", sample("2026-12-02", 9));
        let got = h.recent("/a", day("2026-12-07"), 7);
        assert_eq!(got.len(), 2, "el 30/11 queda fuera de los 7 días");
        assert_eq!(got[0].day, "2026-12-01");
        assert!(h.recent("/c", day("2026-12-07"), 7).is_empty());
        assert!(h.recent("/a", day("2026-12-07"), 0).is_empty());
        assert_eq!(h.recent("/b", day("2026-12-02"), 1).len(), 1);
    }

    #[test]
    fn f_17_2_ignora_dias_invalidos_y_recorta_la_retencion() {
        let mut h = RepositorySizeHistory::default();
        h.record("/r", sample("ayer", 1));
        assert!(h.recent("/r", day("2026-12-08"), 365).is_empty());
        let start = day("2026-01-01");
        for i in 0..(SIZE_HISTORY_RETENTION_DAYS as i64 + 5) {
            let d = (start + Duration::days(i)).format("%Y-%m-%d").to_string();
            h.record("/r", sample(&d, 1));
        }
        let all = h.recent("/r", day("2027-12-31"), 1000);
        assert_eq!(all.len(), SIZE_HISTORY_RETENTION_DAYS);
        assert_eq!(all[0].day, "2026-01-06");
    }

    #[test]
    fn f_17_2_el_documento_se_serializa_como_mapa() {
        let mut h = RepositorySizeHistory::default();
        h.record("/r", sample("2026-12-08", 5));
        let json = serde_json::to_string(&h).unwrap();
        assert!(
            json.starts_with(r#"{"/r":[{"day":"2026-12-08","totalBytes":5"#),
            "{json}"
        );
        let back: RepositorySizeHistory = serde_json::from_str(&json).unwrap();
        assert_eq!(back, h);
    }
}
