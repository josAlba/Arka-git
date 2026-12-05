//! F-21.9: explicar una decisión desde commits, ADR, issues/PR y código.

use arka_contract::{DecisionEvidenceDto, DecisionExplanationDto};

/// Construye la explicación distinguiendo motivo documentado de inferencia.
pub fn explain_decision(
    repo: &str,
    topic: &str,
    evidence: Vec<DecisionEvidenceDto>,
) -> DecisionExplanationDto {
    let documented = evidence.iter().any(|e| e.documented);
    let explanation = if evidence.is_empty() {
        format!(
            "No hay evidencia local sobre por qué se tomó la decisión «{topic}». Se puede inferir del código, pero no está documentada."
        )
    } else {
        let parts: Vec<String> = evidence
            .iter()
            .take(4)
            .map(|e| format!("{} ({})", e.text.trim(), e.reference))
            .collect();
        format!("Evidencia sobre «{topic}»: {}", parts.join(" · "))
    };
    let note = if documented {
        None
    } else {
        Some("Motivo inferido: no hay una fuente que lo documente explícitamente.".into())
    };
    DecisionExplanationDto {
        repo: repo.into(),
        topic: topic.into(),
        explanation,
        documented,
        evidence,
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_21_9_sin_fuentes_lo_dice_en_lugar_de_inventar() {
        let dto = explain_decision("/r", "elegir sqlite", vec![]);
        assert!(!dto.documented);
        assert!(dto.note.is_some());
        assert!(dto.explanation.contains("No hay evidencia"));
    }

    #[test]
    fn f_21_9_usa_adr_como_motivo_documentado() {
        let dto = explain_decision(
            "/r",
            "sqlite",
            vec![DecisionEvidenceDto {
                source: "adr".into(),
                reference: "docs/adr/0009.md".into(),
                text: "Un SQLite por repositorio".into(),
                documented: true,
            }],
        );
        assert!(dto.documented);
        assert!(dto.explanation.contains("0009"));
    }
}
