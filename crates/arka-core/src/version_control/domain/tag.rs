//! F-10: value object `TagName` y parseo puro de `git for-each-ref refs/tags`.

use crate::shared::{AppResult, fail};

/// Una etiqueta con los metadatos que muestra la barra lateral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagEntry {
    pub name: String,
    /// Commit al que apunta (ya «pelado» si el tag es anotado).
    pub head: String,
    pub annotated: bool,
    /// ISO 8601.
    pub date: String,
    /// Mensaje del tag anotado; `None` en los ligeros.
    pub message: Option<String>,
    /// Lo rellena el adaptador tras consultar los remotos.
    pub published: bool,
}

/// Nombre de tag validado con las reglas de `git check-ref-format`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagName(String);

impl TagName {
    pub fn new(raw: &str) -> AppResult<Self> {
        let v = raw.trim();
        match violation(v) {
            Some(reason) => fail(
                "tag.invalid-name",
                format!("Nombre de tag no válido: {reason}"),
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
        return Some("ningún segmento puede empezar por \".\"");
    }
    None
}

/// Parsea `git for-each-ref --format=%(refname:short)%1f%(objecttype)%1f%(objectname)%1f%(*objectname)%1f%(creatordate:iso-strict)%1f%(contents:subject)`.
/// `published` queda en `false`: lo decide el adaptador con los remotos.
pub fn parse_tag_list(stdout: &str) -> Vec<TagEntry> {
    stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            let mut f = line.split('\x1f');
            let name = f.next().unwrap_or_default().trim();
            if name.is_empty() {
                return None;
            }
            let object_type = f.next().unwrap_or_default().trim();
            let object = f.next().unwrap_or_default().trim();
            let peeled = f.next().unwrap_or_default().trim();
            let date = f.next().unwrap_or_default().trim();
            let subject = f.next().unwrap_or_default().trim();
            let annotated = object_type == "tag";
            Some(TagEntry {
                name: name.to_string(),
                head: if peeled.is_empty() { object } else { peeled }.to_string(),
                annotated,
                date: date.to_string(),
                message: (annotated && !subject.is_empty()).then(|| subject.to_string()),
                published: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_10_acepta_nombres_validos() {
        for n in ["v1.0.0", "release/1.2", "2026.12", "ñandú"] {
            assert!(TagName::new(n).is_ok(), "debería aceptar {n:?}");
        }
    }

    #[test]
    fn f_10_rechaza_nombres_invalidos() {
        for (n, motivo) in [
            ("", "vacío"),
            ("-v1", "empieza por -"),
            ("/v1", "empieza por /"),
            ("v1/", "termina en /"),
            ("v1.", "termina en ."),
            ("v1.lock", "termina en .lock"),
            ("a..b", "contiene .."),
            ("a b", "espacio"),
            ("a~b", "~"),
            ("a:b", ":"),
            ("a?b", "?"),
            ("a*b", "*"),
            ("a[b", "["),
            ("@", "es @"),
            ("tags/.oculto", "segmento empieza por ."),
        ] {
            let e = TagName::new(n).expect_err(motivo);
            assert_eq!(e.code, "tag.invalid-name", "{motivo}");
            assert!(e.message.starts_with("Nombre de tag no válido: "));
        }
    }

    #[test]
    fn f_10_parsea_tags_ligeros_y_anotados() {
        let out = concat!(
            "v1.0\x1fcommit\x1faaa111\x1f\x1f2026-11-01T10:00:00+01:00\x1fcommit de v1\n",
            "v2.0\x1ftag\x1fbbb222\x1fccc333\x1f2026-12-01T09:00:00+01:00\x1fversión 2\n",
        );
        let tags = parse_tag_list(out);
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].name, "v1.0");
        assert_eq!(tags[0].head, "aaa111");
        assert!(!tags[0].annotated);
        assert_eq!(tags[0].message, None);
        assert_eq!(tags[1].head, "ccc333");
        assert!(tags[1].annotated);
        assert_eq!(tags[1].message.as_deref(), Some("versión 2"));
        assert!(tags.iter().all(|t| !t.published));
    }
}
