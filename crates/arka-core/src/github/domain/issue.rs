//! F-13.5 (parcial): issues abiertas y creación básica.

use crate::shared::{AppResult, fail};

use super::pull_request::normalize_list;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub number: u32,
    pub title: String,
    pub author: String,
    pub url: String,
    pub updated_at: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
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
}
