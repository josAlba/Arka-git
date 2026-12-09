//! F-38: lógica pura de «Archivar» y «Notas de commit» (se prueba en nativo).

use arka_contract::{ArchiveFormatDto, CommitNoteDto};

/// Comillas de shell solo para mostrar el comando equivalente (la app nunca usa un shell).
fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".into();
    }
    let safe = value.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(c, '-' | '_' | '/' | '.' | ':' | '@' | '%' | '+' | '=')
    });
    if safe {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

/// Extensión canónica del formato.
pub fn archive_extension(format: ArchiveFormatDto) -> &'static str {
    match format {
        ArchiveFormatDto::Zip => ".zip",
        ArchiveFormatDto::TarGz => ".tar.gz",
    }
}

/// Quita la extensión de cualquiera de los formatos (para cambiar de formato sin duplicarla).
pub fn strip_archive_extension(name: &str) -> &str {
    let lower = name.to_lowercase();
    for ext in [".tar.gz", ".tgz", ".zip"] {
        if lower.ends_with(ext) {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

/// Nombre sugerido `<repo>-<ref>.<ext>` sin barras ni espacios.
pub fn suggest_archive_name(repo_name: &str, reference: &str, format: ArchiveFormatDto) -> String {
    let clean = |s: &str| {
        s.trim()
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':') || c.is_whitespace() {
                    '-'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim_matches(['-', '.'])
            .to_string()
    };
    let parts: Vec<String> = [clean(repo_name), clean(reference)]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    let base = if parts.is_empty() {
        "archive".to_string()
    } else {
        parts.join("-")
    };
    format!("{base}{}", archive_extension(format))
}

/// Cambia la extensión de un nombre al nuevo formato.
pub fn rename_for_format(name: &str, format: ArchiveFormatDto) -> String {
    let base = strip_archive_extension(name.trim());
    format!("{base}{}", archive_extension(format))
}

/// Patrones de exclusión escritos uno por línea o separados por comas.
pub fn parse_excludes(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in text
        .split(['\n', ','])
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        if !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    out
}

/// Comando equivalente para el resumen del wizard (orientativo; la app no usa un shell).
pub fn archive_command(
    reference: &str,
    format: ArchiveFormatDto,
    prefix: &str,
    output: &str,
    excludes: &[String],
) -> String {
    let fmt = match format {
        ArchiveFormatDto::Zip => "zip",
        ArchiveFormatDto::TarGz => "tar.gz",
    };
    let mut cmd = format!("git archive --format={fmt}");
    let prefix = prefix.trim().trim_matches('/');
    if !prefix.is_empty() {
        cmd.push_str(&format!(" --prefix={}", shell_quote(&format!("{prefix}/"))));
    }
    cmd.push_str(&format!(
        " -o {} {}",
        shell_quote(output),
        shell_quote(reference)
    ));
    if !excludes.is_empty() {
        cmd.push_str(" -- .");
        for e in excludes {
            cmd.push_str(&format!(" {}", shell_quote(&format!(":(exclude){e}"))));
        }
    }
    cmd
}

/// Une carpeta y nombre con el separador que ya usa la carpeta.
pub fn join_path(dir: &str, name: &str) -> String {
    let sep = if dir.contains('\\') && !dir.contains('/') {
        '\\'
    } else {
        '/'
    };
    let dir = dir.trim_end_matches(['/', '\\']);
    format!("{dir}{sep}{name}")
}

/// Filtro del listado de notas: texto de la nota, asunto, autor o prefijo del hash.
pub fn filter_notes(notes: &[CommitNoteDto], query: &str) -> Vec<CommitNoteDto> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return notes.to_vec();
    }
    notes
        .iter()
        .filter(|n| {
            n.note.to_lowercase().contains(&q)
                || n.summary.to_lowercase().contains(&q)
                || n.author_name.to_lowercase().contains(&q)
                || n.hash.starts_with(&q)
        })
        .cloned()
        .collect()
}

/// Primera línea de la nota, recortada a `max` caracteres.
pub fn note_preview(note: &str, max: usize) -> String {
    let first = note
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    if first.chars().count() <= max {
        first.to_string()
    } else {
        let cut: String = first.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Comando de «Publicar notas».
pub fn push_notes_command(remote: &str) -> String {
    format!(
        "git push {} 'refs/notes/*:refs/notes/*'",
        shell_quote(remote)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(hash: &str, summary: &str, author: &str, text: &str) -> CommitNoteDto {
        CommitNoteDto {
            hash: hash.into(),
            short_hash: hash.chars().take(7).collect(),
            summary: summary.into(),
            author_name: author.into(),
            date: "2026-01-01T00:00:00+00:00".into(),
            note: text.into(),
        }
    }

    #[test]
    fn f_38_1_sugiere_nombre_y_cambia_extension_con_el_formato() {
        assert_eq!(
            suggest_archive_name("arka", "feature/x", ArchiveFormatDto::Zip),
            "arka-feature-x.zip"
        );
        assert_eq!(
            suggest_archive_name("", "", ArchiveFormatDto::TarGz),
            "archive.tar.gz"
        );
        assert_eq!(
            rename_for_format("arka-main.zip", ArchiveFormatDto::TarGz),
            "arka-main.tar.gz"
        );
        assert_eq!(rename_for_format("a.tgz", ArchiveFormatDto::Zip), "a.zip");
        assert_eq!(rename_for_format("a", ArchiveFormatDto::Zip), "a.zip");
    }

    #[test]
    fn f_38_1_exclusiones_por_linea_o_coma_sin_duplicados() {
        assert_eq!(
            parse_excludes("target/\n *.log , target/\n\n"),
            vec!["target/", "*.log"]
        );
        assert!(parse_excludes("  ").is_empty());
    }

    #[test]
    fn f_38_1_comando_del_resumen() {
        let cmd = archive_command(
            "main",
            ArchiveFormatDto::TarGz,
            "app/",
            "/tmp/a b.tar.gz",
            &["target".into()],
        );
        assert_eq!(
            cmd,
            "git archive --format=tar.gz --prefix=app/ -o '/tmp/a b.tar.gz' main -- . ':(exclude)target'"
        );
        let plain = archive_command("v1", ArchiveFormatDto::Zip, "", "/o/v1.zip", &[]);
        assert_eq!(plain, "git archive --format=zip -o /o/v1.zip v1");
    }

    #[test]
    fn f_38_1_une_carpeta_y_nombre() {
        assert_eq!(join_path("/home/ana/", "a.zip"), "/home/ana/a.zip");
        assert_eq!(
            join_path("C:\\Users\\ana", "a.zip"),
            "C:\\Users\\ana\\a.zip"
        );
    }

    #[test]
    fn f_38_4_busca_en_nota_asunto_autor_y_hash() {
        let notes = vec![
            note("abc1234", "feat: login", "Ana", "Revisado por QA"),
            note("def5678", "fix: bug", "Luis", "Pendiente de despliegue"),
        ];
        assert_eq!(filter_notes(&notes, "").len(), 2);
        assert_eq!(filter_notes(&notes, "qa")[0].hash, "abc1234");
        assert_eq!(filter_notes(&notes, "LUIS")[0].hash, "def5678");
        assert_eq!(filter_notes(&notes, "def5")[0].hash, "def5678");
        assert_eq!(filter_notes(&notes, "login")[0].hash, "abc1234");
        assert!(filter_notes(&notes, "nada").is_empty());
    }

    #[test]
    fn f_38_4_vista_previa_de_la_primera_linea() {
        assert_eq!(note_preview("\n  hola\nadiós", 20), "hola");
        assert_eq!(note_preview("abcdefghij", 5), "abcd…");
        assert_eq!(note_preview("", 5), "");
    }

    #[test]
    fn f_38_5_comando_de_publicar_notas() {
        assert_eq!(
            push_notes_command("origin"),
            "git push origin 'refs/notes/*:refs/notes/*'"
        );
    }
}
