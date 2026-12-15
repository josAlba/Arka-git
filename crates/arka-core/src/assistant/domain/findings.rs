//! #392: hallazgos estructurados de una respuesta del asistente (bugs, riesgos, puntos fuertes
//! y sugerencias).
//!
//! El modelo los devuelve al final, en un bloque ```` ```arka-findings ```` con JSON. Aquí se
//! extrae ese bloque del texto (que nunca llega al usuario como JSON crudo) y se valida cada
//! hallazgo: los que no cumplen se descartan, y un bloque mal formado se trata como «sin
//! hallazgos» en lugar de inventarlos a partir del texto libre.

use arka_contract::{FindingDto, FindingKindDto};
use serde::Deserialize;

/// Lenguaje del bloque de código con los hallazgos.
pub const FINDINGS_FENCE: &str = "arka-findings";

const MAX_FINDINGS: usize = 40;
const MAX_TITLE: usize = 160;
const MAX_DETAIL: usize = 800;
const MAX_PATH: usize = 300;

#[derive(Deserialize)]
#[serde(untagged)]
enum RawBlock {
    Wrapped { findings: Vec<serde_json::Value> },
    List(Vec<serde_json::Value>),
}

#[derive(Deserialize)]
struct RawFinding {
    kind: String,
    title: String,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    line: Option<serde_json::Value>,
}

fn kind_of(raw: &str) -> Option<FindingKindDto> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bug" | "bugs" => Some(FindingKindDto::Bug),
        "risk" | "risks" | "warning" => Some(FindingKindDto::Risk),
        "strength" | "strengths" => Some(FindingKindDto::Strength),
        "suggestion" | "suggestions" => Some(FindingKindDto::Suggestion),
        _ => None,
    }
}

fn clip(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max {
        text
    } else {
        let mut out: String = text.chars().take(max - 1).collect();
        out.push('…');
        out
    }
}

/// Ruta relativa razonable (sin saltos de línea, sin `..`, no absoluta).
fn valid_path(raw: &str) -> Option<String> {
    let path = raw.trim().trim_matches('`');
    let ok = !path.is_empty()
        && path.len() <= MAX_PATH
        && !path.contains(['\n', '\r'])
        && !path.starts_with('/')
        && !path.split(['/', '\\']).any(|seg| seg == "..");
    ok.then(|| path.to_string())
}

fn valid_line(raw: Option<serde_json::Value>) -> Option<u32> {
    let n = match raw? {
        serde_json::Value::Number(n) => n.as_u64()?,
        serde_json::Value::String(s) => s.trim().parse().ok()?,
        _ => return None,
    };
    u32::try_from(n).ok().filter(|n| *n > 0)
}

fn validate(value: serde_json::Value) -> Option<FindingDto> {
    let raw: RawFinding = serde_json::from_value(value).ok()?;
    let kind = kind_of(&raw.kind)?;
    let title = clip(&raw.title, MAX_TITLE);
    if title.is_empty() {
        return None;
    }
    let file = raw.file.as_deref().and_then(valid_path);
    Some(FindingDto {
        kind,
        title,
        detail: clip(raw.detail.as_deref().unwrap_or_default(), MAX_DETAIL),
        // Sin archivo, una línea suelta no significa nada.
        line: file.as_ref().and_then(|_| valid_line(raw.line)),
        file,
    })
}

