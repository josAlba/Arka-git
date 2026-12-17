//! F-30: comparación de dos refs (ahead/behind, merge base y commits exclusivos).
//!
//! Lógica pura a partir de la salida de `git rev-list --left-right --count base...comparada`,
//! `git merge-base base comparada` y `git log --left-right base...comparada`.

use arka_contract::{CommitFileDto, CompareCommitDto, CompareStateDto, RefsComparisonDto};

use crate::shared::{AppResult, fail};

/// Formato de `git log --left-right --name-only` que entiende [`parse_compare_log`].
///
/// Cada registro empieza con `0x1e`; `%m` es `<` (solo en la base) o `>` (solo en la comparada).
pub const COMPARE_LOG_FORMAT: &str = "%x1e%m%x1f%H%x1f%h%x1f%an%x1f%ae%x1f%aI%x1f%s";

/// Máximo de commits por lado que se devuelven a la UI.
pub const COMPARE_COMMIT_LIMIT: usize = 500;

/// Recuento de `rev-list --left-right --count base...comparada`: `(behind, ahead)`.
///
/// La columna izquierda son los commits que solo tiene la base y la derecha los que solo tiene
/// la comparada.
pub fn parse_left_right_count(stdout: &str) -> AppResult<(u32, u32)> {
    let mut parts = stdout.split_whitespace().map(str::parse::<u32>);
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Ok(left)), Some(Ok(right)), None) => Ok((left, right)),
        _ => fail(
            "compare.unexpected-output",
            format!("Salida inesperada de git rev-list: {}", stdout.trim()),
        ),
    }
}

/// Hash de `git merge-base`; `None` si no hay ancestro común (salida vacía).
pub fn parse_merge_base(stdout: &str) -> Option<String> {
    let line = stdout.lines().next()?.trim();
    let valid = line.len() >= 7 && line.chars().all(|c| c.is_ascii_hexdigit());
    valid.then(|| line.to_string())
}

/// Estado de la comparación a partir de los commits exclusivos de cada lado.
pub fn compare_state(ahead: u32, behind: u32) -> CompareStateDto {
    match (ahead, behind) {
        (0, 0) => CompareStateDto::Identical,
        (_, 0) => CompareStateDto::FastForward,
        (0, _) => CompareStateDto::Behind,
        _ => CompareStateDto::Diverged,
    }
}

/// Commits exclusivos de cada lado: `(solo en la base, solo en la comparada)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompareLog {
    pub base_only: Vec<CompareCommitDto>,
    pub compared_only: Vec<CompareCommitDto>,
}

/// Interpreta `git log --left-right --name-only -z --format=COMPARE_LOG_FORMAT base...comparada`.
///
/// Con `-z` (#415) la cabecera termina en `NUL` y cada ruta va tal cual, terminada en `NUL`
/// (sin comillas ni escapes, aunque tenga espacios, tildes o saltos de línea). Se acepta
/// también la salida sin `-z` (una ruta por línea).
pub fn parse_compare_log(stdout: &str) -> CompareLog {
    let mut log = CompareLog::default();
    for record in stdout.split('\x1e').filter(|r| !r.trim().is_empty()) {
        let (header, rest) = match record.find(['\0', '\n']) {
            Some(i) => (&record[..i], &record[i + 1..]),
            None => (record, ""),
        };
        let files: Vec<String> = if record.contains('\0') {
            rest.strip_prefix('\n')
                .unwrap_or(rest)
                .split('\0')
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect()
        } else {
            rest.lines()
                .map(str::trim_end)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        };
        let fields: Vec<&str> = header.split('\x1f').collect();
        if fields.len() < 7 {
            continue;
        }
        let commit = CompareCommitDto {
            hash: fields[1].to_string(),
            short_hash: fields[2].to_string(),
            author_name: fields[3].to_string(),
            author_email: fields[4].to_string(),
            date: fields[5].to_string(),
            // El asunto puede contener 0x1f: se recompone con el resto de campos.
            summary: fields[6..].join("\x1f"),
            files,
        };
        match fields[0] {
            "<" => log.base_only.push(commit),
            ">" => log.compared_only.push(commit),
            _ => {}
        }
    }
    log
}

/// Datos crudos de una comparación ya leídos de git.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComparisonParts {
    pub base: String,
    pub compared: String,
    pub base_hash: String,
    pub compared_hash: String,
    /// Salida de `rev-list --left-right --count`.
    pub counts: String,
    /// Salida de `merge-base` (vacía si no hay ancestro común).
    pub merge_base: String,
    /// Salida de `log --left-right` (ver [`COMPARE_LOG_FORMAT`]).
    pub log: String,
    /// Diff agregado desde el merge base hasta la comparada.
    pub files: Vec<CommitFileDto>,
    /// Rutas que cambió la base desde el merge base.
    pub base_paths: Vec<String>,
}

