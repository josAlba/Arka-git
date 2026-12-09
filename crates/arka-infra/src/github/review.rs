//! F-33.4/F-33.5: revisiones de PR con `gh api` (capa anticorrupción).
//!
//! - `GET repos/{owner}/{repo}/pulls/<n>/comments --paginate` devuelve uno o varios arrays JSON seguidos.
//! - `POST repos/{owner}/{repo}/pulls/<n>/reviews` recibe el cuerpo por stdin (`--input -`).

use arka_contract::ReviewSideDto;
use arka_core::review::application::{PublishedComment, ReviewSubmission};
use arka_core::shared::{AppResult, DomainError};
use serde_json::{Value, json};

fn invalid(detail: &str) -> DomainError {
    DomainError::new(
        "gh.invalid-output",
        format!("gh devolvió una respuesta inesperada: {detail}"),
    )
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn line(value: &Value, key: &str) -> Option<u32> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
}

fn id(value: &Value) -> String {
    match value.get("id") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn comment(value: &Value) -> Option<PublishedComment> {
    let path = text(value, "path");
    if path.is_empty() {
        return None;
    }
    let side = match text(value, "side").as_str() {
        "LEFT" => ReviewSideDto::Left,
        _ => ReviewSideDto::Right,
    };
    let original_commit = match text(value, "original_commit_id") {
        c if c.is_empty() => text(value, "commit_id"),
        c => c,
    };
    Some(PublishedComment {
        id: id(value),
        path,
        line: line(value, "line"),
        original_line: line(value, "original_line"),
        side,
        body: text(value, "body"),
        author: value
            .get("user")
            .map(|u| text(u, "login"))
            .unwrap_or_default(),
        url: text(value, "html_url"),
        created_at: text(value, "created_at"),
        original_commit,
    })
}

/// Comentarios de revisión de una o varias páginas (`[…][…]`).
pub fn parse_review_comments(raw: &str) -> AppResult<Vec<PublishedComment>> {
    let mut out = Vec::new();
    for page in serde_json::Deserializer::from_str(raw.trim()).into_iter::<Value>() {
        let page = page.map_err(|e| invalid(&e.to_string()))?;
        let Value::Array(items) = page else {
            return Err(invalid("se esperaba una lista de comentarios"));
        };
        out.extend(items.iter().filter_map(comment));
    }
    Ok(out)
}

/// Cuerpo JSON de `POST pulls/<n>/reviews` con `event: COMMENT`.
pub fn review_payload(review: &ReviewSubmission) -> String {
    let comments: Vec<Value> = review
        .comments
        .iter()
        .map(|c| {
            json!({
                "path": c.path,
                "line": c.line,
                "side": match c.side {
                    ReviewSideDto::Left => "LEFT",
                    ReviewSideDto::Right => "RIGHT",
                },
                "body": c.body,
            })
        })
        .collect();
    let mut body = json!({
        "commit_id": review.commit_id,
        "event": "COMMENT",
        "comments": comments,
    });
    if !review.body.is_empty() {
        body["body"] = Value::String(review.body.clone());
    }
    body.to_string()
}

/// Endpoints con los marcadores `{owner}`/`{repo}` que `gh api` rellena con el repositorio del `cwd`.
pub fn comments_endpoint(number: u32) -> String {
    format!("repos/{{owner}}/{{repo}}/pulls/{number}/comments?per_page=100")
}

pub fn reviews_endpoint(number: u32) -> String {
    format!("repos/{{owner}}/{{repo}}/pulls/{number}/reviews")
}

#[cfg(test)]
mod tests {
    use arka_core::review::application::SubmissionComment;

    use super::*;

    /// Respuesta real (recortada) de `GET /repos/o/r/pulls/7/comments`, dos páginas.
    const PAGES: &str = r#"[
  {
    "url": "https://api.github.com/repos/o/r/pulls/comments/1001",
    "pull_request_review_id": 55,
    "id": 1001,
    "diff_hunk": "@@ -10,3 +10,4 @@",
    "path": "src/a.rs",
    "commit_id": "cccccccccccccccccccccccccccccccccccccccc",
    "original_commit_id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "user": { "login": "luis", "id": 9 },
    "body": "Falta validar el nombre",
    "created_at": "2026-12-01T10:00:00Z",
    "html_url": "https://github.com/o/r/pull/7#discussion_r1001",
    "line": 14,
    "original_line": 12,
    "side": "RIGHT",
    "subject_type": "line"
  },
  {
    "id": 1002,
    "path": "src/b.rs",
    "commit_id": "cccccccccccccccccccccccccccccccccccccccc",
    "original_commit_id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "user": { "login": "ana" },
    "body": "¿Por qué se borra?",
    "line": null,
    "original_line": 3,
    "side": "LEFT"
  }
]
[
  { "id": 1003, "path": "", "body": "sin ruta" },
  { "id": 1004, "path": "README.md", "body": "archivo", "line": null, "original_line": null, "subject_type": "file", "commit_id": "dddd" }
]"#;

    #[test]
    fn f_33_5_lee_los_comentarios_de_varias_paginas() {
        let list = parse_review_comments(PAGES).unwrap();
        assert_eq!(list.len(), 3);
        let first = &list[0];
        assert_eq!(first.id, "1001");
        assert_eq!(first.path, "src/a.rs");
        assert_eq!((first.line, first.original_line), (Some(14), Some(12)));
        assert_eq!(first.side, ReviewSideDto::Right);
        assert_eq!(first.author, "luis");
        assert_eq!(first.original_commit, "a".repeat(40));
        assert_eq!(first.url, "https://github.com/o/r/pull/7#discussion_r1001");
        assert_eq!(list[1].side, ReviewSideDto::Left);
        assert_eq!(list[1].line, None);
        // Sin `original_commit_id` se usa `commit_id`.
        assert_eq!(list[2].original_commit, "dddd");
        assert_eq!(list[2].original_line, None);
    }

    #[test]
    fn f_33_5_una_lista_vacia_o_salida_invalida() {
        assert!(parse_review_comments("[]").unwrap().is_empty());
        assert!(parse_review_comments("").unwrap().is_empty());
        assert_eq!(
            parse_review_comments("{\"message\":\"Not Found\"}")
                .unwrap_err()
                .code,
            "gh.invalid-output"
        );
        assert_eq!(
            parse_review_comments("no es json").unwrap_err().code,
            "gh.invalid-output"
        );
    }

    #[test]
    fn f_33_4_el_cuerpo_de_la_revision_lleva_commit_evento_y_comentarios() {
        let review = ReviewSubmission {
            commit_id: "c".repeat(40),
            body: "Gracias".into(),
            comments: vec![
                SubmissionComment {
                    path: "src/a.rs".into(),
                    line: 12,
                    side: ReviewSideDto::Right,
                    body: "Falta \"validar\"".into(),
                },
                SubmissionComment {
                    path: "src/b.rs".into(),
                    line: 3,
                    side: ReviewSideDto::Left,
                    body: "¿Por qué?".into(),
                },
            ],
        };
        let v: Value = serde_json::from_str(&review_payload(&review)).unwrap();
        assert_eq!(v["event"], "COMMENT");
        assert_eq!(v["commit_id"], "c".repeat(40));
        assert_eq!(v["body"], "Gracias");
        assert_eq!(
            v["comments"],
            json!([
                {"path": "src/a.rs", "line": 12, "side": "RIGHT", "body": "Falta \"validar\""},
                {"path": "src/b.rs", "line": 3, "side": "LEFT", "body": "¿Por qué?"}
            ])
        );
        let no_body = ReviewSubmission {
            body: String::new(),
            ..review
        };
        let v: Value = serde_json::from_str(&review_payload(&no_body)).unwrap();
        assert!(v.get("body").is_none());
    }

    #[test]
    fn f_33_4_los_endpoints_usan_los_marcadores_de_gh() {
        assert_eq!(
            comments_endpoint(7),
            "repos/{owner}/{repo}/pulls/7/comments?per_page=100"
        );
        assert_eq!(reviews_endpoint(7), "repos/{owner}/{repo}/pulls/7/reviews");
    }
}
