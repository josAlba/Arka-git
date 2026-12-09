//! F-35: bisect guiado. Interpreta `git bisect log`, el rango pendiente y estima los pasos.
//!
//! Sin E/S: el adaptador devuelve las salidas crudas de git y aquí se construye el estado.

use arka_contract::{BisectCommitDto, BisectLogEntryDto, BisectStateDto, BisectVerdictDto};

/// Formato de `git log` para commits del bisect: hash, hash corto, autor, fecha y asunto.
pub const BISECT_LOG_FORMAT: &str = "%H%x1f%h%x1f%an%x1f%aI%x1f%s";

/// Máximo de commits del rango pendiente que se devuelven a la UI.
pub const BISECT_PENDING_LIMIT: usize = 500;

/// Interpreta líneas en [`BISECT_LOG_FORMAT`].
pub fn parse_bisect_commits(stdout: &str) -> Vec<BisectCommitDto> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(5, '\x1f');
            let hash = parts.next()?.trim();
            if hash.is_empty() {
                return None;
            }
            Some(BisectCommitDto {
                hash: hash.to_string(),
                short_hash: parts.next()?.to_string(),
                author_name: parts.next()?.to_string(),
                date: parts.next()?.to_string(),
                summary: parts.next().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// Registro interpretado de `git bisect log`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BisectLog {
    pub entries: Vec<BisectLogEntryDto>,
    pub good: Vec<String>,
    /// Último commit marcado como malo.
    pub bad: Option<String>,
    pub skipped: Vec<String>,
    pub first_bad: Option<String>,
    pub possible_first_bad: Vec<String>,
}

/// `[hash] asunto` de los comentarios del log.
fn bracketed(rest: &str) -> Option<(String, String)> {
    let rest = rest.trim().strip_prefix('[')?;
    let (hash, summary) = rest.split_once(']')?;
    let hash = hash.trim();
    (!hash.is_empty()).then(|| (hash.to_string(), summary.trim().to_string()))
}

/// Resto tras `<prefijo><término> commit:`; git >= 2.54 entrecomilla el término (`'bad'`).
fn first_bad_comment<'a>(comment: &'a str, prefix: &str) -> Option<&'a str> {
    let (term, rest) = comment.strip_prefix(prefix)?.split_once(" commit:")?;
    let term = term.trim_matches('\'');
    (!term.is_empty() && !term.contains(char::is_whitespace)).then_some(rest)
}

fn verdict_of(term: &str) -> Option<BisectVerdictDto> {
    match term {
        "good" | "old" => Some(BisectVerdictDto::Good),
        "bad" | "new" => Some(BisectVerdictDto::Bad),
        "skip" => Some(BisectVerdictDto::Skip),
        _ => None,
    }
}

/// Interpreta `git bisect log` a partir de sus comentarios (`# good: [hash] asunto`).
pub fn parse_bisect_log(stdout: &str) -> BisectLog {
    let mut log = BisectLog::default();
    for line in stdout.lines() {
        let Some(comment) = line.trim().strip_prefix('#') else {
            continue;
        };
        let comment = comment.trim();
        if let Some(rest) = first_bad_comment(comment, "first ") {
            log.first_bad = bracketed(rest).map(|(h, _)| h);
            continue;
        }
        if let Some(rest) = first_bad_comment(comment, "possible first ") {
            if let Some((h, _)) = bracketed(rest) {
                log.possible_first_bad.push(h);
            }
            continue;
        }
        let Some((term, rest)) = comment.split_once(':') else {
            continue;
        };
        let (Some(verdict), Some((hash, summary))) = (verdict_of(term.trim()), bracketed(rest))
        else {
            continue;
        };
        match verdict {
            BisectVerdictDto::Good => log.good.push(hash.clone()),
            BisectVerdictDto::Bad => log.bad = Some(hash.clone()),
            BisectVerdictDto::Skip => log.skipped.push(hash.clone()),
        }
        log.entries.push(BisectLogEntryDto {
            verdict,
            hash,
            summary,
        });
    }
    log
}

/// Pasos que estima git tras el actual (`estimate_bisect_steps` de `bisect.c`).
fn git_estimate(all: u32) -> u32 {
    if all < 3 {
        return 0;
    }
    let n = 31 - all.leading_zeros();
    let e = 1u32 << n;
    let x = all - e;
    if e < 3 * x { n } else { n - 1 }
}

/// Pasos que quedan, incluido el actual, con `candidates` commits sin decidir.
pub fn estimate_steps(candidates: u32) -> u32 {
    if candidates == 0 {
        0
    } else {
        git_estimate(candidates + 1) + 1
    }
}

