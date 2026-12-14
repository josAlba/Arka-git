//! #392: lógica pura del asistente rediseñado: hallazgos de la columna derecha, texto visible
//! durante el streaming y acciones de cada respuesta (rebobinar y rehacer).

use arka_contract::{ChatMessageDto, ChatRole, FindingDto, FindingKindDto};

/// Lenguaje del bloque de hallazgos (el mismo que pide el núcleo).
const FENCE: &str = "```arka-findings";

/// Ancho por defecto, mínimo y máximo (px) de la columna de hallazgos.
pub const FINDINGS_WIDTH_DEFAULT: f64 = 300.0;
pub const FINDINGS_WIDTH_MIN: f64 = 220.0;
pub const FINDINGS_WIDTH_MAX: f64 = 560.0;
/// Clave de `localStorage` del ancho recordado.
pub const FINDINGS_WIDTH_KEY: &str = "arka.assistant.findingsWidth";

/// Texto que se pinta de una respuesta: sin el bloque de hallazgos, aunque esté a medias
/// (durante el streaming) o mal formado. Nunca se enseña JSON crudo.
pub fn visible_answer(text: &str) -> &str {
    match text.find(FENCE) {
        Some(at) => text[..at].trim_end(),
        None => {
            // Al final puede haber el principio de la valla («```arka-fi…»): se oculta también.
            let tail = text
                .rfind("```")
                // Solo si abre un bloque (no si cierra uno: pares de vallas antes).
                .filter(|&at| {
                    FENCE.starts_with(&text[at..])
                        && text[..at].matches("```").count().is_multiple_of(2)
                });
            match tail {
                Some(at) => text[..at].trim_end(),
                None => text,
            }
        }
    }
}

/// Hallazgos de la última respuesta que los tenga (la columna derecha muestra esos).
pub fn latest_findings(messages: &[ChatMessageDto]) -> Vec<FindingDto> {
    messages
        .iter()
        .rev()
        .find(|m| m.role == ChatRole::Assistant && !m.findings.is_empty())
        .map(|m| m.findings.clone())
        .unwrap_or_default()
}

/// Hallazgos por categoría, en el orden de la columna (bugs, riesgos, puntos fuertes,
/// sugerencias). Las categorías vacías no aparecen.
pub fn group_findings(findings: &[FindingDto]) -> Vec<(FindingKindDto, Vec<FindingDto>)> {
    FindingKindDto::ALL
        .into_iter()
        .map(|kind| {
            let items: Vec<FindingDto> = findings
                .iter()
                .filter(|f| f.kind == kind)
                .cloned()
                .collect();
            (kind, items)
        })
        .filter(|(_, items)| !items.is_empty())
        .collect()
}

/// Icono y clase de color de cada categoría (el color nunca es la única señal: hay icono y
/// título de sección).
pub fn kind_style(kind: FindingKindDto) -> (&'static str, &'static str) {
    match kind {
        FindingKindDto::Bug => ("bug", "finding-bug"),
        FindingKindDto::Risk => ("warn", "finding-risk"),
        FindingKindDto::Strength => ("check", "finding-strength"),
        FindingKindDto::Suggestion => ("lightbulb", "finding-suggestion"),
    }
}

/// `archivo:línea` de un hallazgo, si lo tiene.
pub fn location(f: &FindingDto) -> Option<String> {
    let file = f.file.as_deref()?;
    Some(match f.line {
        Some(line) => format!("{file}:{line}"),
        None => file.to_string(),
    })
}

/// Ancho recordado de la columna, acotado; por defecto si no hay o no es válido.
pub fn parse_width(raw: Option<&str>) -> f64 {
    raw.and_then(|r| r.trim().parse::<f64>().ok())
        .filter(|w| w.is_finite())
        .map_or(FINDINGS_WIDTH_DEFAULT, clamp_width)
}

pub fn clamp_width(w: f64) -> f64 {
    w.clamp(FINDINGS_WIDTH_MIN, FINDINGS_WIDTH_MAX)
}

/// Rebobinar: la conversación vuelve a quedar como justo después de la respuesta `index`.
pub fn rewind_to(messages: &[ChatMessageDto], index: usize) -> Vec<ChatMessageDto> {
    messages[..(index + 1).min(messages.len())].to_vec()
}

