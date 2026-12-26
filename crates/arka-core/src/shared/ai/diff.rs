//! Troceo y filtrado de diffs unificados antes de enviarlos a un modelo.
//!
//! Único sitio que interpreta las cabeceras de archivo de un diff: `assistant`, `memory` y `review`
//! deciden aquí qué bloques no salen del equipo. El presupuesto y el formato son de cada prompt.

use super::SecretsPolicy;

/// Cabeceras con las que git empieza el bloque de un archivo (las dos últimas, en merges).
const HEADERS: [&str; 3] = ["diff --git ", "diff --cc ", "diff --combined "];

const LOCKFILES: [&str; 7] = [
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "Cargo.lock",
    "composer.lock",
    "poetry.lock",
    "go.sum",
];

/// Bloque de un diff. El texto previo a la primera cabecera (o un texto que no es un diff) es un
/// bloque sin rutas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffBlock<'a> {
    pub text: &'a str,
    /// Rutas de la cabecera: la vieja y la nueva, o una sola.
    paths: Vec<String>,
}

fn header_rest(line: &str) -> Option<&str> {
    HEADERS.iter().find_map(|h| line.strip_prefix(h))
}

/// Quita comillas y el prefijo de lado (`a/`, `b/` o los de `diff.mnemonicPrefix`).
fn clean_path(raw: &str) -> &str {
    let path = raw.trim().trim_matches('"');
    let side = path.as_bytes();
    if side.len() > 2 && side[1] == b'/' && b"abciwo12".contains(&side[0]) {
        &path[2..]
    } else {
        path
    }
}

fn header_paths(rest: &str) -> Vec<String> {
    let rest = rest.trim();
    let halves = rest
        .find(" \"b/")
        .or_else(|| rest.find(" b/"))
        // Sin prefijos `a/` y `b/`: si no es un renombrado, las dos mitades son la misma ruta.
        .or_else(|| {
            let middle = rest.len() / 2;
            (rest.as_bytes().get(middle) == Some(&b' ')
                && clean_path(&rest[..middle]) == clean_path(&rest[middle + 1..]))
            .then_some(middle)
        });
    match halves {
        Some(i) => vec![
            clean_path(&rest[..i]).to_string(),
            clean_path(&rest[i + 1..]).to_string(),
        ],
        None => vec![clean_path(rest).to_string()],
    }
}

impl<'a> DiffBlock<'a> {
    fn new(text: &'a str) -> Self {
        let header = text.lines().next().and_then(header_rest);
        Self {
            text,
            paths: header.map(header_paths).unwrap_or_default(),
        }
    }

    /// Ruta actual del archivo; `None` si el bloque no es de un archivo.
    pub fn path(&self) -> Option<&str> {
        self.paths.last().map(String::as_str)
    }

    /// La política prohíbe leer alguna de sus rutas (en un renombrado cuentan las dos).
    pub fn is_denied(&self, policy: &SecretsPolicy) -> bool {
        self.paths.iter().any(|p| policy.is_denied_path(p))
    }

    /// Alguna de sus rutas es de un archivo de secretos ([`SecretsPolicy::is_secret_file`]).
    pub fn is_secret_file(&self, policy: &SecretsPolicy) -> bool {
        self.paths.iter().any(|p| policy.is_secret_file(p))
    }

    /// Lockfile o binario: no aporta nada a un prompt.
    pub fn is_noise(&self) -> bool {
        self.path().is_some_and(|path| {
            LOCKFILES.contains(&path.rsplit('/').next().unwrap_or(path))
                || self
                    .text
                    .lines()
                    .any(|l| l.starts_with("Binary files") || l.starts_with("GIT binary patch"))
        })
    }
}

/// Trocea un diff unificado por archivo. Los bloques concatenados son el texto original.
pub fn split_diff(diff: &str) -> Vec<DiffBlock<'_>> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in diff.split_inclusive('\n') {
        if at == 0 || header_rest(line).is_some() {
            starts.push(at);
        }
        at += line.len();
    }
    starts.push(diff.len());
    starts
        .windows(2)
        .map(|w| DiffBlock::new(&diff[w[0]..w[1]]))
        .collect()
}

/// Quita del diff los archivos que la política prohíbe. Devuelve también sus rutas, para avisar:
/// nunca se excluye en silencio.
pub fn drop_denied(diff: &str, policy: &SecretsPolicy) -> (String, Vec<String>) {
    let mut kept = String::with_capacity(diff.len());
    let mut denied: Vec<String> = Vec::new();
    for block in split_diff(diff) {
        if !block.is_denied(policy) {
            kept.push_str(block.text);
        } else if let Some(path) = block.path()
            && !denied.iter().any(|d| d == path)
        {
            denied.push(path.to_string());
        }
    }
    (kept, denied)
}

