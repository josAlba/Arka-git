//! F-35: lógica pura del bisect guiado (progreso y etiquetas), con tests nativos.

use arka_contract::{BisectStateDto, BisectVerdictDto};

/// Decisiones que añade `git bisect start <malo> <bueno>` al registro (el malo y el bueno iniciales).
const START_ENTRIES: usize = 2;

/// Progreso del bisect: `(pasos hechos, pasos totales estimados, porcentaje 0–100)`.
pub fn progress(state: &BisectStateDto) -> (u32, u32, u32) {
    let done = state.log.len().saturating_sub(START_ENTRIES) as u32;
    let finished = state.first_bad.is_some() || !state.possible_first_bad.is_empty();
    let total = if finished { done } else { done + state.steps };
    let percent = (done * 100)
        .checked_div(total)
        .unwrap_or(if finished { 100 } else { 0 });
    (done, total, percent)
}

/// El bisect ha terminado (culpable encontrado o solo quedan saltados).
pub fn finished(state: &BisectStateDto) -> bool {
    state.first_bad.is_some() || !state.possible_first_bad.is_empty()
}

/// Clave i18n del veredicto.
pub fn verdict_key(verdict: BisectVerdictDto) -> &'static str {
    match verdict {
        BisectVerdictDto::Good => "bisect.verdict_good",
        BisectVerdictDto::Bad => "bisect.verdict_bad",
        BisectVerdictDto::Skip => "bisect.verdict_skip",
    }
}

/// Clase CSS del veredicto.
pub fn verdict_class(verdict: BisectVerdictDto) -> &'static str {
    match verdict {
        BisectVerdictDto::Good => "good",
        BisectVerdictDto::Bad => "bad",
        BisectVerdictDto::Skip => "skip",
    }
}

/// Hash corto (7) para mostrar.
pub fn short(hash: &str) -> String {
    hash.chars().take(7).collect()
}

#[cfg(test)]
mod tests {
    use arka_contract::{BisectCommitDto, BisectLogEntryDto};

    use super::*;

    fn entry(verdict: BisectVerdictDto) -> BisectLogEntryDto {
        BisectLogEntryDto {
            verdict,
            hash: "h".into(),
            summary: "s".into(),
        }
    }

    #[test]
    fn f_35_progreso_sin_contar_el_inicio() {
        let mut state = BisectStateDto {
            active: true,
            steps: 3,
            log: vec![entry(BisectVerdictDto::Bad), entry(BisectVerdictDto::Good)],
            ..Default::default()
        };
        assert_eq!(progress(&state), (0, 3, 0));
        state.log.push(entry(BisectVerdictDto::Skip));
        state.steps = 3;
        assert_eq!(progress(&state), (1, 4, 25));
    }

    #[test]
    fn f_35_progreso_completo_al_terminar() {
        let state = BisectStateDto {
            active: true,
            steps: 0,
            log: vec![
                entry(BisectVerdictDto::Bad),
                entry(BisectVerdictDto::Good),
                entry(BisectVerdictDto::Bad),
            ],
            first_bad: Some(BisectCommitDto {
                hash: "h".into(),
                short_hash: "h".into(),
                summary: "s".into(),
                author_name: "a".into(),
                date: "d".into(),
            }),
            ..Default::default()
        };
        assert!(finished(&state));
        assert_eq!(progress(&state), (1, 1, 100));
        let empty = BisectStateDto {
            possible_first_bad: vec!["x".into()],
            ..Default::default()
        };
        assert_eq!(progress(&empty), (0, 0, 100));
    }

    #[test]
    fn f_35_etiquetas_y_clases_de_veredicto() {
        assert_eq!(verdict_key(BisectVerdictDto::Good), "bisect.verdict_good");
        assert_eq!(verdict_class(BisectVerdictDto::Skip), "skip");
        assert_eq!(short("0123456789abcdef"), "0123456");
    }
}
