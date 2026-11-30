//! Value object `CloneUrl` (F-01.4).

use url::Url;

use crate::shared::{AppResult, fail};

const ALLOWED_SCHEMES: [&str; 5] = ["https", "http", "ssh", "git", "file"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneUrl {
    value: String,
    host: Option<String>,
    path: String,
}

fn is_scp_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')
}

/// Sintaxis SCP de git: `usuario@host:ruta` → `(host, ruta)`.
fn parse_scp(v: &str) -> Option<(&str, &str)> {
    let (user, rest) = v.split_once('@')?;
    let (host, path) = rest.split_once(':')?;
    let valid = |s: &str| !s.is_empty() && s.chars().all(is_scp_char);
    (valid(user) && valid(host) && !path.is_empty()).then_some((host, path))
}

impl CloneUrl {
    pub fn new(raw: &str) -> AppResult<Self> {
        let v = raw.trim();
        let invalid = || {
            fail(
                "clone.invalid-url",
                "Introduce una URL https://… o git@…:… válida",
            )
        };
        if v.is_empty() || v.starts_with('-') || v.chars().any(char::is_whitespace) {
            return invalid();
        }
        let build = |host: Option<&str>, path: &str| Self {
            value: v.to_string(),
            host: host.map(str::to_string),
            path: path.to_string(),
        };

        if !v.contains("://")
            && let Some((host, path)) = parse_scp(v)
        {
            return Ok(build(Some(host), path));
        }
        if v.starts_with('/') {
            return Ok(build(None, v));
        }

        let Ok(url) = Url::parse(v) else {
            return invalid();
        };
        if !ALLOWED_SCHEMES.contains(&url.scheme()) {
            return invalid();
        }
        let host = url.host_str().filter(|h| !h.is_empty());
        if url.scheme() != "file" && host.is_none() {
            return invalid();
        }
        let path = url.path().trim_start_matches('/');
        if path.is_empty() {
            return invalid();
        }
        Ok(build(host, path))
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    /// Último segmento de la ruta sin `.git` (o `repo` si queda vacío).
    pub fn suggested_directory_name(&self) -> String {
        let last = self
            .path
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default();
        let name = last.strip_suffix(".git").unwrap_or(last);
        if name.is_empty() {
            "repo".to_string()
        } else {
            name.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_01_4_acepta_urls_y_sugiere_carpeta() {
        let casos = [
            ("https://github.com/josAlba/Arka-git.git", "Arka-git"),
            ("https://github.com/josAlba/Arka-git", "Arka-git"),
            ("git@github.com:josAlba/arka.git", "arka"),
            ("ssh://git@gitlab.com:2222/group/sub/proj.git", "proj"),
            ("file:///tmp/repos/demo.git", "demo"),
            ("/Users/ana/repos/local-repo", "local-repo"),
            ("https://github.com/owner/repo/", "repo"),
            ("git://host.xz/path/.git", "repo"),
        ];
        for (url, name) in casos {
            let u = CloneUrl::new(url).unwrap_or_else(|e| panic!("{url}: {e}"));
            assert_eq!(u.suggested_directory_name(), name, "{url}");
            assert_eq!(u.value(), url);
        }
    }

    #[test]
    fn f_01_4_rechaza_urls_invalidas() {
        for url in [
            "",
            "esto-no-es-una-url",
            "ftp://x/y",
            "--upload-pack=evil",
            "https://github.com/a b",
            "http://",
            "https://github.com",
        ] {
            let e = CloneUrl::new(url).expect_err(url);
            assert_eq!(e.code, "clone.invalid-url", "{url}");
            assert_eq!(e.message, "Introduce una URL https://… o git@…:… válida");
        }
    }

    #[test]
    fn f_01_4_detecta_el_host_para_mostrar_el_icono() {
        assert_eq!(
            CloneUrl::new("git@github.com:a/b.git").unwrap().host(),
            Some("github.com")
        );
        assert_eq!(
            CloneUrl::new("https://gitlab.com/a/b").unwrap().host(),
            Some("gitlab.com")
        );
        assert_eq!(CloneUrl::new("/local/repo").unwrap().host(), None);
        assert_eq!(CloneUrl::new("file:///tmp/r.git").unwrap().host(), None);
    }
}
