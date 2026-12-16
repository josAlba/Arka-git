//! F-44.1: lógica pura de la vista Herramientas → Engram (se prueba en nativo).
//!
//! - Trocea el contenido de una observación en las secciones `**What**`, `**Why**`, `**Where**`
//!   y `**Learned**` que usan los agentes al guardar con `mem_save`.
//! - Tono del chip de cada tipo de observación y fecha corta de la lista.
//! - Qué observación queda seleccionada al recargar la lista.

use arka_contract::EngramObservationDto;

/// Sección del detalle de una observación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentSection {
    /// Clave i18n del rótulo (`engram.section_what`…); `None` para texto sin sección.
    pub label: Option<&'static str>,
    pub body: String,
}

/// Marcador reconocido (en minúsculas) y la clave i18n de su rótulo.
struct Marker {
    name: &'static str,
    label_key: &'static str,
}

const MARKERS: [Marker; 4] = [
    Marker {
        name: "what",
        label_key: "engram.section_what",
    },
    Marker {
        name: "why",
        label_key: "engram.section_why",
    },
    Marker {
        name: "where",
        label_key: "engram.section_where",
    },
    Marker {
        name: "learned",
        label_key: "engram.section_learned",
    },
];

/// Si `line` abre una sección (`**What**: texto` o `**What:** texto`), su rótulo y el resto.
fn marker(line: &str) -> Option<(&'static str, String)> {
    let rest = line.trim_start().strip_prefix("**")?;
    let end = rest.find("**")?;
    let name = rest[..end]
        .trim()
        .trim_end_matches(':')
        .trim()
        .to_ascii_lowercase();
    let label = MARKERS.iter().find(|m| m.name == name)?.label_key;
    let after = rest[end + 2..].trim_start();
    let after = after.strip_prefix(':').unwrap_or(after).trim_start();
    Some((label, after.to_string()))
}

/// Divide `content` en secciones. El texto antes del primer marcador va en una sección sin
/// rótulo; las secciones vacías se descartan. Sin marcadores, todo es una sola sección.
pub fn content_sections(content: &str) -> Vec<ContentSection> {
    let mut sections: Vec<ContentSection> = Vec::new();
    let mut current = ContentSection {
        label: None,
        body: String::new(),
    };
    for line in content.lines() {
        if let Some((label, rest)) = marker(line) {
            sections.push(std::mem::replace(
                &mut current,
                ContentSection {
                    label: Some(label),
                    body: rest,
                },
            ));
        } else {
            if !current.body.is_empty() {
                current.body.push('\n');
            }
            current.body.push_str(line);
        }
    }
    sections.push(current);
    sections
        .into_iter()
        .map(|s| ContentSection {
            body: s.body.trim().to_string(),
            ..s
        })
        .filter(|s| !s.body.is_empty())
        .collect()
}

/// Tono del chip del tipo: `accent`, `danger`, `info`, `ok`, `warn` o `muted`.
pub fn kind_tone(kind: &str) -> &'static str {
    match kind {
        "decision" | "architecture" => "accent",
        "bugfix" => "danger",
        "discovery" | "learning" => "info",
        "pattern" => "ok",
        "session_summary" => "warn",
        _ => "muted",
    }
}

/// `2026-12-15 15:19:42` → `2026-12-15 15:19` (también con `T` y zona ISO).
pub fn short_date(raw: &str) -> String {
    let raw = raw.trim();
    let normalized = raw.replacen('T', " ", 1);
    match normalized.get(..16) {
        Some(prefix) if prefix.as_bytes().get(13) == Some(&b':') => prefix.to_string(),
        _ => raw.to_string(),
    }
}

/// Selección tras recargar: se conserva si sigue en la lista; si no, la primera.
pub fn keep_selection(previous: Option<i64>, list: &[EngramObservationDto]) -> Option<i64> {
    previous
        .filter(|id| list.iter().any(|o| o.id == *id))
        .or_else(|| list.first().map(|o| o.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_44_1_trocea_las_secciones_de_mem_save() {
        let content = "**What**: Restart wave 1\nwith one PR\n\n**Why**: The user said so.\n**Where**: worktree /tmp/x\n\n**Tasks**: T1, T2\n**Learned**: algo";
        let sections = content_sections(content);
        let labels: Vec<_> = sections.iter().map(|s| s.label).collect();
        assert_eq!(
            labels,
            [
                Some("engram.section_what"),
                Some("engram.section_why"),
                Some("engram.section_where"),
                Some("engram.section_learned"),
            ]
        );
        assert_eq!(sections[0].body, "Restart wave 1\nwith one PR");
        // Lo que no es un marcador conocido sigue dentro de la sección como Markdown.
        assert_eq!(sections[2].body, "worktree /tmp/x\n\n**Tasks**: T1, T2");
    }

    #[test]
    fn f_44_1_acepta_dos_puntos_dentro_y_texto_previo() {
        let sections = content_sections("Resumen libre\n**Why:** porque sí\n**what** : x");
        assert_eq!(sections.len(), 3);
        assert_eq!(sections[0].label, None);
        assert_eq!(sections[0].body, "Resumen libre");
        assert_eq!(sections[1].label, Some("engram.section_why"));
        assert_eq!(sections[1].body, "porque sí");
        assert_eq!(sections[2].label, Some("engram.section_what"));
        assert_eq!(sections[2].body, "x");
    }

    #[test]
    fn f_44_1_sin_marcadores_es_una_sola_seccion_y_vacio_ninguna() {
        let sections = content_sections("## Goal\nAlgo");
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].label, None);
        assert!(content_sections("  \n").is_empty());
        assert!(content_sections("**What**:\n**Why**: y").len() == 1);
    }

    #[test]
    fn f_44_1_tono_por_tipo() {
        assert_eq!(kind_tone("decision"), "accent");
        assert_eq!(kind_tone("bugfix"), "danger");
        assert_eq!(kind_tone("discovery"), "info");
        assert_eq!(kind_tone("pattern"), "ok");
        assert_eq!(kind_tone("session_summary"), "warn");
        assert_eq!(kind_tone("otro"), "muted");
    }

    #[test]
    fn f_44_1_fecha_corta() {
        assert_eq!(short_date("2026-12-15 15:19:42"), "2026-12-15 15:19");
        assert_eq!(short_date("2026-12-15T15:19:42Z"), "2026-12-15 15:19");
        assert_eq!(short_date("ayer"), "ayer");
        assert_eq!(short_date(""), "");
    }

    #[test]
    fn f_44_1_conserva_la_seleccion_si_sigue_en_la_lista() {
        let list: Vec<_> = [3, 1]
            .into_iter()
            .map(|id| EngramObservationDto {
                id,
                ..Default::default()
            })
            .collect();
        assert_eq!(keep_selection(Some(1), &list), Some(1));
        assert_eq!(keep_selection(Some(9), &list), Some(3));
        assert_eq!(keep_selection(None, &list), Some(3));
        assert_eq!(keep_selection(Some(1), &[]), None);
    }
}
