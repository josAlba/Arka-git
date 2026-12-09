//! F-38.2–F-38.5: notas de commit (`git notes`, namespace `refs/notes/commits`). Reglas puras.

use arka_contract::CommitNoteDto;

use crate::shared::{AppResult, fail};

/// Namespace único de la primera versión.
pub const NOTES_REF: &str = "refs/notes/commits";
/// Refspec de «Publicar notas»: todas las notas locales a las del remoto.
pub const NOTES_PUSH_REFSPEC: &str = "refs/notes/*:refs/notes/*";
/// Tamaño máximo de una nota escrita desde Arka.
pub const NOTE_MAX_BYTES: usize = 64 * 1024;
/// Máximo de commits con nota que se listan.
pub const NOTES_LIST_LIMIT: usize = 1000;

const FIELD: char = '\u{1f}';
const RECORD: char = '\u{1e}';

/// Formato de `git log --no-walk --notes` para el listado: hash, corto, asunto, autor, fecha, nota.
pub const NOTES_LOG_FORMAT: &str = "%H%x1f%h%x1f%s%x1f%an%x1f%aI%x1f%N%x1e";

/// Texto de la nota: sin espacios finales, no vacío y acotado.
pub fn validate_note_text(raw: &str) -> AppResult<String> {
    let text = raw.trim_end().trim_start_matches(['\n', '\r']);
    if text.trim().is_empty() {
        return fail("notes.empty", "La nota no puede estar vacía");
    }
    if text.len() > NOTE_MAX_BYTES {
        return fail(
            "notes.too-long",
            format!("La nota supera {} KB", NOTE_MAX_BYTES / 1024),
        );
    }
    if text.contains('\0') {
        return fail("notes.invalid", "La nota contiene caracteres no válidos");
    }
    Ok(format!("{text}\n"))
}

/// Salida de `git notes list`: `<blob de la nota> <commit>` por línea → hashes de commit.
pub fn parse_notes_list(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()) && h.len() >= 7)
        .map(str::to_string)
        .collect()
}

/// Salida de `git notes show`: `None` si está vacía.
pub fn parse_note_show(out: &str) -> Option<String> {
    let text = out.trim_end();
    (!text.trim().is_empty()).then(|| text.to_string())
}

/// Salida de `git log` con [`NOTES_LOG_FORMAT`], ordenada de la fecha más reciente a la más antigua.
pub fn parse_notes_log(out: &str) -> Vec<CommitNoteDto> {
    let mut notes: Vec<CommitNoteDto> = out
        .split(RECORD)
        .filter_map(|record| {
            let record = record.trim_start_matches(['\n', '\r']);
            let f: Vec<&str> = record.splitn(6, FIELD).collect();
            if f.len() < 6 || f[0].trim().is_empty() {
                return None;
            }
            let note = f[5].trim_end().to_string();
            (!note.trim().is_empty()).then(|| CommitNoteDto {
                hash: f[0].trim().to_string(),
                short_hash: f[1].to_string(),
                summary: f[2].to_string(),
                author_name: f[3].to_string(),
                date: f[4].to_string(),
                note,
            })
        })
        .collect();
    // ISO 8601 con zona: se compara por instante cuando se puede.
    notes.sort_by(|a, b| {
        let key = |d: &str| chrono::DateTime::parse_from_rfc3339(d).ok();
        key(&b.date)
            .cmp(&key(&a.date))
            .then_with(|| b.date.cmp(&a.date))
    });
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_38_3_la_nota_no_puede_estar_vacia_y_acaba_en_salto() {
        assert_eq!(validate_note_text("  \n ").unwrap_err().code, "notes.empty");
        assert_eq!(validate_note_text("hola  \n\n").unwrap(), "hola\n");
        assert_eq!(
            validate_note_text("\n  revisado\nok").unwrap(),
            "  revisado\nok\n"
        );
        let long = "x".repeat(NOTE_MAX_BYTES + 1);
        assert_eq!(
            validate_note_text(&long).unwrap_err().code,
            "notes.too-long"
        );
        assert_eq!(
            validate_note_text("a\0b").unwrap_err().code,
            "notes.invalid"
        );
    }

    #[test]
    fn f_38_4_lee_los_commits_de_git_notes_list() {
        let out = "1111111111111111111111111111111111111111 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n\
                   2222222222222222222222222222222222222222 bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n\nbasura\n";
        assert_eq!(parse_notes_list(out), vec!["a".repeat(40), "b".repeat(40)]);
        assert!(parse_notes_list("").is_empty());
    }

    #[test]
    fn f_38_2_show_vacio_es_sin_nota() {
        assert_eq!(parse_note_show(""), None);
        assert_eq!(parse_note_show("\n  \n"), None);
        assert_eq!(parse_note_show("Revisado\n\n").as_deref(), Some("Revisado"));
    }

    #[test]
    fn f_38_4_parsea_y_ordena_el_log_de_notas() {
        let rec = |h: &str, d: &str, note: &str| {
            format!(
                "{h}\u{1f}{}\u{1f}asunto {h}\u{1f}Ana\u{1f}{d}\u{1f}{note}\u{1e}\n",
                &h[..7]
            )
        };
        let out = format!(
            "{}{}{}",
            rec(&"a".repeat(40), "2026-01-01T10:00:00+01:00", "vieja\n\n"),
            rec(
                &"b".repeat(40),
                "2026-03-01T10:00:00+00:00",
                "nueva\nlínea 2\n"
            ),
            rec(&"c".repeat(40), "2026-02-01T10:00:00+00:00", "\n"),
        );
        let notes = parse_notes_log(&out);
        assert_eq!(notes.len(), 2, "sin nota no se lista");
        assert_eq!(notes[0].hash, "b".repeat(40));
        assert_eq!(notes[0].note, "nueva\nlínea 2");
        assert_eq!(notes[0].short_hash, "bbbbbbb");
        assert_eq!(notes[1].summary, format!("asunto {}", "a".repeat(40)));
        assert_eq!(notes[1].author_name, "Ana");
    }
}
