//! Value object `CommitHash`.

use crate::shared::{AppResult, fail};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommitHash(String);

impl CommitHash {
    pub fn new(raw: &str) -> AppResult<Self> {
        let v = raw.trim().to_lowercase();
        let hex = v.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        if !hex || !(4..=64).contains(&v.len()) {
            return fail(
                "commit.invalid-hash",
                format!("\"{raw}\" no es un hash de commit válido"),
            );
        }
        Ok(Self(v))
    }

    pub fn value(&self) -> &str {
        &self.0
    }

    pub fn short(&self) -> &str {
        &self.0[..self.0.len().min(7)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acepta_sha1_y_lo_normaliza_a_minusculas() {
        let h = CommitHash::new("ABCDEF1234567890ABCDEF1234567890ABCDEF12").unwrap();
        assert_eq!(h.value(), "abcdef1234567890abcdef1234567890abcdef12");
        assert_eq!(h.short(), "abcdef1");
    }

    #[test]
    fn rechaza_hashes_invalidos() {
        for raw in ["", "xyz", "12", "-abc1234", "abc 1234"] {
            assert_eq!(
                CommitHash::new(raw).unwrap_err().code,
                "commit.invalid-hash",
                "{raw:?}"
            );
        }
    }

    #[test]
    fn igualdad_estructural() {
        assert_eq!(
            CommitHash::new("abc1234").unwrap(),
            CommitHash::new("ABC1234").unwrap()
        );
    }
}
