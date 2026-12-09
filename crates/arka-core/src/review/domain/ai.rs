//! F-33.6: revisión asistida por IA.
//!
//! El prompt numera las líneas del diff para que el modelo pueda citar `path` + `line`, y el parser
//! convierte su respuesta en sugerencias tipadas. Nunca se muestra el JSON crudo: lo que no se entiende
//! se descarta.

use arka_contract::{Language, ReviewSeverityDto, ReviewSideDto, ReviewSuggestionDto};
use serde_json::Value;

/// Máximo de caracteres de diff que se envían al modelo.
pub const MAX_AI_DIFF_CHARS: usize = 60_000;
/// Máximo de sugerencias que se muestran.
pub const MAX_SUGGESTIONS: usize = 50;

/// Diff unificado con la numeración de cada línea: `R<n>` (versión nueva) o `L<n>` (versión base).
pub fn annotate_diff(diff: &str) -> String {
    let mut out = String::with_capacity(diff.len() + diff.len() / 4);
    let (mut old_no, mut new_no, mut in_hunk) = (0u32, 0u32, false);
    for raw in diff.lines() {
        if raw.starts_with("diff --git") {
            in_hunk = false;
            out.push_str(raw);
        } else if let Some((o, n)) = hunk_starts(raw) {
            (old_no, new_no, in_hunk) = (o, n, true);
            out.push_str(raw);
        } else if !in_hunk {
            out.push_str(raw);
        } else if let Some(text) = raw.strip_prefix('+') {
            out.push_str(&format!("R{new_no} + {text}"));
            new_no += 1;
        } else if let Some(text) = raw.strip_prefix('-') {
            out.push_str(&format!("L{old_no} - {text}"));
            old_no += 1;
        } else if raw.starts_with('\\') {
            out.push_str(raw);
        } else {
            out.push_str(&format!("R{new_no}   {}", raw.get(1..).unwrap_or_default()));
            old_no += 1;
            new_no += 1;
        }
        out.push('\n');
    }
    out
}

fn hunk_starts(raw: &str) -> Option<(u32, u32)> {
    let rest = raw.strip_prefix("@@ -")?;
    let mut parts = rest.split_whitespace();
    let old = parts.next()?.split(',').next()?.parse().ok()?;
    let new = parts
        .next()?
        .strip_prefix('+')?
        .split(',')
        .next()?
        .parse()
        .ok()?;
    Some((old, new))
}

/// Recorta el diff a `max` caracteres sin partir un carácter; indica si se recortó.
pub fn truncate_diff(diff: &str, max: usize) -> (String, bool) {
    match diff.char_indices().nth(max) {
        Some((i, _)) => (diff[..i].to_string(), true),
        None => (diff.to_string(), false),
    }
}

/// Instrucciones del sistema para la revisión.
pub fn review_system_prompt(language: Language) -> String {
    let lang = match language {
        Language::Es => "Spanish",
        Language::En => "English",
    };
    format!(
        "You are a senior code reviewer. Review the diff and report only real, actionable findings: bugs, \
security issues, missing validation, error handling, performance and clarity problems. Do not comment on \
formatting. Each diff line is prefixed with its number: R<n> is line n of the new version (side RIGHT) and \
L<n> is line n of the old version (side LEFT, removed lines). Answer ONLY with JSON, no prose, using this \
shape: {{\"findings\":[{{\"path\":\"src/file.rs\",\"line\":12,\"side\":\"RIGHT\",\"severity\":\"info|warning|error\",\
\"message\":\"what is wrong and why\",\"suggestion\":\"optional fix\"}}]}}. Use the exact file paths from the diff. \
If there is nothing to report answer {{\"findings\":[]}}. Write message and suggestion in {lang}."
    )
}

/// Mensaje del usuario con el diff numerado (ya recortado).
pub fn review_user_prompt(annotated: &str, truncated: bool) -> String {
    let note = if truncated {
        "\n(The diff was truncated; review only what is shown.)"
    } else {
        ""
    };
    format!("Review this change:{note}\n\n{annotated}")
}

/// Convierte la respuesta del modelo en sugerencias válidas para archivos del cambio.
pub fn parse_findings(raw: &str, known_paths: &[String]) -> Vec<ReviewSuggestionDto> {
    let Some(items) = find_items(raw) else {
        return Vec::new();
    };
    let mut out: Vec<ReviewSuggestionDto> = Vec::new();
    for item in items {
        let Some(s) = to_suggestion(&item, known_paths) else {
            continue;
        };
        if !out.contains(&s) {
            out.push(s);
        }
        if out.len() >= MAX_SUGGESTIONS {
            break;
        }
    }
    out
}

