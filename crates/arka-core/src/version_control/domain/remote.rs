//! Remotos (F-08): nombre válido y parseo de `git remote -v`.

use crate::shared::{AppResult, fail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteName(String);

impl RemoteName {
    pub fn new(raw: &str) -> AppResult<Self> {
        let v = raw.trim();
        match violation(v) {
            Some(reason) => fail(
                "remote.invalid-name",
                format!("Nombre de remoto no válido: {reason}"),
            ),
            None => Ok(Self(v.to_string())),
        }
    }

    pub fn value(&self) -> &str {
        &self.0
    }
}

fn is_forbidden(c: char) -> bool {
    c.is_whitespace()
        || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        || (c as u32) <= 0x1f
        || c == '\u{7f}'
}

fn violation(v: &str) -> Option<&'static str> {
    if v.is_empty() {
        return Some("no puede estar vacío");
    }
    if v == "@" {
        return Some("no puede ser \"@\"");
    }
    if v.starts_with('-') {
        return Some("no puede empezar por \"-\"");
    }
    if v.starts_with('/') || v.ends_with('/') {
        return Some("no puede empezar ni terminar por \"/\"");
    }
    if v.ends_with('.') || v.ends_with(".lock") {
        return Some("no puede terminar en \".\" ni \".lock\"");
    }
    if v.contains("..") || v.contains("@{") || v.contains("//") {
        return Some("no puede contener \"..\", \"@{\" ni \"//\"");
    }
    if v.chars().any(is_forbidden) {
        return Some("contiene espacios o caracteres no permitidos (~ ^ : ? * [ \\)");
    }
    if v.split('/').any(|c| c.starts_with('.')) {
        return Some("ningún componente puede empezar por \".\"");
    }
    None
}

/// Par nombre + URLs de un remoto tal y como lo imprime `git remote -v`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEntry {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

/// Parsea `git remote -v` conservando la URL de fetch y la de push de cada remoto.
pub fn parse_remote_verbose(out: &str) -> Vec<RemoteEntry> {
    let mut remotes: Vec<RemoteEntry> = Vec::new();
    for line in out.lines().filter(|l| !l.trim().is_empty()) {
        let mut it = line.split_whitespace();
        let name = it.next().unwrap_or_default();
        let url = it.next().unwrap_or_default();
        let kind = it.next().unwrap_or_default();
        if name.is_empty() || url.is_empty() {
            continue;
        }
        let entry = match remotes.iter_mut().find(|r| r.name == name) {
            Some(e) => e,
            None => {
                remotes.push(RemoteEntry {
                    name: name.to_string(),
                    fetch_url: String::new(),
                    push_url: String::new(),
                });
                remotes.last_mut().expect("recién insertado")
            }
        };
        match kind {
            "(fetch)" => entry.fetch_url = url.to_string(),
            "(push)" => entry.push_url = url.to_string(),
            _ => {
                if entry.fetch_url.is_empty() {
                    entry.fetch_url = url.to_string();
                }
            }
        }
    }
    for r in &mut remotes {
        if r.fetch_url.is_empty() {
            r.fetch_url.clone_from(&r.push_url);
        }
        if r.push_url.is_empty() {
            r.push_url.clone_from(&r.fetch_url);
        }
    }
    remotes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_08_acepta_nombres_de_remoto_validos() {
        for n in ["origin", "upstream", "empresa/origin", "remoto.1", "ñandú"] {
            assert!(RemoteName::new(n).is_ok(), "debería aceptar {n:?}");
        }
    }

    #[test]
    fn f_08_rechaza_nombres_de_remoto_invalidos() {
        let casos = [
            ("", "vacío"),
            ("-origin", "empieza por -"),
            ("/origin", "empieza por /"),
            ("origin/", "termina en /"),
            ("origin.", "termina en ."),
            ("origin.lock", "termina en .lock"),
            ("a..b", "contiene .."),
            ("a@{b", "contiene @{"),
            ("a//b", "contiene //"),
            ("a b", "espacio"),
            ("a~b", "~"),
            ("a^b", "^"),
            ("a:b", ":"),
            ("a?b", "?"),
            ("a*b", "*"),
            ("a[b", "["),
            ("a\\b", "\\"),
            ("@", "es @"),
            ("empresa/.hidden", "componente empieza por ."),
            ("a\u{0001}b", "control"),
        ];
        for (n, motivo) in casos {
            let e = RemoteName::new(n).expect_err(motivo);
            assert_eq!(e.code, "remote.invalid-name", "{motivo}");
            assert!(e.message.starts_with("Nombre de remoto no válido: "));
        }
    }

    #[test]
    fn f_08_recorta_espacios_exteriores_del_nombre() {
        assert_eq!(RemoteName::new("  origin  ").unwrap().value(), "origin");
    }

    #[test]
    fn f_08_parsea_fetch_y_push_sin_duplicados() {
        let out = "origin\thttps://x/a.git (fetch)\norigin\tgit@x:a.git (push)\nup\tgit@y:b.git (fetch)\nup\tgit@y:b.git (push)\n";
        assert_eq!(
            parse_remote_verbose(out),
            vec![
                RemoteEntry {
                    name: "origin".into(),
                    fetch_url: "https://x/a.git".into(),
                    push_url: "git@x:a.git".into(),
                },
                RemoteEntry {
                    name: "up".into(),
                    fetch_url: "git@y:b.git".into(),
                    push_url: "git@y:b.git".into(),
                },
            ]
        );
    }

    #[test]
    fn f_08_si_falta_un_lado_usa_la_misma_url() {
        let out = "origin\thttps://x/a.git (fetch)\n";
        assert_eq!(
            parse_remote_verbose(out),
            vec![RemoteEntry {
                name: "origin".into(),
                fetch_url: "https://x/a.git".into(),
                push_url: "https://x/a.git".into(),
            }]
        );
    }
}
