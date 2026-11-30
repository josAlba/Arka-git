//! Value object `CommitMessage` (F-04.4, F-04.5).

use crate::shared::{AppResult, fail};

/// Longitud máxima recomendada del resumen.
pub const SUMMARY_MAX: usize = 72;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitMessageWarning {
    SummaryTooLong,
    SummaryEndsWithPeriod,
}

impl CommitMessageWarning {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SummaryTooLong => "summary-too-long",
            Self::SummaryEndsWithPeriod => "summary-ends-with-period",
        }
    }
}

/// Cabecera Conventional Commits: `type(scope)!: description`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConventionalHeader {
    pub kind: String,
    pub scope: Option<String>,
    pub breaking: bool,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitMessage {
    summary: String,
    body: String,
}

impl CommitMessage {
    pub fn new(summary: &str, body: &str) -> AppResult<Self> {
        let s = summary.trim();
        if s.is_empty() {
            return fail("commit.empty-summary", "Escribe un resumen para el commit");
        }
        if s.contains('\n') {
            return fail(
                "commit.multiline-summary",
                "El resumen debe ser una sola línea",
            );
        }
        Ok(Self {
            summary: s.to_string(),
            body: body.trim().to_string(),
        })
    }

    /// Separa un mensaje completo en resumen (primera línea) y cuerpo.
    pub fn parse(full: &str) -> AppResult<Self> {
        let normalized = full.replace("\r\n", "\n");
        let (first, rest) = normalized
            .split_once('\n')
            .unwrap_or((normalized.as_str(), ""));
        Self::new(first, rest)
    }

    pub fn summary(&self) -> &str {
        &self.summary
    }

    pub fn body(&self) -> &str {
        &self.body
    }

    pub fn warnings(&self) -> Vec<CommitMessageWarning> {
        let mut w = Vec::new();
        if self.summary.chars().count() > SUMMARY_MAX {
            w.push(CommitMessageWarning::SummaryTooLong);
        }
        if self.summary.ends_with('.') {
            w.push(CommitMessageWarning::SummaryEndsWithPeriod);
        }
        w
    }

    /// Equivale a `^(\w+)(?:\(([^)]+)\))?(!)?: (.+)$`.
    pub fn conventional(&self) -> Option<ConventionalHeader> {
        let s = self.summary.as_str();
        let kind_len = s
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(s.len());
        if kind_len == 0 {
            return None;
        }
        let (kind, mut rest) = s.split_at(kind_len);
        let mut scope = None;
        if let Some(after) = rest.strip_prefix('(') {
            let close = after.find(')')?;
            if close == 0 {
                return None;
            }
            scope = Some(after[..close].to_string());
            rest = &after[close + 1..];
        }
        let breaking = rest.starts_with('!');
        if breaking {
            rest = &rest[1..];
        }
        let description = rest.strip_prefix(": ")?;
        if description.is_empty() {
            return None;
        }
        Some(ConventionalHeader {
            kind: kind.to_string(),
            scope,
            breaking,
            description: description.to_string(),
        })
    }
}

impl std::fmt::Display for CommitMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.body.is_empty() {
            f.write_str(&self.summary)
        } else {
            write!(f, "{}\n\n{}", self.summary, self.body)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_04_5_rechaza_resumen_vacio() {
        assert_eq!(
            CommitMessage::new("   ", "cuerpo").unwrap_err().code,
            "commit.empty-summary"
        );
    }

    #[test]
    fn f_04_4_compone_resumen_y_cuerpo_separados_por_linea_en_blanco() {
        assert_eq!(
            CommitMessage::new(" feat: login ", " detalle \n")
                .unwrap()
                .to_string(),
            "feat: login\n\ndetalle"
        );
    }

    #[test]
    fn f_04_4_sin_cuerpo_solo_devuelve_el_resumen() {
        assert_eq!(
            CommitMessage::new("fix: x", "").unwrap().to_string(),
            "fix: x"
        );
    }

    #[test]
    fn f_04_4_avisa_si_el_resumen_supera_72_o_termina_en_punto() {
        let m = CommitMessage::new(&format!("{}.", "a".repeat(73)), "").unwrap();
        assert_eq!(
            m.warnings(),
            vec![
                CommitMessageWarning::SummaryTooLong,
                CommitMessageWarning::SummaryEndsWithPeriod
            ]
        );
        assert_eq!(
            CommitMessageWarning::SummaryTooLong.as_str(),
            "summary-too-long"
        );
        assert_eq!(
            CommitMessageWarning::SummaryEndsWithPeriod.as_str(),
            "summary-ends-with-period"
        );
        assert!(
            CommitMessage::new(&"ñ".repeat(72), "")
                .unwrap()
                .warnings()
                .is_empty()
        );
    }

    #[test]
    fn f_04_5_rechaza_resumen_multilinea() {
        assert_eq!(
            CommitMessage::new("a\nb", "").unwrap_err().code,
            "commit.multiline-summary"
        );
    }

    #[test]
    fn parsea_conventional_commits() {
        let m = CommitMessage::new("feat(auth)!: añade login", "").unwrap();
        assert_eq!(
            m.conventional(),
            Some(ConventionalHeader {
                kind: "feat".into(),
                scope: Some("auth".into()),
                breaking: true,
                description: "añade login".into()
            })
        );
        let simple = CommitMessage::new("fix: x", "")
            .unwrap()
            .conventional()
            .unwrap();
        assert_eq!(
            (simple.kind.as_str(), simple.scope, simple.breaking),
            ("fix", None, false)
        );
        assert_eq!(
            CommitMessage::new("Arregla cosas", "")
                .unwrap()
                .conventional(),
            None
        );
        assert_eq!(
            CommitMessage::new("feat(: x", "").unwrap().conventional(),
            None
        );
        assert_eq!(
            CommitMessage::new("feat:x", "").unwrap().conventional(),
            None
        );
    }

    #[test]
    fn parse_separa_un_mensaje_completo() {
        let m = CommitMessage::parse("fix: a\r\n\r\nlinea 1\nlinea 2").unwrap();
        assert_eq!(m.summary(), "fix: a");
        assert_eq!(m.body(), "linea 1\nlinea 2");
    }
}
