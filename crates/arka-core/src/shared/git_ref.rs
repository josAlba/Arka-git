//! Shared kernel (auditoría #414): referencias de git que llegan del usuario o de la UI.
//!
//! - [`GitRef`]: **nombre** de ref con las reglas de `git check-ref-format` (ramas, tags…).
//! - [`GitRevision`]: **expresión** de revisión que se pasa a git como argumento (`main`, un hash,
//!   `HEAD~2`, `HEAD@{1}`, `origin/x`). Más permisiva que `GitRef`, pero nunca una opción (`-x`)
//!   ni un rango (`a..b`): los rangos los construye el dominio.
//!
//! Las factorías devuelven un error genérico; cada caso de uso lo traduce a su código con
//! [`GitRevision::parse`]/[`GitRef::parse`] para conservar los mensajes de su contexto.

use super::error::{AppResult, DomainError, fail};

/// Nombre de ref válido para `git check-ref-format` (recortado).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRef(String);

impl GitRef {
    pub fn new(raw: &str) -> AppResult<Self> {
        let v = raw.trim();
        match ref_name_violation(v) {
            Some(reason) => fail("git.invalid-ref", format!("Referencia no válida: {reason}")),
            None => Ok(Self(v.to_string())),
        }
    }

    /// Como `new`, con el código y el prefijo del mensaje del contexto que valida.
    pub fn parse(raw: &str, code: &str, prefix: &str) -> AppResult<Self> {
        let v = raw.trim();
        match ref_name_violation(v) {
            Some(reason) => fail(code, format!("{prefix}: {reason}")),
            None => Ok(Self(v.to_string())),
        }
    }

    pub fn value(&self) -> &str {
        &self.0
    }
}

fn forbidden_in_ref_name(c: char) -> bool {
    c.is_whitespace()
        || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        || (c as u32) <= 0x1f
        || c == '\u{7f}'
}

/// Motivo por el que `v` no es un nombre de ref válido (reglas de `git check-ref-format`).
pub fn ref_name_violation(v: &str) -> Option<&'static str> {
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
    if v.chars().any(forbidden_in_ref_name) {
        return Some("contiene espacios o caracteres no permitidos (~ ^ : ? * [ \\)");
    }
    if v.split('/').any(|c| c.starts_with('.')) {
        return Some("ningún segmento puede empezar por \".\"");
    }
    None
}

/// Expresión de revisión segura para pasarla a git como un único argumento (recortada).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRevision(String);

impl GitRevision {
    pub fn new(raw: &str) -> AppResult<Self> {
        Self::parse(
            raw,
            "git.invalid-revision",
            format!("Referencia no válida: {raw}"),
        )
    }

    /// Como `new`, con el código y el mensaje del contexto que valida.
    pub fn parse(raw: &str, code: &str, message: impl Into<String>) -> AppResult<Self> {
        let v = raw.trim();
        if v.is_empty()
            || v.starts_with('-')
            || v.contains("..")
            || v.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(DomainError::new(code, message));
        }
        Ok(Self(v.to_string()))
    }

    pub fn value(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_6_git_ref_acepta_nombres_validos() {
        for n in [
            "main",
            "feature/login",
            "release/1.2.0",
            "ñandú",
            "a.b",
            "v1.0",
        ] {
            assert_eq!(GitRef::new(&format!(" {n} ")).unwrap().value(), n);
        }
    }

    #[test]
    fn audit_6_git_ref_aplica_check_ref_format() {
        for bad in [
            "", "-x", "/a", "a/", "a.", "a.lock", "a..b", "a@{b", "a//b", "a b", "a~b", "a^b",
            "a:b", "a?b", "a*b", "a[b", "a\\b", "@", "x/.h", "a\u{1}b", "a\0b", "a\nb",
        ] {
            let e = GitRef::new(bad).expect_err(bad);
            assert_eq!(e.code, "git.invalid-ref", "{bad:?}");
        }
        let e =
            GitRef::parse("a b", "branch.invalid-name", "Nombre de rama no válido").unwrap_err();
        assert_eq!(e.code, "branch.invalid-name");
        assert!(e.message.starts_with("Nombre de rama no válido: "));
    }

    #[test]
    fn audit_6_git_revision_acepta_expresiones_de_revision() {
        for ok in [
            "main", "HEAD~2", "HEAD^", "HEAD@{1}", "abc1234", "origin/x", "v1:path",
        ] {
            assert_eq!(GitRevision::new(&format!(" {ok}\t")).unwrap().value(), ok);
        }
    }

    #[test]
    fn audit_6_git_revision_rechaza_opciones_rangos_y_espacios() {
        for bad in [
            "", "  ", "-f", " --hard", "a..b", "a...b", "a b", "a\nb", "a\0b", "a\u{1}",
        ] {
            let e = GitRevision::parse(bad, "compare.invalid-ref", "x").expect_err(bad);
            assert_eq!(e.code, "compare.invalid-ref", "{bad:?}");
        }
    }
}
