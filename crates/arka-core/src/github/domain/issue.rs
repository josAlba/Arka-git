//! F-13.5: issues abiertas, detalle, creación y rama desde una issue.

use crate::shared::{AppResult, fail};
use crate::version_control::domain::BranchName;

use super::pull_request::normalize_list;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub number: u32,
    pub title: String,
    pub author: String,
    pub author_avatar: Option<String>,
    pub author_email: Option<String>,
    pub url: String,
    pub updated_at: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
}

/// F-13.5: detalle de una issue con su cuerpo Markdown en crudo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueDetail {
    pub issue: Issue,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueDraft {
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
}

impl IssueDraft {
    pub fn validated(
        title: &str,
        body: &str,
        labels: &[String],
        assignees: &[String],
    ) -> AppResult<Self> {
        let title = title.trim();
        if title.is_empty() {
            return fail("gh.issue-title-required", "Escribe un título para la issue");
        }
        Ok(Self {
            title: title.to_string(),
            body: body.trim_end().to_string(),
            labels: normalize_list(labels),
            assignees: normalize_list(assignees),
        })
    }
}

pub fn validate_issue_number(number: u32) -> AppResult<u32> {
    if number == 0 {
        return fail("gh.invalid-number", "El número de la issue no es válido");
    }
    Ok(number)
}

/// F-13.5: datos validados para crear una rama local desde una issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueBranchDraft {
    pub number: u32,
    pub branch: String,
    pub base: String,
}

impl IssueBranchDraft {
    /// Reutiliza las reglas de `BranchName` (F-05) y exige una base utilizable por `gh`/git.
    pub fn validated(number: u32, branch: &str, base: &str) -> AppResult<Self> {
        let number = validate_issue_number(number)?;
        let name = BranchName::new(branch)?;
        let base = base.trim();
        if base.is_empty() {
            return fail("gh.base-required", "Elige la rama base de la nueva rama");
        }
        if base.starts_with('-') {
            return fail("gh.invalid-base", "La rama base no es válida");
        }
        if name.value() == base {
            return fail(
                "gh.same-branch",
                "La rama nueva y la rama base no pueden ser la misma",
            );
        }
        Ok(Self {
            number,
            branch: name.value().to_string(),
            base: base.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_13_5_el_borrador_de_issue_exige_titulo_y_normaliza_listas() {
        let draft = IssueDraft::validated(
            " Fallo ",
            "detalle\n",
            &[" bug ".into()],
            &[" hubot ".into()],
        )
        .unwrap();
        assert_eq!(draft.title, "Fallo");
        assert_eq!(draft.body, "detalle");
        assert_eq!(draft.labels, vec!["bug"]);
        assert_eq!(draft.assignees, vec!["hubot"]);
        assert_eq!(
            IssueDraft::validated("  ", "", &[], &[]).unwrap_err().code,
            "gh.issue-title-required"
        );
    }

    #[test]
    fn f_13_5_el_borrador_de_rama_desde_issue_valida_numero_rama_y_base() {
        let draft = IssueBranchDraft::validated(45, " feature/45-fallo ", " develop ").unwrap();
        assert_eq!(draft.number, 45);
        assert_eq!(draft.branch, "feature/45-fallo");
        assert_eq!(draft.base, "develop");

        let cases = [
            (0, "feature/45-x", "develop", "gh.invalid-number"),
            (45, "mal nombre", "develop", "branch.invalid-name"),
            (45, "feature/45-x", "  ", "gh.base-required"),
            (45, "feature/45-x", "--force", "gh.invalid-base"),
            (45, "develop", "develop", "gh.same-branch"),
        ];
        for (number, branch, base, code) in cases {
            let e = IssueBranchDraft::validated(number, branch, base).unwrap_err();
            assert_eq!(e.code, code, "{number} {branch} {base}");
        }
    }
}