/// Rehacer la respuesta `index`: la conversación hasta la pregunta que la originó (incluida),
/// lista para volver a pedirla. `None` si no hay pregunta anterior.
pub fn regenerate_from(messages: &[ChatMessageDto], index: usize) -> Option<Vec<ChatMessageDto>> {
    let end = index.min(messages.len());
    let ask = messages[..end]
        .iter()
        .rposition(|m| m.role == ChatRole::User)?;
    Some(messages[..=ask].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: ChatRole, content: &str, findings: Vec<FindingDto>) -> ChatMessageDto {
        ChatMessageDto {
            role,
            content: content.into(),
            model: None,
            steps: Vec::new(),
            findings,
        }
    }

    fn finding(kind: FindingKindDto, title: &str) -> FindingDto {
        FindingDto {
            kind,
            title: title.into(),
            detail: String::new(),
            file: None,
            line: None,
        }
    }

    #[test]
    fn i392_el_bloque_de_hallazgos_no_se_ve_ni_a_medias() {
        assert_eq!(visible_answer("Hola\n\n```arka-findings\n{\"fin"), "Hola");
        assert_eq!(visible_answer("Hola\n\n```arka-fi"), "Hola");
        assert_eq!(visible_answer("Hola\n```"), "Hola");
        // Otros bloques de código se mantienen.
        assert_eq!(visible_answer("```bash\nls\n```"), "```bash\nls\n```");
        assert_eq!(visible_answer("Sin bloque"), "Sin bloque");
    }

    #[test]
    fn i392_la_columna_muestra_los_hallazgos_de_la_ultima_respuesta_con_ellos() {
        let a = vec![finding(FindingKindDto::Bug, "a")];
        let b = vec![finding(FindingKindDto::Strength, "b")];
        let msgs = vec![
            msg(ChatRole::User, "explica", vec![]),
            msg(ChatRole::Assistant, "x", a),
            msg(ChatRole::User, "¿y?", vec![]),
            msg(ChatRole::Assistant, "y", b.clone()),
            msg(ChatRole::User, "gracias", vec![]),
            msg(ChatRole::Assistant, "de nada", vec![]),
        ];
        assert_eq!(latest_findings(&msgs), b);
        assert!(
            latest_findings(&msgs[..1]).is_empty(),
            "sin datos no se abre"
        );
    }

    #[test]
    fn i392_agrupa_en_orden_y_oculta_categorias_vacias() {
        let list = vec![
            finding(FindingKindDto::Suggestion, "s"),
            finding(FindingKindDto::Bug, "b1"),
            finding(FindingKindDto::Bug, "b2"),
        ];
        let groups = group_findings(&list);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, FindingKindDto::Bug);
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(groups[1].0, FindingKindDto::Suggestion);
    }

    #[test]
    fn i392_cada_categoria_tiene_icono_y_color_propios() {
        let styles: Vec<_> = FindingKindDto::ALL.into_iter().map(kind_style).collect();
        for (i, a) in styles.iter().enumerate() {
            for b in &styles[i + 1..] {
                assert_ne!(a.0, b.0);
                assert_ne!(a.1, b.1);
            }
        }
    }

    #[test]
    fn i392_ubicacion_del_hallazgo() {
        let mut f = finding(FindingKindDto::Risk, "r");
        assert_eq!(location(&f), None);
        f.file = Some("src/a.rs".into());
        assert_eq!(location(&f).as_deref(), Some("src/a.rs"));
        f.line = Some(7);
        assert_eq!(location(&f).as_deref(), Some("src/a.rs:7"));
    }

    #[test]
    fn i392_el_ancho_se_recuerda_acotado() {
        assert_eq!(parse_width(None), FINDINGS_WIDTH_DEFAULT);
        assert_eq!(parse_width(Some("abc")), FINDINGS_WIDTH_DEFAULT);
        assert_eq!(parse_width(Some("400")), 400.0);
        assert_eq!(parse_width(Some("10")), FINDINGS_WIDTH_MIN);
        assert_eq!(parse_width(Some("9999")), FINDINGS_WIDTH_MAX);
    }

    #[test]
    fn i392_rebobinar_y_rehacer() {
        let msgs = vec![
            msg(ChatRole::User, "p1", vec![]),
            msg(ChatRole::Assistant, "r1", vec![]),
            msg(ChatRole::User, "p2", vec![]),
            msg(ChatRole::Assistant, "r2", vec![]),
        ];
        assert_eq!(rewind_to(&msgs, 1).len(), 2);
        let again = regenerate_from(&msgs, 3).unwrap();
        assert_eq!(again.len(), 3);
        assert_eq!(again[2].content, "p2");
        assert_eq!(regenerate_from(&msgs, 1).unwrap().len(), 1);
        assert_eq!(regenerate_from(&msgs, 0), None);
    }
}
