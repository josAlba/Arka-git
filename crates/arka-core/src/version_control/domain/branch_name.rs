//! Value object `BranchName` (reglas de `git check-ref-format --branch`, F-05).

use crate::shared::git_ref::ref_name_violation;
use crate::shared::{AppResult, fail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchName(String);

impl BranchName {
    pub fn new(raw: &str) -> AppResult<Self> {
        let v = raw.trim();
        match ref_name_violation(v) {
            Some(reason) => fail(
                "branch.invalid-name",
                format!("Nombre de rama no válido: {reason}"),
            ),
            None => Ok(Self(v.to_string())),
        }
    }

    pub fn value(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_05_acepta_nombres_validos() {
        for n in [
            "main",
            "feature/login",
            "fix/123-bug",
            "release/1.2.0",
            "ñandú",
            "a.b",
        ] {
            assert!(BranchName::new(n).is_ok(), "debería aceptar {n:?}");
        }
    }

    #[test]
    fn f_05_rechaza_nombres_invalidos() {
        let casos = [
            ("", "vacío"),
            ("-main", "empieza por -"),
            ("/main", "empieza por /"),
            ("main/", "termina en /"),
            ("main.", "termina en ."),
            ("main.lock", "termina en .lock"),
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
            ("feature/.hidden", "componente empieza por ."),
            ("a\u{0001}b", "control"),
        ];
        for (n, motivo) in casos {
            let e = BranchName::new(n).expect_err(motivo);
            assert_eq!(e.code, "branch.invalid-name", "{motivo}");
            assert!(e.message.starts_with("Nombre de rama no válido: "));
        }
    }

    #[test]
    fn f_05_recorta_espacios_exteriores() {
        assert_eq!(BranchName::new("  dev  ").unwrap().value(), "dev");
    }
}