/// Primer valor JSON del texto que contiene hallazgos (array, `{"findings": […]}` o un hallazgo suelto).
fn find_items(raw: &str) -> Option<Vec<Value>> {
    for (i, c) in raw.char_indices() {
        if c != '{' && c != '[' {
            continue;
        }
        let Some(value) = first_value(&raw[i..]) else {
            continue;
        };
        if let Some(items) = items_of(value) {
            return Some(items);
        }
    }
    None
}

pub(super) fn first_value(s: &str) -> Option<Value> {
    let parse = |t: &str| {
        serde_json::Deserializer::from_str(t)
            .into_iter::<Value>()
            .next()
            .and_then(Result::ok)
    };
    parse(s).or_else(|| parse(&escape_controls(s)))
}

fn items_of(value: Value) -> Option<Vec<Value>> {
    match value {
        Value::Array(items) if items.iter().any(Value::is_object) => Some(items),
        Value::Object(mut map) => {
            for key in ["findings", "comments", "suggestions", "issues"] {
                if let Some(Value::Array(items)) = map.remove(key) {
                    return Some(items);
                }
            }
            (map.contains_key("path") || map.contains_key("file")).then(|| vec![Value::Object(map)])
        }
        _ => None,
    }
}

/// Escapa saltos de línea y tabuladores literales dentro de cadenas (los modelos a veces los emiten).
fn escape_controls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let (mut in_str, mut escaped) = (false, false);
    for c in s.chars() {
        match c {
            _ if escaped => {
                escaped = false;
                out.push(c);
            }
            '\\' if in_str => {
                escaped = true;
                out.push(c);
            }
            '"' => {
                in_str = !in_str;
                out.push(c);
            }
            '\n' if in_str => out.push_str("\\n"),
            '\r' if in_str => out.push_str("\\r"),
            '\t' if in_str => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

pub(super) fn text(item: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|k| item.get(*k))
        .find_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()))
        .map(str::to_string)
}

pub(super) fn number(item: &Value, keys: &[&str]) -> Option<u32> {
    keys.iter()
        .filter_map(|k| item.get(*k))
        .find_map(|v| match v {
            Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
            Value::String(s) => s.trim().trim_start_matches(['R', 'L']).parse().ok(),
            _ => None,
        })
}

pub(super) fn normalize_path(raw: &str) -> &str {
    let p = raw.trim();
    p.strip_prefix("a/")
        .or_else(|| p.strip_prefix("b/"))
        .or_else(|| p.strip_prefix("./"))
        .unwrap_or(p)
}

fn severity(raw: Option<String>) -> ReviewSeverityDto {
    match raw.unwrap_or_default().to_lowercase().as_str() {
        "error" | "critical" | "high" | "major" | "bug" | "blocker" => ReviewSeverityDto::Error,
        "warning" | "warn" | "medium" | "minor" => ReviewSeverityDto::Warning,
        _ => ReviewSeverityDto::Info,
    }
}

