//! F-24.2: rutas remotas y entrecomillado POSIX del comando remoto (ADR-0010).
//!
//! `ssh` junta los argumentos que siguen al destino con espacios y los entrega al shell del servidor,
//! así que todo valor variable debe ir entrecomillado. Se usan comillas simples (nada se expande
//! dentro) y cada `'` se escribe como `'\''`. `~` no se expande entre comillas: se traduce a
//! `"$HOME"`.

use crate::shared::{AppResult, fail};

/// Entrecomilla `s` para un shell POSIX (`sh`, `bash`, `zsh`; también `fish`).
pub fn shell_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// Último segmento de una ruta remota (`~` y `/` se devuelven tal cual).
pub fn basename(path: &str) -> &str {
    match path.trim_end_matches('/').rsplit('/').next() {
        Some("") | None => path,
        Some(name) => name,
    }
}

/// Ruta en el servidor: absoluta (`/…`) o relativa al `$HOME` (`~`, `~/…`), normalizada.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RemotePath(String);

fn invalid<T>() -> AppResult<T> {
    fail(
        "ssh.invalid-path",
        "Ruta remota no válida: usa una ruta absoluta (/…) o que empiece por ~",
    )
}

impl RemotePath {
    /// El `$HOME` remoto.
    pub fn home() -> Self {
        Self("~".into())
    }

    /// Valida y normaliza (`//`, `.` y `..`). Vacío equivale a `~`.
    pub fn parse(raw: &str) -> AppResult<Self> {
        let v = raw.trim();
        if v.is_empty() {
            return Ok(Self::home());
        }
        if v.chars().any(char::is_control) {
            return invalid();
        }
        let (root, rest) = if v == "~" {
            ("~", "")
        } else if let Some(rest) = v.strip_prefix("~/") {
            ("~", rest)
        } else if let Some(rest) = v.strip_prefix('/') {
            ("/", rest)
        } else {
            return invalid();
        };
        let mut parts: Vec<&str> = Vec::new();
        for seg in rest.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    // Por encima de `/` no hay nada; por encima de `~` no se conoce sin preguntar.
                    if parts.pop().is_none() && root == "~" {
                        return invalid();
                    }
                }
                s => parts.push(s),
            }
        }
        let joined = parts.join("/");
        Ok(Self(match (root, joined.is_empty()) {
            ("~", true) => "~".into(),
            ("~", false) => format!("~/{joined}"),
            (_, true) => "/".into(),
            _ => format!("/{joined}"),
        }))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn name(&self) -> &str {
        basename(&self.0)
    }

    /// Subcarpeta `name` (un único segmento).
    pub fn join(&self, name: &str) -> AppResult<Self> {
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            return invalid();
        }
        let sep = if self.0.ends_with('/') { "" } else { "/" };
        Self::parse(&format!("{}{sep}{name}", self.0))
    }

    /// Carpeta superior; `None` en `/` y en `~`.
    pub fn parent(&self) -> Option<Self> {
        if self.0 == "/" || self.0 == "~" {
            return None;
        }
        let (head, _) = self.0.rsplit_once('/')?;
        Some(Self(match head {
            "" => "/".into(),
            h => h.into(),
        }))
    }

    /// Argumento para el shell remoto: entrecomillado y con `~` → `"$HOME"`.
    pub fn to_shell(&self) -> String {
        if self.0 == "~" {
            "\"$HOME\"".into()
        } else if let Some(rest) = self.0.strip_prefix("~/") {
            format!("\"$HOME\"/{}", shell_quote(rest))
        } else {
            shell_quote(&self.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_24_2_entrecomilla_cualquier_texto_para_sh() {
        assert_eq!(shell_quote("abc"), "'abc'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(
            shell_quote("$(rm -rf ~); `x` \"y\""),
            "'$(rm -rf ~); `x` \"y\"'"
        );
    }

    #[test]
    fn f_24_2_normaliza_rutas_absolutas_y_de_home() {
        let p = |s: &str| RemotePath::parse(s).unwrap().as_str().to_string();
        assert_eq!(p(""), "~");
        assert_eq!(p(" ~ "), "~");
        assert_eq!(p("~/"), "~");
        assert_eq!(p("~/src//api/./"), "~/src/api");
        assert_eq!(p("/"), "/");
        assert_eq!(p("/srv/../opt/x"), "/opt/x");
        assert_eq!(p("/.."), "/");
        assert_eq!(p("~/a/../b"), "~/b");
    }

    #[test]
    fn f_24_2_rechaza_rutas_relativas_con_control_o_por_encima_de_home() {
        for bad in ["src", "-rf", "~user/x", "/a\nb", "/a\0b", "~/.."] {
            assert_eq!(
                RemotePath::parse(bad).unwrap_err().code,
                "ssh.invalid-path",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn f_24_2_padre_nombre_y_union() {
        let p = |s: &str| RemotePath::parse(s).unwrap();
        assert_eq!(p("/srv/repos").parent(), Some(p("/srv")));
        assert_eq!(p("/srv").parent(), Some(p("/")));
        assert_eq!(p("/").parent(), None);
        assert_eq!(p("~/a/b").parent(), Some(p("~/a")));
        assert_eq!(p("~/a").parent(), Some(p("~")));
        assert_eq!(p("~").parent(), None);
        assert_eq!(p("~/src/api").name(), "api");
        assert_eq!(p("/").name(), "/");
        assert_eq!(p("~").join("x").unwrap(), p("~/x"));
        assert_eq!(p("/").join("srv").unwrap(), p("/srv"));
        for bad in ["", "a/b", "..", "."] {
            assert!(p("~").join(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn f_24_2_el_argumento_remoto_no_expande_nada_salvo_home() {
        let p = |s: &str| RemotePath::parse(s).unwrap().to_shell();
        assert_eq!(p("~"), "\"$HOME\"");
        assert_eq!(p("~/my repo"), "\"$HOME\"/'my repo'");
        assert_eq!(p("/srv/it's $(id)"), "'/srv/it'\\''s $(id)'");
    }
}
