//! F-22.1 (#226): protocolo JSON del agente interno (`{"tool":…}` / `{"final":…}`), tolerante a lo que
//! devuelven los modelos de verdad: vallas ```json, texto antes o después, saltos de línea sin escapar dentro
//! de las cadenas o un `final` que es a su vez JSON. La respuesta final nunca se muestra como JSON.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum AgentAction {
    Tool { name: String, args: Value },
    Final(String),
}

/// Interpreta la respuesta del modelo. `None` si no hay ningún objeto JSON del protocolo.
pub fn parse_agent_action(raw: &str) -> Option<AgentAction> {
    for value in json_objects(raw) {
        if let Some(action) = action_from(&value) {
            return Some(action);
        }
    }
    // JSON roto (p. ej. comillas o saltos sin escapar): se rescata el texto de `final`.
    lenient_final(raw).map(|t| AgentAction::Final(unwrap_nested(t)))
}

/// Texto final que se muestra: el `final` del protocolo o, si el modelo ignoró el formato, su texto tal cual.
pub fn agent_final_text(raw: &str) -> String {
    match parse_agent_action(raw) {
        Some(AgentAction::Final(text)) => text,
        _ => raw.trim().to_string(),
    }
}

fn action_from(value: &Value) -> Option<AgentAction> {
    if let Some(text) = value.get("final").and_then(Value::as_str) {
        return Some(AgentAction::Final(unwrap_nested(text.trim().to_string())));
    }
    let name = value
        .get("tool")
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if name.is_empty() {
        return None;
    }
    let args = value
        .get("args")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    Some(AgentAction::Tool { name, args })
}

/// Un `final` que es otra vez `{"final":"…"}` (doble codificación) se desenvuelve.
fn unwrap_nested(text: String) -> String {
    if text.trim_start().starts_with('{')
        && let Some(AgentAction::Final(inner)) = json_objects(&text)
            .iter()
            .find_map(action_from)
            .or_else(|| lenient_final(&text).map(AgentAction::Final))
    {
        return inner;
    }
    text
}

/// Objetos JSON de primer nivel del texto (en orden), respetando cadenas y escapes. Los que no son JSON
/// válido se reintentan escapando los caracteres de control de dentro de las cadenas.
fn json_objects(raw: &str) -> Vec<Value> {
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let Some(end) = matching_brace(bytes, i) else {
            break;
        };
        let slice = &raw[i..=end];
        match serde_json::from_str::<Value>(slice)
            .or_else(|_| serde_json::from_str::<Value>(&escape_controls(slice)))
        {
            Ok(v) if v.is_object() => {
                out.push(v);
                i = end + 1;
            }
            _ => i += 1,
        }
    }
    out
}

fn matching_brace(bytes: &[u8], start: usize) -> Option<usize> {
    let (mut depth, mut in_str, mut escaped) = (0usize, false, false);
    for (j, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(j);
                }
            }
            _ => {}
        }
    }
    None
}

/// Escapa saltos de línea, retornos y tabuladores literales dentro de cadenas JSON.
fn escape_controls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let (mut in_str, mut escaped) = (false, false);
    for c in s.chars() {
        if in_str {
            match c {
                _ if escaped => {
                    escaped = false;
                    out.push(c);
                }
                '\\' => {
                    escaped = true;
                    out.push(c);
                }
                '"' => {
                    in_str = false;
                    out.push(c);
                }
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ => out.push(c),
            }
        } else {
            if c == '"' {
                in_str = true;
            }
            out.push(c);
        }
    }
    out
}

/// Último recurso: `"final": "…"` con comillas sin escapar dentro. Toma hasta la última comilla antes
/// del cierre del objeto y desescapa las secuencias JSON habituales.
fn lenient_final(raw: &str) -> Option<String> {
    let key = raw.find("\"final\"")?;
    let rest = raw[key + 7..].trim_start().strip_prefix(':')?.trim_start();
    let body = rest.strip_prefix('"')?;
    let close = body.rfind('}').unwrap_or(body.len());
    let end = body[..close].rfind('"')?;
    Some(unescape(&body[..end]).trim().to_string())
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(ch) => out.push(ch),
                    None => {
                        out.push_str("\\u");
                        out.push_str(&hex);
                    }
                }
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIAG: &str = "Evidencia reunida y diagnóstico: el fallo está en `parse` (src/a.rs:10).";

    fn final_of(raw: &str) -> String {
        match parse_agent_action(raw) {
            Some(AgentAction::Final(t)) => t,
            other => panic!("esperaba final en {raw:?}, hubo {other:?}"),
        }
    }

    #[test]
    fn f_22_1_final_en_json_plano_y_desescapado() {
        let raw = r#"{"final":"Evidencia reunida y diagnóstico: el fallo está en `parse` (src/a.rs:10)."}"#;
        assert_eq!(final_of(raw), DIAG);
        let md = r##"{"final":"# Plan\n\n- paso \"uno\"\n- paso dos"}"##;
        assert_eq!(final_of(md), "# Plan\n\n- paso \"uno\"\n- paso dos");
    }

    #[test]
    fn f_22_1_final_dentro_de_valla_json_y_con_texto_alrededor() {
        let fenced = format!("```json\n{{\"final\":\"{DIAG}\"}}\n```");
        assert_eq!(final_of(&fenced), DIAG);
        let around = format!(
            "Aquí va mi respuesta {{con llaves}}:\n{{\"final\":\"{DIAG}\"}}\nEspero que sirva {{}}."
        );
        assert_eq!(final_of(&around), DIAG);
    }

    #[test]
    fn f_22_1_final_con_saltos_y_comillas_sin_escapar() {
        let raw =
            "{\"final\":\"# Diagnóstico\n\nEl método \"parse\" falla.\n- cita: src/a.rs:10\"}";
        assert_eq!(
            final_of(raw),
            "# Diagnóstico\n\nEl método \"parse\" falla.\n- cita: src/a.rs:10"
        );
    }

    #[test]
    fn f_22_1_final_doblemente_codificado() {
        let raw = r#"{"final":"{\"final\":\"Evidencia reunida\"}"}"#;
        assert_eq!(final_of(raw), "Evidencia reunida");
    }

    #[test]
    fn f_22_1_herramientas_y_formato_ignorado() {
        match parse_agent_action(
            "Voy a buscar.\n```json\n{\"tool\":\"search\",\"args\":{\"query\":\"rama\"}}\n```",
        ) {
            Some(AgentAction::Tool { name, args }) => {
                assert_eq!(name, "search");
                assert_eq!(args["query"], "rama");
            }
            other => panic!("esperaba herramienta: {other:?}"),
        }
        assert!(parse_agent_action("no es json").is_none());
        assert_eq!(
            agent_final_text("  Solo texto en **Markdown**  "),
            "Solo texto en **Markdown**"
        );
        let shown = agent_final_text(&format!("```json\n{{\"final\":\"{DIAG}\"}}\n```"));
        assert!(!shown.contains("\"final\""), "nunca JSON: {shown}");
    }
}
