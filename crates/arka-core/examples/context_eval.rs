//! F-21.32: banco de evaluación reproducible en modo seco (CI sin claves).

fn main() {
    let json = std::env::args().any(|a| a == "--json");
    let report = arka_core::memory::domain::eval::dry_run();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );
    } else {
        println!(
            "Contexto: {:.1}% menos tokens, {:.1}% menos tiempo, {:.1}% menos lecturas · evidencia preservada: {} · {}",
            report.median_token_saving_percent,
            report.median_time_saving_percent,
            report.median_reads_saving_percent,
            report.evidence_preserved,
            if report.passed { "PASA" } else { "FALLA" }
        );
        for case in &report.cases {
            println!(
                "  {} [{}] tokens {}→{} · {}→{} ms · {}→{} lecturas · evidencia {}",
                case.id,
                case.kind,
                case.baseline_tokens,
                case.context_tokens,
                case.baseline_ms,
                case.context_ms,
                case.baseline_reads,
                case.context_reads,
                case.evidence_found
            );
        }
    }
    if !report.passed {
        std::process::exit(1);
    }
}