/// Une recuentos, merge base, commits y archivos en el DTO de la vista.
pub fn build_comparison(parts: ComparisonParts) -> AppResult<RefsComparisonDto> {
    let identical = parts.base_hash == parts.compared_hash;
    let (behind, ahead) = if identical {
        (0, 0)
    } else {
        parse_left_right_count(&parts.counts)?
    };
    let merge_base = if identical {
        Some(parts.base_hash.clone())
    } else {
        parse_merge_base(&parts.merge_base)
    };
    let mut log = if identical {
        CompareLog::default()
    } else {
        parse_compare_log(&parts.log)
    };
    let truncated = log.base_only.len() > COMPARE_COMMIT_LIMIT
        || log.compared_only.len() > COMPARE_COMMIT_LIMIT
        || (log.compared_only.len() as u64) < u64::from(ahead)
        || (log.base_only.len() as u64) < u64::from(behind);
    log.base_only.truncate(COMPARE_COMMIT_LIMIT);
    log.compared_only.truncate(COMPARE_COMMIT_LIMIT);
    let mut base_paths = if identical {
        Vec::new()
    } else {
        parts.base_paths
    };
    base_paths.sort();
    base_paths.dedup();
    Ok(RefsComparisonDto {
        base: parts.base,
        compared: parts.compared,
        base_hash: parts.base_hash,
        compared_hash: parts.compared_hash,
        merge_base,
        ahead,
        behind,
        state: compare_state(ahead, behind),
        ahead_commits: log.compared_only,
        behind_commits: log.base_only,
        files: if identical { Vec::new() } else { parts.files },
        base_paths,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: &str = "1111111111111111111111111111111111111111";

    fn record(mark: &str, hash: &str, author: &str, summary: &str, files: &[&str]) -> String {
        let mut out = format!(
            "\x1e{mark}\x1f{hash}\x1f{}\x1f{author}\x1f{author}@x.com\x1f2026-01-02T10:00:00+01:00\x1f{summary}\n",
            &hash[..7]
        );
        if !files.is_empty() {
            out.push('\n');
            for f in files {
                out.push_str(f);
                out.push('\n');
            }
        }
        out
    }

    #[test]
    fn el_recuento_izquierda_derecha_es_behind_y_ahead() {
        assert_eq!(parse_left_right_count("3\t5\n").unwrap(), (3, 5));
        assert_eq!(parse_left_right_count("0 0").unwrap(), (0, 0));
    }

    #[test]
    fn un_recuento_ilegible_falla_con_codigo_estable() {
        for bad in ["", "3", "a\tb", "1\t2\t3"] {
            assert_eq!(
                parse_left_right_count(bad).unwrap_err().code,
                "compare.unexpected-output",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn el_merge_base_es_la_primera_linea_si_es_un_hash() {
        assert_eq!(parse_merge_base(&format!("{MB}\n")), Some(MB.to_string()));
        assert_eq!(parse_merge_base(""), None);
        assert_eq!(parse_merge_base("fatal: algo\n"), None);
    }

    #[test]
    fn el_estado_sale_de_ahead_y_behind() {
        assert_eq!(compare_state(0, 0), CompareStateDto::Identical);
        assert_eq!(compare_state(2, 0), CompareStateDto::FastForward);
        assert_eq!(compare_state(0, 4), CompareStateDto::Behind);
        assert_eq!(compare_state(1, 1), CompareStateDto::Diverged);
    }

    #[test]
    fn el_log_reparte_los_commits_por_lado_con_sus_archivos() {
        let out = [
            record(
                ">",
                "aaaaaaaaaa",
                "Ana",
                "feat: x",
                &["src/a.rs", "README.md"],
            ),
            record("<", "bbbbbbbbbb", "Luis", "fix: y", &["src/b.rs"]),
            record(">", "cccccccccc", "Luis", "merge", &[]),
        ]
        .concat();
        let log = parse_compare_log(&out);
        assert_eq!(log.compared_only.len(), 2);
        assert_eq!(log.base_only.len(), 1);
        let first = &log.compared_only[0];
        assert_eq!(first.hash, "aaaaaaaaaa");
        assert_eq!(first.short_hash, "aaaaaaa");
        assert_eq!(first.author_name, "Ana");
        assert_eq!(first.author_email, "Ana@x.com");
        assert_eq!(first.date, "2026-01-02T10:00:00+01:00");
        assert_eq!(first.summary, "feat: x");
        assert_eq!(first.files, vec!["src/a.rs", "README.md"]);
        assert!(log.compared_only[1].files.is_empty());
        assert_eq!(log.base_only[0].files, vec!["src/b.rs"]);
    }

    /// #415 (auditoría, hallazgo 4): con `-z` las rutas llegan sin comillas ni recortes.
    #[test]
    fn audit_415_el_log_con_z_conserva_rutas_raras() {
        let raros = [
            " lead.txt ",
            "comillas \"x\".rs",
            "tildes ñ.md",
            "salto\nlinea.rs",
        ];
        let header = |mark: &str, hash: &str| {
            format!(
                "\x1e{mark}\x1f{hash}\x1f{}\x1fAna\x1fa@x\x1f2026-01-02T10:00:00+01:00\x1ffeat: z\0",
                &hash[..7]
            )
        };
        let mut out = header(">", "aaaaaaaaaa");
        out.push('\n');
        for f in raros {
            out.push_str(f);
            out.push('\0');
        }
        out.push_str(&header("<", "bbbbbbbbbb"));
        out.push_str("\nsrc/b.rs\0");
        out.push_str(&header(">", "cccccccccc"));
        let log = parse_compare_log(&out);
        assert_eq!(log.compared_only.len(), 2);
        assert_eq!(log.compared_only[0].summary, "feat: z");
        assert_eq!(log.compared_only[0].files, raros);
        assert!(log.compared_only[1].files.is_empty());
        assert_eq!(log.base_only[0].files, ["src/b.rs"]);
    }

    #[test]
    fn el_log_ignora_registros_incompletos_y_marcas_desconocidas() {
        let out = format!(
            "\x1e>\x1fsolo-dos\n{}",
            record("-", "dddddddddd", "Ana", "frontera", &[])
        );
        assert_eq!(parse_compare_log(&out), CompareLog::default());
    }

    fn parts() -> ComparisonParts {
        ComparisonParts {
            base: "main".into(),
            compared: "feature/x".into(),
            base_hash: "b".repeat(40),
            compared_hash: "c".repeat(40),
            counts: "1\t2\n".into(),
            merge_base: format!("{MB}\n"),
            log: [
                record(">", "aaaaaaaaaa", "Ana", "feat: x", &["src/a.rs"]),
                record(">", "eeeeeeeeee", "Ana", "feat: z", &["src/c.rs"]),
                record("<", "bbbbbbbbbb", "Luis", "fix: y", &["src/a.rs"]),
            ]
            .concat(),
            files: vec![CommitFileDto {
                path: "src/a.rs".into(),
                original_path: None,
                status: "M".into(),
                additions: 3,
                deletions: 1,
            }],
            base_paths: vec!["src/a.rs".into(), "src/a.rs".into()],
        }
    }

    #[test]
    fn comparar_una_rama_divergida_da_merge_base_y_commits_de_cada_lado() {
        let dto = build_comparison(parts()).unwrap();
        assert_eq!(dto.state, CompareStateDto::Diverged);
        assert_eq!((dto.ahead, dto.behind), (2, 1));
        assert_eq!(dto.merge_base.as_deref(), Some(MB));
        assert_eq!(dto.ahead_commits.len(), 2);
        assert_eq!(dto.behind_commits[0].summary, "fix: y");
        assert_eq!(dto.files.len(), 1);
        assert_eq!(dto.base_paths, vec!["src/a.rs"]);
        assert!(!dto.truncated);
    }

    #[test]
    fn sin_commits_en_la_base_es_fast_forward() {
        let mut p = parts();
        p.counts = "0\t2".into();
        p.log = record(">", "aaaaaaaaaa", "Ana", "feat: x", &[]).repeat(2);
        p.base_paths.clear();
        let dto = build_comparison(p).unwrap();
        assert_eq!(dto.state, CompareStateDto::FastForward);
        assert!(dto.behind_commits.is_empty());
    }

    #[test]
    fn el_mismo_commit_es_iguales_sin_archivos_ni_commits() {
        let mut p = parts();
        p.compared_hash = p.base_hash.clone();
        p.counts = String::new();
        let dto = build_comparison(p).unwrap();
        assert_eq!(dto.state, CompareStateDto::Identical);
        assert_eq!((dto.ahead, dto.behind), (0, 0));
        assert_eq!(dto.merge_base, Some(dto.base_hash.clone()));
        assert!(dto.files.is_empty() && dto.ahead_commits.is_empty());
        assert!(dto.base_paths.is_empty());
    }

    #[test]
    fn historias_sin_ancestro_comun_no_tienen_merge_base() {
        let mut p = parts();
        p.merge_base = String::new();
        let dto = build_comparison(p).unwrap();
        assert_eq!(dto.merge_base, None);
        assert_eq!(dto.state, CompareStateDto::Diverged);
    }

    #[test]
    fn se_marca_recortado_si_hay_mas_commits_de_los_listados() {
        let mut p = parts();
        p.counts = "1\t900".into();
        let dto = build_comparison(p).unwrap();
        assert!(dto.truncated);
        let mut p = parts();
        p.counts = format!("0\t{}", COMPARE_COMMIT_LIMIT + 1);
        p.log = record(">", "aaaaaaaaaa", "Ana", "x", &[]).repeat(COMPARE_COMMIT_LIMIT + 1);
        let dto = build_comparison(p).unwrap();
        assert_eq!(dto.ahead_commits.len(), COMPARE_COMMIT_LIMIT);
        assert!(dto.truncated);
    }

    #[test]
    fn un_recuento_ilegible_propaga_el_error() {
        let mut p = parts();
        p.counts = "basura".into();
        assert_eq!(
            build_comparison(p).unwrap_err().code,
            "compare.unexpected-output"
        );
    }
}
