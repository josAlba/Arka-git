//! F-33.2/F-33.3: estado local de las revisiones (`review-state.json`).
//!
//! Por repositorio y revisión (clave de [`super::ReviewTarget::key`]) guarda los archivos revisados con
//! el blob que se revisó y los comentarios en borrador. Nunca contiene secretos.

use std::collections::BTreeMap;

use arka_contract::{FixStatusDto, ReviewCommentDto, ReviewFileStateDto, ReviewSideDto};
use serde::{Deserialize, Serialize};

use crate::shared::{AppResult, RepoRelativePath, fail};

/// Longitud máxima del texto de un comentario (la de GitHub).
pub const MAX_COMMENT_LEN: usize = 65_536;

/// Comentario en borrador validado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftComment {
    pub id: String,
    pub path: String,
    pub line: u32,
    #[serde(default)]
    pub side: ReviewSideDto,
    pub body: String,
    /// Commit head sobre el que se escribió (F-33.7).
    pub commit: String,
    #[serde(default)]
    pub created_at: String,
}

/// Datos de un borrador antes de validarlos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftInput<'a> {
    pub path: &'a str,
    pub line: u32,
    pub side: ReviewSideDto,
    pub body: &'a str,
    pub commit: &'a str,
}

fn is_commit_hash(s: &str) -> bool {
    (7..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

impl DraftComment {
    pub fn new(id: String, input: DraftInput<'_>, created_at: String) -> AppResult<Self> {
        let path = RepoRelativePath::parse(
            input.path.trim(),
            "review.invalid-path",
            format!("Ruta no válida: {}", input.path),
        )?
        .into_inner();
        if input.line == 0 {
            return fail("review.invalid-line", "La línea debe ser 1 o mayor");
        }
        let body = input.body.trim();
        if body.is_empty() {
            return fail("review.empty-comment", "Escribe el comentario");
        }
        if body.chars().count() > MAX_COMMENT_LEN {
            return fail(
                "review.comment-too-long",
                "El comentario es demasiado largo (máximo 65 536 caracteres)",
            );
        }
        let commit = input.commit.trim();
        if !is_commit_hash(commit) {
            return fail("review.invalid-commit", "Commit del comentario no válido");
        }
        Ok(Self {
            id,
            path,
            line: input.line,
            side: input.side,
            body: body.to_string(),
            commit: commit.to_string(),
            created_at,
        })
    }

    pub fn to_dto(&self, fix_status: FixStatusDto) -> ReviewCommentDto {
        ReviewCommentDto {
            id: self.id.clone(),
            path: self.path.clone(),
            line: self.line,
            side: self.side,
            body: self.body.clone(),
            commit: self.commit.clone(),
            draft: true,
            author: None,
            url: None,
            created_at: self.created_at.clone(),
            fix_status,
        }
    }
}

/// Estado de una revisión.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRecord {
    /// Ruta → blob revisado.
    #[serde(default)]
    pub reviewed: BTreeMap<String, String>,
    #[serde(default)]
    pub drafts: Vec<DraftComment>,
}

impl ReviewRecord {
    fn is_empty(&self) -> bool {
        self.reviewed.is_empty() && self.drafts.is_empty()
    }
}

/// Documento persistido: repositorio → clave de revisión → estado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewBook {
    #[serde(default)]
    pub repos: BTreeMap<String, BTreeMap<String, ReviewRecord>>,
}

impl ReviewBook {
    pub fn record(&self, repo: &str, key: &str) -> Option<&ReviewRecord> {
        self.repos.get(repo)?.get(key)
    }

    fn record_mut(&mut self, repo: &str, key: &str) -> &mut ReviewRecord {
        self.repos
            .entry(repo.to_string())
            .or_default()
            .entry(key.to_string())
            .or_default()
    }

    /// Quita revisiones y repositorios vacíos para que el JSON no crezca sin límite.
    fn prune(&mut self, repo: &str, key: &str) {
        if let Some(records) = self.repos.get_mut(repo) {
            if records.get(key).is_some_and(ReviewRecord::is_empty) {
                records.remove(key);
            }
            if records.is_empty() {
                self.repos.remove(repo);
            }
        }
    }

    /// F-33.2: marca (con el blob actual) o desmarca un archivo.
    pub fn mark(&mut self, repo: &str, key: &str, path: &str, blob: &str, reviewed: bool) {
        let record = self.record_mut(repo, key);
        if reviewed {
            record.reviewed.insert(path.to_string(), blob.to_string());
        } else {
            record.reviewed.remove(path);
        }
        self.prune(repo, key);
    }

    /// F-33.2: revisado solo si se revisó exactamente este blob; si cambió, «Changed».
    pub fn file_state(&self, repo: &str, key: &str, path: &str, blob: &str) -> ReviewFileStateDto {
        match self.record(repo, key).and_then(|r| r.reviewed.get(path)) {
            Some(seen) if seen == blob => ReviewFileStateDto::Reviewed,
            Some(_) => ReviewFileStateDto::Changed,
            None => ReviewFileStateDto::Pending,
        }
    }

    pub fn drafts(&self, repo: &str, key: &str) -> &[DraftComment] {
        self.record(repo, key).map_or(&[], |r| r.drafts.as_slice())
    }

    /// F-33.3: añade un borrador nuevo o sustituye el de su mismo id (conserva la fecha de creación).
    pub fn save_draft(
        &mut self,
        repo: &str,
        key: &str,
        draft: DraftComment,
        is_new: bool,
    ) -> AppResult<()> {
        let record = self.record_mut(repo, key);
        match record.drafts.iter_mut().find(|d| d.id == draft.id) {
            Some(existing) => {
                let created_at = std::mem::take(&mut existing.created_at);
                *existing = DraftComment {
                    created_at,
                    ..draft
                };
            }
            None if is_new => record.drafts.push(draft),
            None => {
                self.prune(repo, key);
                return fail("review.draft-not-found", "Ese borrador ya no existe");
            }
        }
        Ok(())
    }

