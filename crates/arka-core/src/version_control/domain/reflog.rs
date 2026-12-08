//! F-25.1: entradas del reflog tal como las entrega el adaptador de git.

use arka_contract::{ReflogActionDto, ReflogEntryDto};

/// Una entrada de `git reflog` ya interpretada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflogEntry {
    pub selector: String,
    pub hash: String,
    pub action: ReflogActionDto,
    pub message: String,
    /// ISO 8601.
    pub date: String,
}

impl ReflogEntry {
    pub fn to_dto(&self) -> ReflogEntryDto {
        ReflogEntryDto {
            selector: self.selector.clone(),
            short_hash: self.hash.get(..7).unwrap_or(&self.hash).to_string(),
            hash: self.hash.clone(),
            action: self.action,
            message: self.message.clone(),
            date: self.date.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_25_el_dto_lleva_el_hash_corto() {
        let e = ReflogEntry {
            selector: "HEAD@{0}".into(),
            hash: "0123456789abcdef".into(),
            action: ReflogActionDto::Commit,
            message: "feat: x".into(),
            date: "2026-12-08T10:00:00+01:00".into(),
        };
        let dto = e.to_dto();
        assert_eq!(dto.short_hash, "0123456");
        assert_eq!(dto.selector, "HEAD@{0}");
    }
}
