//! F-11: historial de un archivo y blame.
//!
//! Los parsers viven en el dominio porque solo transforman texto estable de git en valores;
//! los adaptadores se limitan a invocar `git log --follow` y `git blame --line-porcelain`.

use chrono::{FixedOffset, SecondsFormat, TimeZone, Utc};

/// Un commit que tocó el archivo (o su historia anterior, si hubo renombrado).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHistoryEntry {
    pub hash: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601 (`%aI` de git).
    pub date: String,
    pub summary: String,
    /// `A`, `M`, `D`, `R`… del `--name-status` para este archivo.
    pub status: String,
    /// Ruta del archivo en ese commit (la nueva en un renombrado).
    pub path: String,
    /// Ruta anterior en un renombrado o copia.
    pub previous_path: Option<String>,
}

/// Autor de un bloque de blame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameCommit {
    pub hash: String,
    pub author_name: String,
    pub author_email: String,
    /// Fecha ISO 8601 derivada de `author-time`/`author-tz`.
    pub date: String,
    pub summary: String,
    /// Líneas aún sin commit (`0000000…` / «Not Committed Yet»).
    pub uncommitted: bool,
}

/// Línea atribuida a un commit en el blame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameLine {
    pub line_no: u32,
    pub text: String,
}

/// Líneas consecutivas del mismo commit, agrupadas para leer mejor el archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameGroup {
    pub commit: BlameCommit,
    pub lines: Vec<BlameLine>,
}

/// Resultado completo de un blame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlameReport {
    /// git considera binario el archivo (la salida contiene bytes NUL).
    pub binary: bool,
    pub groups: Vec<BlameGroup>,
    pub total_lines: u32,
}

const RECORD: char = '\x1e';
const UNIT: char = '\x1f';

/// Parsea la salida de `git log --follow --format=<campos> --name-status`.
///
/// Cada commit empieza por `\x1e`, seguido de campos separados por `\x1f` y, en una
/// línea posterior, el estado (`M`, `A`, `R083`, …) con sus rutas separadas por tabuladores.
pub fn parse_file_history(stdout: &str) -> Vec<FileHistoryEntry> {
    stdout
        .split(RECORD)
        .filter_map(|record| {
            let record = record.trim_start_matches(['\r', '\n']);
            let mut lines = record.lines();
            let header = lines.next()?.trim();
            if header.is_empty() {
                return None;
            }
            let fields: Vec<&str> = header.split(UNIT).collect();
            let field = |i: usize| {
                fields
                    .get(i)
                    .copied()
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            };
            let (status, path, previous_path) = match lines.find(|l| !l.trim().is_empty()) {
                Some(status_line) => {
                    let mut status_fields = status_line.split('\t');
                    let status = status_fields
                        .next()
                        .unwrap_or_default()
                        .chars()
                        .next()
                        .map(String::from)
                        .unwrap_or_else(|| "M".into());
                    let first = status_fields.next().map(str::to_string);
                    let second = status_fields.next().map(str::to_string);
                    if matches!(status.as_str(), "R" | "C") {
                        // `R083\ruta\u{a0}vieja\truta nueva`: la ruta del commit es la nueva y la
                        // anterior se conserva para la marca «renombrado desde…».
                        let previous_path = first.clone();
                        let path = second.or(first).unwrap_or_default();
                        (status, path, previous_path)
                    } else {
                        (status, first.unwrap_or_default(), None)
                    }
                }
                // Un commit filtrado por ruta siempre debería traer estado; si git no lo imprime,
                // sigue siendo un commit que tocó el archivo.
                None => ("M".into(), String::new(), None),
            };
            Some(FileHistoryEntry {
                hash: field(0),
                author_name: field(1),
                author_email: field(2),
                date: field(3),
                summary: field(4),
                status,
                path,
                previous_path,
            })
        })
        .filter(|entry| !entry.hash.is_empty())
        .collect()
}

