//! F-09: entradas del stash y parseo puro de `git stash list`.

/// Una entrada de la pila de stashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    /// Posición en la pila (`stash@{index}`).
    pub index: u32,
    /// Commit del stash.
    pub commit: String,
    /// Mensaje sin el prefijo que añade git (`WIP on …`).
    pub message: String,
    /// Rama sobre la que se creó, si git la pudo determinar.
    pub branch: Option<String>,
    /// Fecha ISO 8601.
    pub date: String,
    /// #364: commit sobre el que se creó (primer padre del commit del stash).
    pub base: Option<String>,
}

/// `WIP on <rama>: <hash> <mensaje>` u `On <rama>: <mensaje>` → (rama, mensaje).
pub fn parse_stash_subject(subject: &str) -> (Option<String>, String) {
    for (prefix, strip_hash) in [("WIP on ", true), ("On ", false)] {
        if let Some(rest) = subject.strip_prefix(prefix)
            && let Some((branch, message)) = rest.split_once(": ")
        {
            let branch = branch.trim();
            let branch =
                (branch != "(no branch)" && !branch.is_empty()).then(|| branch.to_string());
            let mut message = message.trim();
            if strip_hash
                && let Some((head, tail)) = message.split_once(' ')
                && (4..=40).contains(&head.len())
                && head.chars().all(|c| c.is_ascii_hexdigit())
            {
                message = tail.trim_start();
            }
            return (branch, message.to_string());
        }
    }
    (None, subject.trim().to_string())
}

/// Índice de `stash@{N}`; `None` si la referencia no tiene el formato esperado.
fn parse_index(reference: &str) -> Option<u32> {
    reference
        .strip_prefix("stash@{")
        .and_then(|r| r.strip_suffix('}'))
        .and_then(|n| n.parse().ok())
}

/// Parsea la salida de `git stash list --format=%gd%x1f%H%x1f%ci%x1f%gs%x1f%P` (#364: los padres
/// van al final; sin ellos no hay base).
pub fn parse_stash_list(stdout: &str) -> Vec<StashEntry> {
    stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            let mut fields = line.split('\x1f');
            let reference = fields.next().unwrap_or_default();
            let commit = fields.next().unwrap_or_default().trim().to_string();
            let date = fields.next().unwrap_or_default().trim().to_string();
            let subject = fields.next().unwrap_or_default();
            let base = fields
                .next()
                .and_then(|parents| parents.split_whitespace().next())
                .map(str::to_string);
            let index = parse_index(reference)?;
            let (branch, message) = parse_stash_subject(subject);
            Some(StashEntry {
                index,
                commit,
                message,
                branch,
                date,
                base,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_09_parsea_la_lista_con_rama_mensaje_y_fecha() {
        let out = concat!(
            "stash@{0}\x1fabc123\x1f2026-12-01 10:00:00 +0100\x1fWIP on main: 1234abc cambios en curso\n",
            "stash@{3}\x1fdef456\x1f2026-11-30 09:00:00 +0100\x1fOn feature/x: mensaje propio\n",
        );
        let got = parse_stash_list(out);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].index, 0);
        assert_eq!(got[0].commit, "abc123");
        assert_eq!(got[0].branch.as_deref(), Some("main"));
        assert_eq!(got[0].message, "cambios en curso");
        assert_eq!(got[1].index, 3);
        assert_eq!(got[1].branch.as_deref(), Some("feature/x"));
        assert_eq!(got[1].message, "mensaje propio");
    }

    #[test]
    fn f_09_sin_rama_conocida_y_mensaje_crudo() {
        let got = parse_stash_list(
            "stash@{1}\x1faaa\x1f2026-01-01\x1fWIP on (no branch): abcdef sin rama\nstash@{2}\x1fbbb\x1f2026-01-01\x1ftexto libre",
        );
        assert_eq!(got[0].branch, None);
        assert_eq!(got[0].message, "sin rama");
        assert_eq!(got[1].branch, None);
        assert_eq!(got[1].message, "texto libre");
    }

    #[test]
    fn i364_el_primer_padre_es_el_commit_base() {
        let got = parse_stash_list(
            "stash@{0}\x1fabc\x1f2026-12-01\x1fWIP on main: 1234abc x\x1fbase111 idx222 unt333\n\
             stash@{1}\x1fdef\x1f2026-12-01\x1fOn main: y\x1f\n",
        );
        assert_eq!(got[0].base.as_deref(), Some("base111"));
        assert_eq!(got[1].base, None, "sin padres no hay base");
    }

    #[test]
    fn i364_formato_antiguo_sin_padres() {
        let got = parse_stash_list("stash@{0}\x1fabc\x1f2026-12-01\x1fOn main: y");
        assert_eq!(got[0].base, None);
        assert_eq!(got[0].message, "y");
    }

    #[test]
    fn f_09_ignora_lineas_sin_indice_valido() {
        assert!(parse_stash_list("basura\nstash@{x}\x1fh\x1ff\x1fm\n").is_empty());
    }
}
