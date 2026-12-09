//! Versión SemVer de la aplicación (F-34.1).
//!
//! Solo lo necesario para decidir si una release es más nueva: `MAYOR.MENOR.PARCHE`, prefijo `v`
//! opcional, pre-release (`-beta.1`) y metadatos de compilación (`+abc`, que no cuentan).

use std::cmp::Ordering;
use std::fmt;

use crate::shared::{AppResult, DomainError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppVersion {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// Identificadores de pre-release (`["beta", "1"]`); vacío = versión estable.
    pub pre: Vec<String>,
}

impl AppVersion {
    pub fn parse(text: &str) -> AppResult<Self> {
        let invalid = || {
            DomainError::new(
                "updates.invalid-version",
                format!("«{text}» no es una versión válida (MAYOR.MENOR.PARCHE)"),
            )
        };
        let trimmed = text.trim();
        let trimmed = trimmed.strip_prefix(['v', 'V']).unwrap_or(trimmed);
        let core_and_pre = trimmed.split('+').next().unwrap_or_default();
        let (core, pre) = match core_and_pre.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (core_and_pre, None),
        };
        let numbers = core
            .split('.')
            .map(|n| {
                let valid = !n.is_empty()
                    && n.chars().all(|c| c.is_ascii_digit())
                    && (n == "0" || !n.starts_with('0'));
                valid.then(|| n.parse::<u64>().ok()).flatten()
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(invalid)?;
        let [major, minor, patch] = numbers[..] else {
            return Err(invalid());
        };
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => {
                let ids: Vec<String> = pre.split('.').map(str::to_string).collect();
                let valid = ids.iter().all(|id| {
                    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                });
                if !valid {
                    return Err(invalid());
                }
                ids
            }
        };
        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    /// ¿`self` es estrictamente más nueva que `other`?
    pub fn is_newer_than(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Greater
    }
}

fn compare_identifier(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(a), Ok(b)) => a.cmp(&b),
        // SemVer §11: los identificadores numéricos van antes que los alfanuméricos.
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

impl Ord for AppVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // Una pre-release es anterior a su versión estable.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self
                    .pre
                    .iter()
                    .zip(&other.pre)
                    .map(|(a, b)| compare_identifier(a, b))
                    .find(|ord| *ord != Ordering::Equal)
                    .unwrap_or_else(|| self.pre.len().cmp(&other.pre.len())),
            })
    }
}

impl PartialOrd for AppVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for AppVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> AppVersion {
        AppVersion::parse(text).unwrap()
    }

    #[test]
    fn f_34_1_lee_versiones_con_prefijo_pre_release_y_metadatos() {
        assert_eq!(v("0.12.0").to_string(), "0.12.0");
        assert_eq!(v("v1.2.3").to_string(), "1.2.3");
        assert_eq!(v(" 1.0.0-beta.2 ").to_string(), "1.0.0-beta.2");
        assert_eq!(v("1.0.0+build.5"), v("1.0.0"));
        assert!(v("1.0.0-rc.1").is_prerelease());
        assert!(!v("1.0.0").is_prerelease());
    }

    #[test]
    fn f_34_1_rechaza_versiones_mal_formadas() {
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "a.b.c",
            "01.2.3",
            "1.2.3-",
            "1.2.3-be..ta",
            "1.-2.3",
        ] {
            let e = AppVersion::parse(bad).unwrap_err();
            assert_eq!(e.code, "updates.invalid-version", "{bad:?}");
        }
    }

    #[test]
    fn f_34_1_compara_numericamente_y_no_como_texto() {
        assert!(v("0.10.0").is_newer_than(&v("0.9.9")));
        assert!(v("1.0.0").is_newer_than(&v("0.99.99")));
        assert!(v("0.12.1").is_newer_than(&v("0.12.0")));
        assert!(!v("0.12.0").is_newer_than(&v("0.12.0")));
        assert!(!v("0.11.9").is_newer_than(&v("0.12.0")));
    }

    #[test]
    fn f_34_1_una_pre_release_es_anterior_a_su_estable() {
        assert!(v("1.0.0").is_newer_than(&v("1.0.0-rc.1")));
        assert!(v("1.0.0-rc.1").is_newer_than(&v("1.0.0-beta.11")));
        assert!(v("1.0.0-beta.11").is_newer_than(&v("1.0.0-beta.2")));
        assert!(v("1.0.0-beta").is_newer_than(&v("1.0.0-alpha.1")));
        assert!(v("1.0.0-alpha.1").is_newer_than(&v("1.0.0-alpha")));
        assert!(v("1.0.0-alpha.beta").is_newer_than(&v("1.0.0-alpha.1")));
        assert!(v("1.0.1-alpha").is_newer_than(&v("1.0.0")));
    }
}
