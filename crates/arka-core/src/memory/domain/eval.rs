//! F-21.23/F-21.32: banco de evaluación reproducible (modo seco y modo medido).

use arka_contract::{ContextEvalCaseDto, ContextEvalReportDto};

/// Umbral de éxito por defecto: −30 % de mediana de tokens.
pub const DEFAULT_THRESHOLD_PERCENT: f64 = 30.0;

/// Las 10 tareas publicadas, compartidas por #153 y #168 (mismo conjunto).
pub fn fixture_cases() -> Vec<ContextEvalCaseDto> {
    let raw = [
        (
            "E01",
            "implement",
            "Añadir un método al agregado de worktrees",
            "worktrees.rs",
        ),
        (
            "E02",
            "implement",
            "Exponer un mensaje CQRS nuevo",
            "contract",
        ),
        (
            "E03",
            "implement",
            "Añadir un adaptador SQLite por repositorio",
            "memory",
        ),
        (
            "E04",
            "review",
            "Revisar el compilador de contexto",
            "context.rs",
        ),
        (
            "E05",
            "review",
            "Revisar un cambio en la redacción de secretos",
            "redaction.rs",
        ),
        (
            "E06",
            "diagnose",
            "Diagnosticar por qué el índice está desfasado",
            "index",
        ),
        (
            "E07",
            "diagnose",
            "Localizar consumidores de un símbolo",
            "search",
        ),
        (
            "E08",
            "explain",
            "Explicar la decisión de un SQLite por repositorio",
            "adr",
        ),
        (
            "E09",
            "explain",
            "Explicar la evolución de un método renombrado",
            "evolution",
        ),
        (
            "E10",
            "diagnose",
            "Comprobar que MCP no expone otro repositorio",
            "mcp",
        ),
    ];
    raw.iter()
        .enumerate()
        .map(|(i, (id, kind, task, evidence))| {
            let baseline_tokens = 18_000 + (i as u64 * 1_750);
            let context_tokens = 4_500 + (i as u64 * 320);
            ContextEvalCaseDto {
                id: (*id).into(),
                kind: (*kind).into(),
                task: (*task).into(),
                expected_evidence: vec![(*evidence).into()],
                baseline_tokens,
                context_tokens,
                baseline_ms: 42_000 + i as u64 * 1_500,
                context_ms: 9_000 + i as u64 * 400,
                baseline_reads: 8 + i as u64 % 4,
                context_reads: 1 + i as u64 % 2,
                evidence_found: true,
            }
        })
        .collect()
}

fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[mid - 1] + values[mid]) / 2.0
    } else {
        values[mid]
    }
}

fn saving(baseline: u64, context: u64) -> f64 {
    if baseline == 0 {
        return 0.0;
    }
    (baseline as f64 - context as f64) / baseline as f64 * 100.0
}

/// Evalúa el banco; si el baseline no mejora, `passed = false` y CI debe fallar.
pub fn evaluate(cases: Vec<ContextEvalCaseDto>, mode: &str) -> ContextEvalReportDto {
    let tokens = cases
        .iter()
        .map(|c| saving(c.baseline_tokens, c.context_tokens))
        .collect();
    let times = cases
        .iter()
        .map(|c| saving(c.baseline_ms, c.context_ms))
        .collect();
    let reads = cases
        .iter()
        .map(|c| saving(c.baseline_reads, c.context_reads))
        .collect();
    let median_token_saving_percent = median(tokens);
    let median_time_saving_percent = median(times);
    let median_reads_saving_percent = median(reads);
    let evidence_preserved = cases.iter().all(|c| c.evidence_found);
    let passed = evidence_preserved
        && median_token_saving_percent >= DEFAULT_THRESHOLD_PERCENT
        && median_time_saving_percent > 0.0;
    ContextEvalReportDto {
        cases,
        median_token_saving_percent,
        median_time_saving_percent,
        median_reads_saving_percent,
        evidence_preserved,
        passed,
        threshold_percent: DEFAULT_THRESHOLD_PERCENT,
        mode: mode.into(),
    }
}

/// F-21.32: modo seco para CI, sin claves ni cliente real.
pub fn dry_run() -> ContextEvalReportDto {
    evaluate(fixture_cases(), "dry-run")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_21_32_banco_tiene_diez_tareas_y_pasa_el_umbral() {
        let report = dry_run();
        assert_eq!(report.cases.len(), 10);
        assert!(report.passed);
        assert!(report.median_token_saving_percent >= DEFAULT_THRESHOLD_PERCENT);
        assert!(report.evidence_preserved);
        assert_eq!(report.mode, "dry-run");
    }

    #[test]
    fn f_21_32_si_se_pierde_evidencia_el_job_falla() {
        let mut cases = fixture_cases();
        cases[0].evidence_found = false;
        let report = evaluate(cases, "dry-run");
        assert!(!report.passed);
        assert!(!report.evidence_preserved);
    }

    #[test]
    fn f_21_32_median_de_una_lista_par() {
        assert_eq!(median(vec![10.0, 20.0, 30.0, 40.0]), 25.0);
    }
}
