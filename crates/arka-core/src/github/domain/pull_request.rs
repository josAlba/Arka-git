//! F-13.2–F-13.4: PRs, checks y validación del borrador de creación.

use crate::shared::{AppResult, fail};

/// Resumen agregado de los checks de una PR.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckSummary {
    /// `success`, `failure`, `pending`, `neutral` o `none`.
    pub state: String,
    pub total: u32,
    pub passed: u32,
    pub failed: u32,
    pub pending: u32,
}

impl CheckSummary {
    pub fn none() -> Self {
        Self {
            state: "none".into(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub author: String,
    pub author_avatar: Option<String>,
    pub author_email: Option<String>,
    pub head_ref: String,
    pub base_ref: String,
    pub is_draft: bool,
    pub url: String,
    pub labels: Vec<String>,
    pub reviewers: Vec<String>,
    pub review_decision: Option<String>,
    pub updated_at: String,
    pub checks: CheckSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestCheck {
    pub name: String,
    /// `success`, `failure`, `pending`, `neutral` o `skipped`.
    pub state: String,
    pub url: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestCommit {
    pub oid: String,
    pub message: String,
    pub author: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestDetail {
    pub pull_request: PullRequest,
    pub body: String,
    pub checks: Vec<PullRequestCheck>,
    pub commits: Vec<PullRequestCommit>,
    pub mergeable: Option<String>,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
}

/// Datos necesarios para `gh pr create`, ya validados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestDraft {
    pub base: String,
    pub head: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
    pub reviewers: Vec<String>,
    pub labels: Vec<String>,
}

impl PullRequestDraft {
    /// Normaliza espacios y aplica las reglas de F-13.3 antes de llamar a `gh`.
    pub fn validated(
        base: &str,
        head: &str,
        title: &str,
        body: &str,
        draft: bool,
        reviewers: &[String],
        labels: &[String],
    ) -> AppResult<Self> {
        let base = base.trim();
        let head = head.trim();
        let title = title.trim();
        if base.is_empty() {
            return fail("gh.base-required", "Elige la rama base de la PR");
        }
        if head.is_empty() {
            return fail("gh.head-required", "Elige la rama que quieres proponer");
        }
        if base == head {
            return fail(
                "gh.same-branch",
                "La rama base y la rama propuesta no pueden ser la misma",
            );
        }
        if title.is_empty() {
            return fail("gh.title-required", "Escribe un título para la PR");
        }
        Ok(Self {
            base: base.to_string(),
            head: head.to_string(),
            title: title.to_string(),
            body: body.trim_end().to_string(),
            draft,
            reviewers: normalize_list(reviewers),
            labels: normalize_list(labels),
        })
    }
}

/// Resultado de `gh pr create`/`gh issue create`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreatedItem {
    pub number: u32,
    pub url: String,
}

/// F-13.4: el número de PR debe ser positivo.
pub fn validate_pull_request_number(number: u32) -> AppResult<u32> {
    if number == 0 {
        return fail("gh.invalid-number", "El número de la PR no es válido");
    }
    Ok(number)
}

/// Recorta, elimina vacíos y duplica sin distinguir mayúsculas.
pub(crate) fn normalize_list(values: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        if !out.iter().any(|v| v.eq_ignore_ascii_case(value)) {
            out.push(value.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_13_3_el_borrador_recorta_y_rechaza_ramas_y_titulo_vacios() {
        let base = PullRequestDraft::validated(
            " main ",
            " feature/x ",
            " Título ",
            "Cuerpo\n",
            true,
            &[" hubot ".into(), "hubot".into(), "".into()],
            &["bug".into(), " bug ".into()],
        )
        .unwrap();
        assert_eq!(base.base, "main");
        assert_eq!(base.head, "feature/x");
        assert_eq!(base.title, "Título");
        assert_eq!(base.body, "Cuerpo");
        assert!(base.draft);
        assert_eq!(base.reviewers, vec!["hubot"]);
        assert_eq!(base.labels, vec!["bug"]);

        let cases = [
            ("", "x", "t", "gh.base-required"),
            ("main", "", "t", "gh.head-required"),
            ("main", "main", "t", "gh.same-branch"),
            ("main", "x", " ", "gh.title-required"),
        ];
        for (base, head, title, code) in cases {
            let e =
                PullRequestDraft::validated(base, head, title, "", false, &[], &[]).unwrap_err();
            assert_eq!(e.code, code, "{base} {head} {title}");
        }
    }

    #[test]
    fn f_13_4_el_numero_de_pr_debe_ser_positivo() {
        assert_eq!(validate_pull_request_number(7).unwrap(), 7);
        assert_eq!(
            validate_pull_request_number(0).unwrap_err().code,
            "gh.invalid-number"
        );
    }
}
