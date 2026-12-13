//! Harness de benchmarks de Arka Git.
//!
//! Mide las operaciones de Arka a través de sus adaptadores reales (`arka-infra`) y de los
//! handlers de `arka-core`, y como línea base los **mismos comandos de git** lanzados a mano. Aquí
//! viven las piezas puras (estadística, parsers y formato de informe) con sus tests; la ejecución
//! contra repositorios reales está en `main.rs` y en `scripts/bench.sh`.

use std::time::Duration;

use serde::Serialize;

/// Resumen estadístico de una serie de mediciones, en milisegundos.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub runs: usize,
    pub min_ms: f64,
    pub median_ms: f64,
    pub mean_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

impl Summary {
    /// Resume una serie no vacía de duraciones; `None` si no hay mediciones.
    pub fn from_samples(samples: &[Duration]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let mut ms: Vec<f64> = samples.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
        ms.sort_by(f64::total_cmp);
        let n = ms.len();
        let median = if n % 2 == 1 {
            ms[n / 2]
        } else {
            (ms[n / 2 - 1] + ms[n / 2]) / 2.0
        };
        // p95 por el método del rango más cercano (con pocas muestras coincide con el máximo).
        let rank = ((0.95 * n as f64).ceil() as usize).clamp(1, n);
        Some(Self {
            runs: n,
            min_ms: ms[0],
            median_ms: median,
            mean_ms: ms.iter().sum::<f64>() / n as f64,
            p95_ms: ms[rank - 1],
            max_ms: ms[n - 1],
        })
    }
}

/// Resultado de un escenario: Arka y, si existe, la línea base de git CLI.
///
/// Las filas de referencia (`Ref.: …`) solo miden git y no tienen valor de Arka.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScenarioResult {
    pub repo: String,
    pub scenario: String,
    /// Comandos de git de la línea base (vacío si no hay equivalente honesto).
    pub baseline_cmd: String,
    pub arka: Option<Summary>,
    pub git: Option<Summary>,
}

/// Formatea milisegundos con una precisión legible (µs por debajo de 1 ms, s a partir de 10 s).
pub fn format_ms(ms: f64) -> String {
    if ms < 1.0 {
        format!("{:.0} µs", ms * 1000.0)
    } else if ms < 100.0 {
        format!("{ms:.1} ms")
    } else if ms < 10_000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.1} s", ms / 1000.0)
    }
}

/// Tabla Markdown de resultados (mediana y p95 de Arka, mediana de git y el cociente).
pub fn markdown_table(results: &[ScenarioResult]) -> String {
    let mut out = String::from(
        "| Repositorio | Operación | Arka (mediana) | Arka (p95) | git CLI (mediana) | Arka / git |\n\
         |---|---|---:|---:|---:|---:|\n",
    );
    let dash = || "—".to_string();
    for r in results {
        let ratio = match (&r.arka, &r.git) {
            (Some(a), Some(g)) if g.median_ms > 0.0 => {
                format!("{:.2}×", a.median_ms / g.median_ms)
            }
            _ => dash(),
        };
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            r.repo,
            r.scenario,
            r.arka
                .as_ref()
                .map_or_else(dash, |a| format_ms(a.median_ms)),
            r.arka.as_ref().map_or_else(dash, |a| format_ms(a.p95_ms)),
            r.git.as_ref().map_or_else(dash, |g| format_ms(g.median_ms)),
            ratio
        ));
    }
    out
}

/// Elige el commit con más archivos cambiados a partir de
/// `git log --format=%x1e%H --name-only --no-renames`.
///
/// Se usa `--name-only` (solo árboles) y no `--shortstat`: en un clon sin blobs las
/// estadísticas obligarían a descargar los blobs de cada commit.
pub fn pick_biggest_commit(log: &str) -> Option<(String, u32)> {
    log.split('\x1e')
        .filter_map(|chunk| {
            let mut lines = chunk.lines().map(str::trim).filter(|l| !l.is_empty());
            let hash = lines.next()?.to_string();
            let files = u32::try_from(lines.count()).ok().filter(|n| *n > 0)?;
            Some((hash, files))
        })
        .fold(None, |best: Option<(String, u32)>, cur| match best {
            Some(b) if b.1 >= cur.1 => Some(b),
            _ => Some(cur),
        })
}

/// Opciones de línea de órdenes de `arka-bench`.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub repos: Vec<String>,
    pub iterations: usize,
    pub warmup: usize,
    /// Commits que se cargan paginando el historial (scroll), de 100 en 100.
    pub history_commits: u32,
    /// Repeticiones de la indexación de memoria (es la operación más cara).
    pub memory_iterations: usize,
    pub skip_memory: bool,
    pub json: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            repos: Vec::new(),
            iterations: 5,
            warmup: 1,
            history_commits: 2_000,
            memory_iterations: 3,
            skip_memory: false,
            json: None,
        }
    }
}