fn to_suggestion(item: &Value, known_paths: &[String]) -> Option<ReviewSuggestionDto> {
    let raw_path = text(item, &["path", "file", "filename"])?;
    let path = normalize_path(&raw_path);
    let path = known_paths.iter().find(|p| p.as_str() == path)?.clone();
    let line =
        number(item, &["line", "line_number", "lineNumber", "start_line"]).filter(|n| *n > 0)?;
    let message = text(item, &["message", "comment", "body", "description"])?;
    let side = match text(item, &["side"]).map(|s| s.to_uppercase()).as_deref() {
        Some("LEFT") => ReviewSideDto::Left,
        _ => ReviewSideDto::Right,
    };
    Some(ReviewSuggestionDto {
        path,
        line,
        side,
        severity: severity(text(item, &["severity", "level", "priority"])),
        message,
        suggestion: text(item, &["suggestion", "fix", "recommendation"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> Vec<String> {
        vec!["src/a.rs".into(), "web/app.ts".into()]
    }

    #[test]
    fn f_33_6_lee_un_objeto_con_findings() {
        let raw = r#"{"findings":[{"path":"src/a.rs","line":12,"side":"RIGHT","severity":"warning","message":"Falta validar","suggestion":"Usa validar()"}]}"#;
        let got = parse_findings(raw, &paths());
        assert_eq!(
            got,
            vec![ReviewSuggestionDto {
                path: "src/a.rs".into(),
                line: 12,
                side: ReviewSideDto::Right,
                severity: ReviewSeverityDto::Warning,
                message: "Falta validar".into(),
                suggestion: Some("Usa validar()".into()),
            }]
        );
    }

    #[test]
    fn f_33_6_acepta_arrays_bloques_de_codigo_y_texto_alrededor() {
        let raw = "Claro, aquí tienes:\n```json\n[{\"file\":\"b/web/app.ts\",\"line\":\"R7\",\"severity\":\"critical\",\"comment\":\"XSS\"}]\n```\nEspero que ayude.";
        let got = parse_findings(raw, &paths());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, "web/app.ts");
        assert_eq!(got[0].line, 7);
        assert_eq!(got[0].severity, ReviewSeverityDto::Error);
        assert_eq!(got[0].suggestion, None);
    }

    #[test]
    fn f_33_6_tolera_saltos_de_linea_literales_en_las_cadenas() {
        let raw = "{\"findings\":[{\"path\":\"src/a.rs\",\"line\":3,\"side\":\"left\",\"message\":\"Dos\nlíneas\"}]}";
        let got = parse_findings(raw, &paths());
        assert_eq!(got[0].message, "Dos\nlíneas");
        assert_eq!(got[0].side, ReviewSideDto::Left);
        assert_eq!(got[0].severity, ReviewSeverityDto::Info);
    }

    #[test]
    fn f_33_6_descarta_entradas_invalidas_de_otros_archivos_o_duplicadas() {
        let raw = r#"{"findings":[
            {"path":"otro.rs","line":1,"message":"fuera del cambio"},
            {"path":"src/a.rs","line":0,"message":"línea 0"},
            {"path":"src/a.rs","line":5,"message":"  "},
            {"path":"src/a.rs","message":"sin línea"},
            "texto suelto",
            {"path":"src/a.rs","line":5,"message":"ok"},
            {"path":"src/a.rs","line":5,"message":"ok"}
        ]}"#;
        let got = parse_findings(raw, &paths());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].message, "ok");
    }

    #[test]
    fn f_33_6_sin_json_o_sin_hallazgos_devuelve_lista_vacia() {
        assert!(parse_findings("No veo problemas.", &paths()).is_empty());
        assert!(parse_findings(r#"{"findings":[]}"#, &paths()).is_empty());
        assert!(parse_findings("{roto", &paths()).is_empty());
        assert!(parse_findings("", &paths()).is_empty());
    }

    #[test]
    fn f_33_6_un_hallazgo_suelto_tambien_vale_y_hay_un_maximo() {
        let one = r#"{"path":"src/a.rs","line":2,"message":"uno"}"#;
        assert_eq!(parse_findings(one, &paths()).len(), 1);
        let many: Vec<String> = (1..=80)
            .map(|n| format!(r#"{{"path":"src/a.rs","line":{n},"message":"m"}}"#))
            .collect();
        let raw = format!("[{}]", many.join(","));
        assert_eq!(parse_findings(&raw, &paths()).len(), MAX_SUGGESTIONS);
    }

    #[test]
    fn f_33_6_numera_las_lineas_del_diff() {
        let diff = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3,2 +3,2 @@\n ctx\n-viejo\n+nuevo\n";
        let annotated = annotate_diff(diff);
        assert!(annotated.contains("R3   ctx"));
        assert!(annotated.contains("L4 - viejo"));
        assert!(annotated.contains("R4 + nuevo"));
        assert!(annotated.contains("+++ b/x"));
    }

    #[test]
    fn f_33_6_recorta_el_diff_y_lo_indica_en_el_prompt() {
        let (short, cut) = truncate_diff("ñandú", 3);
        assert_eq!((short.as_str(), cut), ("ñan", true));
        assert_eq!(truncate_diff("abc", 10), ("abc".to_string(), false));
        assert!(review_user_prompt("d", true).contains("truncated"));
        assert!(!review_user_prompt("d", false).contains("truncated"));
        assert!(review_system_prompt(Language::Es).contains("Spanish"));
        assert!(review_system_prompt(Language::En).contains("\"findings\""));
    }
}