    /// F-33.3: elimina un borrador.
    pub fn delete_draft(&mut self, repo: &str, key: &str, id: &str) -> AppResult<()> {
        let record = self.record_mut(repo, key);
        let before = record.drafts.len();
        record.drafts.retain(|d| d.id != id);
        let removed = record.drafts.len() != before;
        self.prune(repo, key);
        if removed {
            Ok(())
        } else {
            fail("review.draft-not-found", "Ese borrador ya no existe")
        }
    }

    /// F-33.4: quita los borradores ya publicados.
    pub fn remove_drafts(&mut self, repo: &str, key: &str, ids: &[String]) {
        self.record_mut(repo, key)
            .drafts
            .retain(|d| !ids.contains(&d.id));
        self.prune(repo, key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    fn input(body: &str) -> DraftInput<'_> {
        DraftInput {
            path: "src/a.rs",
            line: 12,
            side: ReviewSideDto::Right,
            body,
            commit: HEAD,
        }
    }

    fn draft(id: &str, body: &str) -> DraftComment {
        DraftComment::new(id.into(), input(body), "2026-12-09T10:00:00Z".into()).unwrap()
    }

    #[test]
    fn f_33_2_un_archivo_revisado_vuelve_a_pendiente_si_cambia_su_blob() {
        let mut book = ReviewBook::default();
        assert_eq!(
            book.file_state("/r", "pr#1", "a.rs", "b1"),
            ReviewFileStateDto::Pending
        );
        book.mark("/r", "pr#1", "a.rs", "b1", true);
        assert_eq!(
            book.file_state("/r", "pr#1", "a.rs", "b1"),
            ReviewFileStateDto::Reviewed
        );
        assert_eq!(
            book.file_state("/r", "pr#1", "a.rs", "b2"),
            ReviewFileStateDto::Changed
        );
        // Otra revisión u otro repositorio no comparten estado.
        assert_eq!(
            book.file_state("/r", "pr#2", "a.rs", "b1"),
            ReviewFileStateDto::Pending
        );
        assert_eq!(
            book.file_state("/otro", "pr#1", "a.rs", "b1"),
            ReviewFileStateDto::Pending
        );
    }

    #[test]
    fn f_33_2_desmarcar_limpia_el_documento() {
        let mut book = ReviewBook::default();
        book.mark("/r", "pr#1", "a.rs", "b1", true);
        book.mark("/r", "pr#1", "a.rs", "b1", false);
        assert_eq!(book, ReviewBook::default());
    }

    #[test]
    fn f_33_3_valida_el_borrador() {
        assert_eq!(draft("d1", "  Falta validar  ").body, "Falta validar");
        let err = |i: DraftInput<'_>| {
            DraftComment::new("x".into(), i, String::new())
                .unwrap_err()
                .code
        };
        assert_eq!(err(input("   ")), "review.empty-comment");
        assert_eq!(
            err(input(&"x".repeat(MAX_COMMENT_LEN + 1))),
            "review.comment-too-long"
        );
        assert_eq!(
            err(DraftInput {
                line: 0,
                ..input("x")
            }),
            "review.invalid-line"
        );
        assert_eq!(
            err(DraftInput {
                path: "../x",
                ..input("x")
            }),
            "review.invalid-path"
        );
        assert_eq!(
            err(DraftInput {
                commit: "main",
                ..input("x")
            }),
            "review.invalid-commit"
        );
    }

    #[test]
    fn f_33_3_crear_editar_y_borrar_borradores() {
        let mut book = ReviewBook::default();
        book.save_draft("/r", "k", draft("d1", "uno"), true)
            .unwrap();
        book.save_draft("/r", "k", draft("d2", "dos"), true)
            .unwrap();
        let mut edited = draft("d1", "uno editado");
        edited.created_at = "otra fecha".into();
        book.save_draft("/r", "k", edited, false).unwrap();
        let drafts = book.drafts("/r", "k");
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].body, "uno editado");
        assert_eq!(drafts[0].created_at, "2026-12-09T10:00:00Z");
        assert_eq!(
            book.save_draft("/r", "k", draft("nope", "x"), false)
                .unwrap_err()
                .code,
            "review.draft-not-found"
        );
        book.delete_draft("/r", "k", "d2").unwrap();
        assert_eq!(
            book.delete_draft("/r", "k", "d2").unwrap_err().code,
            "review.draft-not-found"
        );
        book.remove_drafts("/r", "k", &["d1".to_string()]);
        assert!(book.drafts("/r", "k").is_empty());
        assert_eq!(book, ReviewBook::default());
    }

    #[test]
    fn f_33_3_el_borrador_pasa_a_dto_y_el_documento_se_persiste_en_json() {
        let d = draft("d1", "uno");
        let dto = d.to_dto(FixStatusDto::Pending);
        assert!(dto.draft);
        assert_eq!(dto.commit, HEAD);
        assert_eq!(dto.fix_status, FixStatusDto::Pending);
        let mut book = ReviewBook::default();
        book.mark("/r", "pr#1", "a.rs", "b1", true);
        book.save_draft("/r", "pr#1", d, true).unwrap();
        let json = serde_json::to_string(&book).unwrap();
        let back: ReviewBook = serde_json::from_str(&json).unwrap();
        assert_eq!(back, book);
        let legacy: ReviewBook = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy, ReviewBook::default());
    }
}
