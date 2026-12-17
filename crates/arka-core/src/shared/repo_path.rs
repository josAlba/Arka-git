//! Shared kernel (auditoría #414): ruta relativa a la raíz de un repositorio.

use super::error::{AppResult, DomainError};

/// Ruta relativa que no puede escapar del repositorio ni parecer una opción de git.
///
/// Reglas: no vacía, no absoluta (`/x`, `\x`, `C:\x`), sin componentes `..` (tras normalizar `\` a
/// `/`), sin `\0` ni saltos de línea y sin empezar por `-`. No recorta: un nombre con espacios
/// exteriores es un nombre distinto (quien quiera recortar pasa `raw.trim()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRelativePath(String);

impl RepoRelativePath {
    pub fn new(raw: &str) -> AppResult<Self> {
        Self::parse(raw, "git.invalid-path", format!("Ruta no válida: {raw}"))
    }

    /// Como `new`, con el código y el mensaje del contexto que valida.
    pub fn parse(raw: &str, code: &str, message: impl Into<String>) -> AppResult<Self> {
        if is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(DomainError::new(code, message))
        }
    }

    pub fn value(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

fn is_valid(raw: &str) -> bool {
    if raw.trim().is_empty() || raw.starts_with('-') || raw.contains(['\0', '\n', '\r']) {
        return false;
    }
    let normalized = raw.replace('\\', "/");
    let drive = normalized.as_bytes().get(1) == Some(&b':')
        && normalized.as_bytes()[0].is_ascii_alphabetic();
    if normalized.starts_with('/') || drive {
        return false;
    }
    !normalized.split('/').any(|seg| seg == "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_6_acepta_rutas_relativas() {
        for ok in [
            "a.txt",
            "src/a.rs",
            "dir/sub dir/f",
            "..hidden",
            "a..b/c",
            "./a",
        ] {
            assert_eq!(RepoRelativePath::new(ok).unwrap().value(), ok);
        }
    }

    #[test]
    fn audit_6_rechaza_rutas_que_escapan_o_parecen_opciones() {
        for bad in [
            "",
            "  ",
            "-x",
            "--force",
            "/etc/passwd",
            "\\\\srv\\x",
            "C:\\x",
            "c:/x",
            "../a",
            "a/../../b",
            "a\\..\\b",
            "..",
            "a\0b",
            "a\nb",
            "a\rb",
        ] {
            let e = RepoRelativePath::parse(bad, "compare.invalid-path", "x").expect_err(bad);
            assert_eq!(e.code, "compare.invalid-path", "{bad:?}");
        }
        assert_eq!(
            RepoRelativePath::new("../a").unwrap_err().code,
            "git.invalid-path"
        );
    }
}