/// Interpreta los argumentos (sin el nombre del programa).
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("falta el valor de {name}"));
        let number = |name: &str, v: String| {
            v.parse::<usize>()
                .map_err(|_| format!("{name}: «{v}» no es un número"))
        };
        match a.as_str() {
            "--iterations" | "-n" => o.iterations = number(&a, value(&a)?)?.max(1),
            "--warmup" => o.warmup = number(&a, value(&a)?)?,
            "--history-commits" => {
                o.history_commits = u32::try_from(number(&a, value(&a)?)?.max(100))
                    .map_err(|_| "--history-commits demasiado grande".to_string())?
            }
            "--memory-iterations" => o.memory_iterations = number(&a, value(&a)?)?.max(1),
            "--skip-memory" => o.skip_memory = true,
            "--json" => o.json = Some(value(&a)?),
            "--help" | "-h" => return Err(usage()),
            flag if flag.starts_with('-') => return Err(format!("opción desconocida: {flag}")),
            repo => o.repos.push(repo.to_string()),
        }
    }
    if o.repos.is_empty() {
        return Err(usage());
    }
    Ok(o)
}

pub fn usage() -> String {
    "uso: arka-bench [--iterations N] [--warmup N] [--history-commits N] \
     [--memory-iterations N] [--skip-memory] [--json salida.json] <repo>..."
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: &[u64]) -> Vec<Duration> {
        v.iter().map(|m| Duration::from_millis(*m)).collect()
    }

    #[test]
    fn summary_of_empty_series_is_none() {
        assert_eq!(Summary::from_samples(&[]), None);
    }

    #[test]
    fn summary_uses_sorted_samples_for_median_and_extremes() {
        let s = Summary::from_samples(&ms(&[30, 10, 20])).unwrap();
        assert_eq!(s.runs, 3);
        assert_eq!(s.min_ms, 10.0);
        assert_eq!(s.median_ms, 20.0);
        assert_eq!(s.max_ms, 30.0);
        assert_eq!(s.mean_ms, 20.0);
    }

    #[test]
    fn summary_median_of_even_series_averages_the_middle_pair() {
        let s = Summary::from_samples(&ms(&[40, 10, 20, 30])).unwrap();
        assert_eq!(s.median_ms, 25.0);
    }

    #[test]
    fn summary_p95_is_nearest_rank() {
        let samples: Vec<u64> = (1..=20).collect();
        let s = Summary::from_samples(&ms(&samples)).unwrap();
        assert_eq!(s.p95_ms, 19.0);
        let one = Summary::from_samples(&ms(&[7])).unwrap();
        assert_eq!(one.p95_ms, 7.0);
    }

    #[test]
    fn format_ms_picks_a_readable_unit() {
        assert_eq!(format_ms(0.25), "250 µs");
        assert_eq!(format_ms(12.345), "12.3 ms");
        assert_eq!(format_ms(456.7), "457 ms");
        assert_eq!(format_ms(12_345.0), "12.3 s");
    }

    #[test]
    fn markdown_table_shows_ratio_against_git_and_dashes_for_missing_sides() {
        let arka = Summary::from_samples(&ms(&[20])).unwrap();
        let git = Summary::from_samples(&ms(&[10])).unwrap();
        let rows = vec![
            ScenarioResult {
                repo: "git".into(),
                scenario: "status".into(),
                baseline_cmd: "git status".into(),
                arka: Some(arka.clone()),
                git: Some(git.clone()),
            },
            ScenarioResult {
                repo: "git".into(),
                scenario: "memoria".into(),
                baseline_cmd: String::new(),
                arka: Some(arka),
                git: None,
            },
            ScenarioResult {
                repo: "git".into(),
                scenario: "Ref.: git log".into(),
                baseline_cmd: "git log".into(),
                arka: None,
                git: Some(git),
            },
        ];
        let table = markdown_table(&rows);
        assert!(table.contains("| git | status | 20.0 ms | 20.0 ms | 10.0 ms | 2.00× |"));
        assert!(table.contains("| git | memoria | 20.0 ms | 20.0 ms | — | — |"));
        assert!(table.contains("| git | Ref.: git log | — | — | 10.0 ms | — |"));
    }

    #[test]
    fn pick_biggest_commit_counts_name_only_paths() {
        let log = "\x1eaaa\n\nsrc/a.rs\nsrc/b.rs\n\
                   \x1ebbb\n\nREADME.md\n\
                   \x1eccc\n\
                   \x1eddd\n\nx\ny\nz\n";
        assert_eq!(pick_biggest_commit(log), Some(("ddd".to_string(), 3)));
        assert_eq!(pick_biggest_commit(""), None);
    }

    #[test]
    fn parse_args_reads_flags_and_repos() {
        let o = parse_args(
            [
                "-n",
                "5",
                "--warmup",
                "0",
                "--skip-memory",
                "--json",
                "out.json",
                "/r/a",
                "/r/b",
            ]
            .map(String::from),
        )
        .unwrap();
        assert_eq!(o.iterations, 5);
        assert_eq!(o.warmup, 0);
        assert!(o.skip_memory);
        assert_eq!(o.json.as_deref(), Some("out.json"));
        assert_eq!(o.repos, vec!["/r/a", "/r/b"]);
    }

    #[test]
    fn parse_args_requires_a_repo_and_rejects_unknown_flags() {
        assert!(parse_args(Vec::<String>::new()).is_err());
        assert!(parse_args(["--nope".to_string(), "/r".into()]).is_err());
        assert!(parse_args(["-n".to_string(), "x".into(), "/r".into()]).is_err());
    }
}