/// Convierte `epoch` + `+HHMM` a ISO 8601 conservando el huso del autor.
fn blame_date(epoch: &str, tz: &str) -> String {
    let Some(seconds) = epoch.trim().parse::<i64>().ok() else {
        return String::new();
    };
    let Some(offset) = parse_tz(tz) else {
        return String::new();
    };
    let Some(utc) = Utc.timestamp_opt(seconds, 0).single() else {
        return String::new();
    };
    utc.with_timezone(&offset)
        .to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// `+0100`/`-0530` → offset fijo de chrono.
fn parse_tz(raw: &str) -> Option<FixedOffset> {
    let s = raw.trim();
    if s.len() != 5 {
        return None;
    }
    let sign = match s.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let hours: i32 = s.get(1..3)?.parse().ok()?;
    let minutes: i32 = s.get(3..5)?.parse().ok()?;
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

/// Parsea la salida de `git blame --line-porcelain`.
///
/// Un archivo binario se detecta por los bytes NUL que git incluye en el contenido: en ese
/// caso no se inventan líneas y se devuelve `binary = true` para que la UI lo explique.
pub fn parse_blame_porcelain(stdout: &str) -> BlameReport {
    if stdout.contains('\0') {
        return BlameReport {
            binary: true,
            ..Default::default()
        };
    }

    let mut groups: Vec<BlameGroup> = Vec::new();
    let mut current: Option<BlameCommit> = None;
    let mut meta = BlameMetadata::default();
    let mut total_lines = 0u32;

    for raw in stdout.lines() {
        if let Some(content) = raw.strip_prefix('\t') {
            let Some(commit) = &current else { continue };
            let Some(line_no) = meta.final_line else {
                continue;
            };
            let line = BlameLine {
                line_no,
                text: content.to_string(),
            };
            total_lines += 1;
            let append = groups.last().is_some_and(|group| {
                group.commit.hash == commit.hash
                    && group
                        .lines
                        .last()
                        .is_some_and(|previous| previous.line_no + 1 == line_no)
            });
            if append {
                groups.last_mut().expect("grupo existente").lines.push(line);
            } else {
                groups.push(BlameGroup {
                    commit: commit.clone(),
                    lines: vec![line],
                });
            }
            continue;
        }

        if let Some(header) = parse_blame_header(raw) {
            current = Some(BlameCommit {
                hash: header.hash,
                author_name: String::new(),
                author_email: String::new(),
                date: String::new(),
                summary: String::new(),
                uncommitted: false,
            });
            meta = BlameMetadata {
                final_line: Some(header.final_line),
                epoch: String::new(),
                tz: String::new(),
            };
            continue;
        }

        let Some(commit) = current.as_mut() else {
            continue;
        };
        if let Some(value) = raw.strip_prefix("author ") {
            commit.author_name = value.to_string();
        } else if let Some(value) = raw.strip_prefix("author-mail ") {
            commit.author_email = value
                .trim()
                .strip_prefix('<')
                .and_then(|v| v.strip_suffix('>'))
                .unwrap_or_else(|| value.trim())
                .to_string();
        } else if let Some(value) = raw.strip_prefix("author-time ") {
            meta.epoch = value.trim().to_string();
        } else if let Some(value) = raw.strip_prefix("author-tz ") {
            meta.tz = value.trim().to_string();
        } else if let Some(value) = raw.strip_prefix("summary ") {
            commit.summary = value.to_string();
        }
        if !meta.epoch.is_empty() && !meta.tz.is_empty() && commit.date.is_empty() {
            commit.date = blame_date(&meta.epoch, &meta.tz);
        }
        commit.uncommitted =
            is_uncommitted(&commit.hash) || commit.author_name == "Not Committed Yet";
    }

    BlameReport {
        binary: false,
        groups,
        total_lines,
    }
}

#[derive(Default)]
struct BlameMetadata {
    final_line: Option<u32>,
    epoch: String,
    tz: String,
}

struct BlameHeader {
    hash: String,
    final_line: u32,
}

/// Cabecera `<hash> <línea original> <línea final> [<n>]` de `--line-porcelain`.
fn parse_blame_header(line: &str) -> Option<BlameHeader> {
    let mut parts = line.split(' ');
    let hash = parts.next()?;
    if !(hash.len() == 40 || hash.len() == 64) || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let _original = parts.next()?;
    let final_line = parts.next()?.parse().ok()?;
    Some(BlameHeader {
        hash: hash.to_string(),
        final_line,
    })
}

fn is_uncommitted(hash: &str) -> bool {
    !hash.is_empty() && hash.chars().all(|c| c == '0')
}

#[cfg(test)]
mod tests {
    use super::*;

    const H1: &str = "1111111111111111111111111111111111111111";
    const H2: &str = "2222222222222222222222222222222222222222";

    #[test]
    fn f_11_parsea_historial_con_renombrado_y_fechas() {
        let out = format!(
            "\x1e{H2}\x1fAna\x1fana@x.com\x1f2026-12-01T10:00:00+01:00\x1frefactor: renombra\n\n\
             R083\ta b.txt\trenombrado ñ.txt\n\
             \x1e{H1}\x1fLuis\x1fluis@y.com\x1f2026-11-30T09:00:00Z\x1ffeat: inicial\n\n\
             A\ta b.txt\n"
        );
        assert_eq!(
            parse_file_history(&out),
            vec![
                FileHistoryEntry {
                    hash: H2.into(),
                    author_name: "Ana".into(),
                    author_email: "ana@x.com".into(),
                    date: "2026-12-01T10:00:00+01:00".into(),
                    summary: "refactor: renombra".into(),
                    status: "R".into(),
                    path: "renombrado ñ.txt".into(),
                    previous_path: Some("a b.txt".into()),
                },
                FileHistoryEntry {
                    hash: H1.into(),
                    author_name: "Luis".into(),
                    author_email: "luis@y.com".into(),
                    date: "2026-11-30T09:00:00Z".into(),
                    summary: "feat: inicial".into(),
                    status: "A".into(),
                    path: "a b.txt".into(),
                    previous_path: None,
                },
            ]
        );
    }

    #[test]
    fn f_11_descarta_registros_vacios_del_historial() {
        assert!(parse_file_history("\x1e\n\x1e   \n").is_empty());
    }

    #[test]
    fn f_11_sin_estado_de_archivo_conserva_el_commit() {
        let out =
            format!("\x1e{H1}\x1fAna\x1fana@x.com\x1f2026-11-30T09:00:00Z\x1ffeat: inicial\n");
        let entries = parse_file_history(&out);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].status, "M");
        assert_eq!(entries[0].previous_path, None);
    }

    fn porcelain(records: &[(String, u32, &str, i64, &str)]) -> String {
        let mut out = String::new();
        for (hash, line_no, author, epoch, text) in records {
            out.push_str(&format!("{hash} 1 {line_no}\n"));
            out.push_str(&format!("author {author}\n"));
            out.push_str(&format!("author-mail <{}@x.com>\n", author.to_lowercase()));
            out.push_str(&format!("author-time {epoch}\n"));
            out.push_str("author-tz +0000\n");
            out.push_str("summary feat: hola\n");
            out.push_str("filename archivo.txt\n");
            out.push('\t');
            out.push_str(text);
            out.push('\n');
        }
        out
    }

    #[test]
    fn f_11_agrupa_lineas_consecutivas_y_conserva_autor_fecha_y_numero() {
        let out = porcelain(&[
            (H1.into(), 1, "Ana", 0, "uno"),
            (H1.into(), 2, "Ana", 0, "dos"),
            (H2.into(), 3, "Luis", 3600, "tres"),
        ]);
        let report = parse_blame_porcelain(&out);
        assert!(!report.binary);
        assert_eq!(report.total_lines, 3);
        assert_eq!(report.groups.len(), 2);
        let first = &report.groups[0];
        assert_eq!(first.commit.hash, H1);
        assert_eq!(first.commit.author_name, "Ana");
        assert_eq!(first.commit.author_email, "ana@x.com");
        assert_eq!(first.commit.date, "1970-01-01T00:00:00Z");
        assert_eq!(
            first.lines,
            vec![
                BlameLine {
                    line_no: 1,
                    text: "uno".into()
                },
                BlameLine {
                    line_no: 2,
                    text: "dos".into()
                },
            ]
        );
        let second = &report.groups[1];
        assert_eq!(second.commit.author_name, "Luis");
        assert_eq!(second.commit.date, "1970-01-01T01:00:00Z");
        assert_eq!(second.lines[0].line_no, 3);
    }

    #[test]
    fn f_11_no_agrupa_el_mismo_commit_si_las_lineas_no_son_consecutivas() {
        let out = porcelain(&[
            (H1.into(), 1, "Ana", 0, "uno"),
            (H2.into(), 2, "Luis", 0, "dos"),
            (H1.into(), 3, "Ana", 0, "tres"),
        ]);
        assert_eq!(parse_blame_porcelain(&out).groups.len(), 3);
    }

    #[test]
    fn f_11_conserva_lineas_vacias_y_la_ultima_sin_salto_final() {
        let out = format!(
            "{H1} 1 1 1\nauthor Ana\nauthor-mail <ana@x.com>\nauthor-time 0\nauthor-tz +0000\nsummary x\n\t\n{H1} 2 2 1\nauthor Ana\nauthor-mail <ana@x.com>\nauthor-time 0\nauthor-tz +0000\nsummary x\n\tultima"
        );
        let report = parse_blame_porcelain(&out);
        assert_eq!(report.total_lines, 2);
        assert_eq!(report.groups[0].lines[0].text, "");
        assert_eq!(report.groups[0].lines[1].text, "ultima");
    }

    #[test]
    fn f_11_marca_las_lineas_sin_commit() {
        let zeros = "0000000000000000000000000000000000000000";
        let out = porcelain(&[(zeros.into(), 1, "Not Committed Yet", 0, "borrador")]);
        let report = parse_blame_porcelain(&out);
        assert!(report.groups[0].commit.uncommitted);
    }

    #[test]
    fn f_11_un_archivo_binario_no_produce_lineas() {
        let out = format!(
            "{H1} 1 1 1\nauthor Ana\nauthor-mail <ana@x.com>\nauthor-time 0\nauthor-tz +0000\nsummary x\nfilename b.bin\n\t\u{0}\u{1}\u{2}"
        );
        let report = parse_blame_porcelain(&out);
        assert!(report.binary);
        assert!(report.groups.is_empty());
        assert_eq!(report.total_lines, 0);
    }

    #[test]
    fn f_11_sin_salida_devuelve_un_blame_vacio() {
        assert_eq!(parse_blame_porcelain(""), BlameReport::default());
    }
}