/// Salidas de git con las que se construye el estado.
#[derive(Debug, Clone, Default)]
pub struct BisectParts {
    /// Salida de `git bisect log`.
    pub log: String,
    pub original_head: Option<String>,
    /// HEAD en [`BISECT_LOG_FORMAT`].
    pub head: String,
    /// `git log <malo> --not <buenos>` en [`BISECT_LOG_FORMAT`].
    pub range: String,
    /// Primer commit malo en [`BISECT_LOG_FORMAT`], si se conoce.
    pub first_bad: String,
}

/// Estado del bisect en curso.
pub fn build_bisect_state(parts: BisectParts) -> BisectStateDto {
    let log = parse_bisect_log(&parts.log);
    let first_bad = parse_bisect_commits(&parts.first_bad)
        .into_iter()
        .next()
        .filter(|c| log.first_bad.as_deref() == Some(c.hash.as_str()));
    let finished = log.first_bad.is_some() || !log.possible_first_bad.is_empty();
    let mut pending: Vec<BisectCommitDto> = parse_bisect_commits(&parts.range)
        .into_iter()
        .filter(|c| log.bad.as_deref() != Some(c.hash.as_str()) && !log.skipped.contains(&c.hash))
        .collect();
    if finished || log.bad.is_none() || log.good.is_empty() {
        pending.clear();
    }
    let remaining = pending.len() as u32;
    let truncated = pending.len() > BISECT_PENDING_LIMIT;
    pending.truncate(BISECT_PENDING_LIMIT);
    let current = (!finished)
        .then(|| parse_bisect_commits(&parts.head).into_iter().next())
        .flatten();
    BisectStateDto {
        active: true,
        original_head: parts
            .original_head
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty()),
        current,
        bad: log.bad,
        good: log.good,
        pending,
        remaining,
        steps: estimate_steps(remaining),
        first_bad,
        possible_first_bad: log.possible_first_bad,
        log: log.entries,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
git bisect start 'HEAD' 'HEAD~7'
# status: waiting for both good and bad commits
# bad: [8888888888888888888888888888888888888888] c8: rompe algo
git bisect bad 8888888888888888888888888888888888888888
# status: waiting for good commit(s), bad commit known
# good: [1111111111111111111111111111111111111111] c1
git bisect good 1111111111111111111111111111111111111111
# skip: [4444444444444444444444444444444444444444] c4
git bisect skip 4444444444444444444444444444444444444444
# bad: [6666666666666666666666666666666666666666] c6
git bisect bad 6666666666666666666666666666666666666666
";

    fn line(hash: &str, summary: &str) -> String {
        format!(
            "{hash}\x1f{}\x1fAna\x1f2026-01-01T00:00:00+00:00\x1f{summary}\n",
            &hash[..7]
        )
    }

    #[test]
    fn f_35_interpreta_las_decisiones_del_log() {
        let log = parse_bisect_log(LOG);
        assert_eq!(log.entries.len(), 4);
        assert_eq!(log.entries[0].verdict, BisectVerdictDto::Bad);
        assert_eq!(log.entries[0].summary, "c8: rompe algo");
        assert_eq!(log.entries[2].verdict, BisectVerdictDto::Skip);
        assert_eq!(log.good, vec!["1".repeat(40)]);
        assert_eq!(log.bad.as_deref(), Some("6".repeat(40).as_str()));
        assert_eq!(log.skipped, vec!["4".repeat(40)]);
        assert_eq!(log.first_bad, None);
    }

    #[test]
    fn f_35_detecta_el_primer_commit_malo_y_los_posibles() {
        let done = format!("{LOG}# first bad commit: [{}] c5\n", "5".repeat(40));
        assert_eq!(
            parse_bisect_log(&done).first_bad.as_deref(),
            Some("5".repeat(40).as_str())
        );
        let skipped = format!(
            "{LOG}# only skipped commits left to test\n# possible first bad commit: [{}] c5\n# possible first bad commit: [{}] c4\n",
            "5".repeat(40),
            "4".repeat(40)
        );
        assert_eq!(parse_bisect_log(&skipped).possible_first_bad.len(), 2);
    }

    #[test]
    fn f_35_git_reciente_entrecomilla_el_termino_del_primer_malo() {
        // git >= 2.54 escribe `# first 'bad' commit:` y `# possible first 'bad' commit:`.
        let done = format!("{LOG}# first 'bad' commit: [{}] c5\n", "5".repeat(40));
        assert_eq!(
            parse_bisect_log(&done).first_bad.as_deref(),
            Some("5".repeat(40).as_str())
        );
        let skipped = format!(
            "{LOG}# only skipped commits left to test\n# possible first 'bad' commit: [{}] c5\n# possible first 'bad' commit: [{}] c4\n",
            "5".repeat(40),
            "4".repeat(40)
        );
        let log = parse_bisect_log(&skipped);
        assert_eq!(log.possible_first_bad.len(), 2);
        assert_eq!(log.first_bad, None);
    }

    #[test]
    fn f_35_terminos_alternativos_old_new() {
        let log = parse_bisect_log("# new: [aaa] x\n# old: [bbb] y\n");
        assert_eq!(log.bad.as_deref(), Some("aaa"));
        assert_eq!(log.good, vec!["bbb".to_string()]);
    }

    #[test]
    fn f_35_estima_los_pasos_como_git() {
        assert_eq!(estimate_steps(0), 0);
        assert_eq!(estimate_steps(1), 1);
        assert_eq!(estimate_steps(2), 2);
        // 7 commits en el rango (6 candidatos + el malo): git dice «roughly 2 steps» tras el actual.
        assert_eq!(estimate_steps(6), 3);
        assert_eq!(git_estimate(1024), 9);
        assert_eq!(git_estimate(1000), 9);
        assert_eq!(git_estimate(1500), 10);
    }

    #[test]
    fn f_35_estado_en_curso_sin_el_malo_ni_los_saltados() {
        let range = [
            line(&"6".repeat(40), "c6"),
            line(&"5".repeat(40), "c5"),
            line(&"4".repeat(40), "c4"),
            line(&"3".repeat(40), "c3"),
            line(&"2".repeat(40), "c2"),
        ]
        .concat();
        let state = build_bisect_state(BisectParts {
            log: LOG.into(),
            original_head: Some("main\n".into()),
            head: line(&"3".repeat(40), "c3"),
            range,
            first_bad: String::new(),
        });
        assert!(state.active);
        assert_eq!(state.original_head.as_deref(), Some("main"));
        assert_eq!(state.current.as_ref().unwrap().summary, "c3");
        let pending: Vec<_> = state.pending.iter().map(|c| c.summary.as_str()).collect();
        assert_eq!(pending, ["c5", "c3", "c2"]);
        assert_eq!(state.remaining, 3);
        assert_eq!(state.steps, estimate_steps(3));
        assert!(state.first_bad.is_none());
        assert_eq!(state.log.len(), 4);
    }

    #[test]
    fn f_35_estado_terminado_muestra_el_culpable_sin_candidato() {
        let culprit = "5".repeat(40);
        let state = build_bisect_state(BisectParts {
            log: format!("{LOG}# first bad commit: [{culprit}] c5\n"),
            original_head: None,
            head: line(&"5".repeat(40), "c5"),
            range: line(&"2".repeat(40), "c2"),
            first_bad: line(&culprit, "c5"),
        });
        assert_eq!(state.first_bad.unwrap().hash, culprit);
        assert!(state.current.is_none());
        assert!(state.pending.is_empty());
        assert_eq!(state.steps, 0);
    }

    #[test]
    fn f_35_sin_bueno_aun_no_hay_rango() {
        let state = build_bisect_state(BisectParts {
            log: "# bad: [abc] x\n".into(),
            head: line(&"a".repeat(40), "x"),
            range: line(&"b".repeat(40), "y"),
            ..Default::default()
        });
        assert!(state.pending.is_empty());
        assert!(state.current.is_some());
    }

    #[test]
    fn f_35_recorta_el_rango_pendiente() {
        let range: String = (0..BISECT_PENDING_LIMIT + 3)
            .map(|i| line(&format!("{i:040}"), "c"))
            .collect();
        let state = build_bisect_state(BisectParts {
            log: LOG.into(),
            range,
            ..Default::default()
        });
        assert_eq!(state.remaining as usize, BISECT_PENDING_LIMIT + 3);
        assert_eq!(state.pending.len(), BISECT_PENDING_LIMIT);
        assert!(state.truncated);
    }

    #[test]
    fn f_35_ignora_lineas_mal_formadas() {
        assert!(parse_bisect_commits("\n\x1f\nabc").is_empty());
        let log = parse_bisect_log("# good: sin corchetes\n# raro: [x] y\ngit bisect good x\n");
        assert!(log.entries.is_empty());
    }
}