/// Las primeras líneas completas que caben en `max` caracteres y cuántas quedan fuera.
pub fn clip_lines(text: &str, max: usize) -> (String, usize) {
    let lines: Vec<&str> = text.lines().collect();
    let mut size = 0;
    let kept = lines
        .iter()
        .take_while(|l| {
            size += l.chars().count() + 1;
            size <= max
        })
        .count();
    (lines[..kept].join("\n"), lines.len() - kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(diff: &str) -> Vec<Option<String>> {
        split_diff(diff)
            .iter()
            .map(|b| b.path().map(str::to_string))
            .collect()
    }

    #[test]
    fn f_21_30_reconoce_la_ruta_en_cualquier_cabecera_de_git() {
        for (header, path) in [
            ("diff --git a/src/a.rs b/src/a.rs", "src/a.rs"),
            ("diff --git a/viejo.rs b/nuevo b/x.rs", "nuevo b/x.rs"),
            (
                "diff --git \"a/caf\\303\\251/.env\" \"b/caf\\303\\251/.env\"",
                "caf\\303\\251/.env",
            ),
            // diff.mnemonicPrefix y diff.noprefix.
            ("diff --git i/.env w/.env", ".env"),
            ("diff --git config/.env config/.env", "config/.env"),
            // Merges.
            ("diff --cc certs/server.pem", "certs/server.pem"),
            ("diff --combined .env", ".env"),
        ] {
            assert_eq!(paths(&format!("{header}\n+x\n")), [Some(path.to_string())]);
        }
    }

    #[test]
    fn f_21_30_los_bloques_reconstruyen_el_texto_y_el_preambulo_no_tiene_ruta() {
        let diff = "commit abc\n\ndiff --git a/a b/a\n+diff --git a/x b/x\ndiff --cc b\n+y";
        assert_eq!(paths(diff), [None, Some("a".into()), Some("b".into())]);
        let joined: String = split_diff(diff).iter().map(|b| b.text).collect();
        assert_eq!(joined, diff);
        assert!(split_diff("").is_empty());
        assert_eq!(paths("texto\nplano"), [None]);
    }

    #[test]
    fn f_21_30_quita_los_archivos_denegados_y_los_nombra() {
        let policy = SecretsPolicy::default();
        let diff = "commit abc\nAuthor: x\n\ndiff --git a/src/a.rs b/src/a.rs\n+a\n\
                    diff --git a/old.txt b/certs/server.pem\n+k\n\
                    diff --git a/.env b/ejemplo.txt\n+r\n\
                    diff --git \"a/.env\" \"b/.env\"\n+s\n\
                    diff --cc config/secrets.yml\n++t\n";
        let (kept, denied) = drop_denied(diff, &policy);
        assert_eq!(
            kept,
            "commit abc\nAuthor: x\n\ndiff --git a/src/a.rs b/src/a.rs\n+a\n"
        );
        assert_eq!(
            denied,
            [
                "certs/server.pem",
                "ejemplo.txt",
                ".env",
                "config/secrets.yml"
            ]
        );
        assert_eq!(
            drop_denied("sin diffs", &policy),
            ("sin diffs".into(), vec![])
        );
    }

    #[test]
    fn f_12_2_lockfiles_y_binarios_son_ruido_pero_un_texto_suelto_no() {
        let noise = |d: &str| split_diff(d)[0].is_noise();
        assert!(noise("diff --git a/x/Cargo.lock b/x/Cargo.lock\n+x"));
        assert!(noise(
            "diff --git a/i.png b/i.png\nBinary files a/i.png and b/i.png differ"
        ));
        assert!(noise("diff --git a/i.png b/i.png\nGIT binary patch"));
        assert!(!noise("diff --git a/a.rs b/a.rs\n+x"));
        assert!(!noise("Binary files son archivos binarios"));
    }

    #[test]
    fn f_12_2_recorta_por_lineas_completas_y_aprovecha_el_presupuesto() {
        assert_eq!(clip_lines("uno\ndos\ntres", 8), ("uno\ndos".into(), 1));
        assert_eq!(clip_lines("uno\ndos\ntres", 7), ("uno".into(), 2));
        assert_eq!(clip_lines("ñandú\nx", 6), ("ñandú".into(), 1));
        assert_eq!(clip_lines("larga", 2), (String::new(), 1));
    }
}