/// Separa el texto conversacional de los hallazgos. Devuelve el texto sin el bloque
/// ```` ```arka-findings ```` (aunque esté incompleto o mal formado) y los hallazgos válidos.
pub fn extract_findings(text: &str) -> (String, Vec<FindingDto>) {
    let open = format!("```{FINDINGS_FENCE}");
    let Some(start) = text.find(&open) else {
        return (text.trim().to_string(), Vec::new());
    };
    let body_start = text[start + open.len()..]
        .find('\n')
        .map_or(text.len(), |n| start + open.len() + n + 1);
    let (body, after) = match text[body_start..].find("```") {
        Some(end) => (
            &text[body_start..body_start + end],
            &text[body_start + end + 3..],
        ),
        None => (&text[body_start..], ""),
    };
    let rest = format!("{}{}", text[..start].trim_end(), after.trim_end());
    let findings = match serde_json::from_str::<RawBlock>(body.trim()) {
        Ok(RawBlock::Wrapped { findings } | RawBlock::List(findings)) => findings
            .into_iter()
            .filter_map(validate)
            .take(MAX_FINDINGS)
            .collect(),
        Err(_) => Vec::new(),
    };
    (rest.trim().to_string(), findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i392_separa_la_explicacion_de_los_hallazgos_validos() {
        let text = "## Qué cambia\n\nAñade la caché.\n\n```arka-findings\n{\"findings\":[\
            {\"kind\":\"bug\",\"title\":\"Fuga\",\"detail\":\"No se libera.\",\"file\":\"src/cache.rs\",\"line\":42},\
            {\"kind\":\"strength\",\"title\":\"Tests\",\"detail\":\"Cubre el caso.\"}]}\n```\n";
        let (rest, findings) = extract_findings(text);
        assert_eq!(rest, "## Qué cambia\n\nAñade la caché.");
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].kind, FindingKindDto::Bug);
        assert_eq!(findings[0].file.as_deref(), Some("src/cache.rs"));
        assert_eq!(findings[0].line, Some(42));
        assert_eq!(findings[1].kind, FindingKindDto::Strength);
        assert_eq!(findings[1].file, None);
    }

    #[test]
    fn i392_json_mal_formado_no_se_muestra_ni_inventa_hallazgos() {
        let (rest, findings) = extract_findings("Hola\n\n```arka-findings\n{ no es json\n```");
        assert_eq!(rest, "Hola");
        assert!(findings.is_empty());
        // Bloque sin cerrar (respuesta cortada): también se quita.
        let (rest, findings) = extract_findings("Hola\n```arka-findings\n[{\"kind\":\"bug\"");
        assert_eq!(rest, "Hola");
        assert!(findings.is_empty());
    }

    #[test]
    fn i392_descarta_los_hallazgos_que_no_validan() {
        let text = "x\n```arka-findings\n[\
            {\"kind\":\"opinion\",\"title\":\"?\"},\
            {\"kind\":\"risk\",\"title\":\"  \"},\
            {\"kind\":\"risk\",\"title\":\"Ruta mala\",\"file\":\"../etc/passwd\",\"line\":3},\
            {\"kind\":\"Suggestions\",\"title\":\"Renombrar\",\"line\":\"7\",\"file\":\"a.rs\"}\
            ]\n```";
        let (_, findings) = extract_findings(text);
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].kind, FindingKindDto::Risk);
        assert_eq!(findings[0].file, None, "ruta fuera del repo");
        assert_eq!(findings[0].line, None, "sin archivo no hay línea");
        assert_eq!(findings[1].kind, FindingKindDto::Suggestion);
        assert_eq!(findings[1].line, Some(7));
    }

    #[test]
    fn i392_sin_bloque_el_texto_no_cambia() {
        let (rest, findings) = extract_findings("  Solo texto  ");
        assert_eq!(rest, "Solo texto");
        assert!(findings.is_empty());
    }

    #[test]
    fn i392_recorta_titulos_y_detalles_largos() {
        let long = "a".repeat(500);
        let text = format!(
            "```arka-findings\n[{{\"kind\":\"bug\",\"title\":\"{long}\",\"detail\":\"{long}{long}\"}}]\n```"
        );
        let (_, findings) = extract_findings(&text);
        assert_eq!(findings[0].title.chars().count(), MAX_TITLE);
        assert_eq!(findings[0].detail.chars().count(), MAX_DETAIL);
    }
}
