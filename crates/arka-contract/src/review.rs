//! Revisión de código (F-33).

use serde::{Deserialize, Serialize};

/// F-33.1: qué se revisa. Con `pr` es una PR de GitHub; sin ella, una rama frente a su base.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewTargetDto {
    pub base: String,
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u32>,
}

/// F-33.2: estado de un archivo en la revisión.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewFileStateDto {
    #[default]
    Pending,
    Reviewed,
    /// Se marcó como revisado, pero su contenido cambió después.
    Changed,
}

/// F-33.2: archivo cambiado con su blob en el head y su estado de revisión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFileDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    /// A, M, D, R…
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    /// Hash del blob en el head (vacío si el archivo se borró).
    pub blob: String,
    pub state: ReviewFileStateDto,
}

/// F-33.3: lado del diff de un comentario (`right` = versión nueva).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSideDto {
    Left,
    #[default]
    Right,
}

/// F-33.7: ¿se ha corregido lo comentado desde el commit del comentario?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FixStatusDto {
    /// Hecho sobre el head actual: no hay nada que seguir.
    #[default]
    Current,
    /// Hay commits nuevos, pero no tocan las líneas comentadas.
    Pending,
    /// Las líneas comentadas cambiaron (o el archivo se borró) desde el comentario.
    PossiblyFixed,
    /// El commit del comentario no está en local.
    Unknown,
}

/// F-33.3/F-33.5: comentario de revisión (borrador local o publicado en la PR).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentDto {
    pub id: String,
    pub path: String,
    pub line: u32,
    pub side: ReviewSideDto,
    pub body: String,
    /// Commit head sobre el que se escribió.
    pub commit: String,
    /// `true` = borrador local; `false` = publicado en la forja.
    pub draft: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub created_at: String,
    pub fix_status: FixStatusDto,
}

/// F-33.1: revisión abierta: comparación, archivos con su estado y borradores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDto {
    pub target: ReviewTargetDto,
    pub base_hash: String,
    pub head_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_base: Option<String>,
    pub files: Vec<ReviewFileDto>,
    pub reviewed: u32,
    pub total: u32,
    pub drafts: Vec<ReviewCommentDto>,
}

/// F-33.1: abre (o recarga) la revisión de una PR o rama.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewOpen {
    pub repo: String,
    pub target: ReviewTargetDto,
}
message!(ReviewOpen, "review.open", Query, ReviewDto);

/// F-33.2: marca o desmarca un archivo como revisado en su blob actual.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkReviewFile {
    pub repo: String,
    pub target: ReviewTargetDto,
    pub path: String,
    pub blob: String,
    pub reviewed: bool,
}
message!(MarkReviewFile, "review.markFile", Command, ());

/// F-33.3: crea (sin `id`) o edita un borrador. Devuelve su id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveReviewDraft {
    pub repo: String,
    pub target: ReviewTargetDto,
    #[serde(default)]
    pub id: Option<String>,
    pub path: String,
    pub line: u32,
    #[serde(default)]
    pub side: ReviewSideDto,
    pub body: String,
    /// Commit head sobre el que se comenta.
    pub commit: String,
}
message!(SaveReviewDraft, "review.saveDraft", Command, String);

/// F-33.3: elimina un borrador.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteReviewDraft {
    pub repo: String,
    pub target: ReviewTargetDto,
    pub id: String,
}
message!(DeleteReviewDraft, "review.deleteDraft", Command, ());

/// F-33.4: publica todos los borradores como una única revisión de la PR.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishReview {
    pub repo: String,
    pub target: ReviewTargetDto,
    /// Comentario general opcional.
    #[serde(default)]
    pub body: String,
}
message!(PublishReview, "review.publish", Command, ());

/// F-33.5: comentarios de revisión publicados en la PR, con su seguimiento frente al head.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewPrComments {
    pub repo: String,
    pub target: ReviewTargetDto,
}
message!(
    ReviewPrComments,
    "review.prComments",
    Query,
    Vec<ReviewCommentDto>
);

/// F-33.6: gravedad de un hallazgo de la IA.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSeverityDto {
    #[default]
    Info,
    Warning,
    Error,
}

/// F-33.6: comentario sugerido por la IA (nunca se publica sin pasar a borrador).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSuggestionDto {
    pub path: String,
    pub line: u32,
    pub side: ReviewSideDto,
    pub severity: ReviewSeverityDto,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

/// F-33.6: sugerencias de la IA y qué parte del cambio no cubren.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiReviewReportDto {
    pub suggestions: Vec<ReviewSuggestionDto>,
    /// Archivos que no se envían: política de secretos, lockfiles o binarios.
    #[serde(default)]
    pub omitted: Vec<String>,
    /// Archivos recortados o que no caben en el presupuesto.
    #[serde(default)]
    pub truncated: Vec<String>,
    /// La respuesta del modelo llegó cortada o ilegible: pueden faltar sugerencias.
    #[serde(default)]
    pub incomplete: bool,
}

/// F-33.6: «Revisar con IA» todo el cambio o un archivo (`path`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewWithAi {
    pub repo: String,
    pub target: ReviewTargetDto,
    #[serde(default)]
    pub path: Option<String>,
}
message!(ReviewWithAi, "review.ai", Query, AiReviewReportDto);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_33_revision_serializa_en_camel_case_con_estados_estables() {
        let q: ReviewOpen = serde_json::from_str(
            r#"{"repo":"/r","target":{"base":"origin/main","head":"origin/x","pr":12}}"#,
        )
        .unwrap();
        assert_eq!(q.target.pr, Some(12));
        assert_eq!(ReviewOpen::TYPE, "review.open");
        let draft: SaveReviewDraft = serde_json::from_str(
            r#"{"repo":"/r","target":{"base":"main","head":"x"},"path":"a.rs","line":3,"body":"b","commit":"c"}"#,
        )
        .unwrap();
        assert_eq!(draft.side, ReviewSideDto::Right);
        assert_eq!(draft.id, None);
        let comment = ReviewCommentDto {
            id: "d1".into(),
            path: "a.rs".into(),
            line: 3,
            side: ReviewSideDto::Left,
            body: "b".into(),
            commit: "c".into(),
            draft: true,
            author: None,
            url: None,
            created_at: String::new(),
            fix_status: FixStatusDto::PossiblyFixed,
        };
        let json = serde_json::to_value(&comment).unwrap();
        assert_eq!(json["fixStatus"], "possibly-fixed");
        assert_eq!(json["side"], "left");
        assert!(json.get("author").is_none());
        assert_eq!(
            serde_json::to_value(ReviewFileStateDto::Changed).unwrap(),
            "changed"
        );
        assert_eq!(
            serde_json::to_value(ReviewSeverityDto::Warning).unwrap(),
            "warning"
        );
        let target = serde_json::to_value(ReviewTargetDto {
            base: "main".into(),
            head: "x".into(),
            pr: None,
        })
        .unwrap();
        assert!(target.get("pr").is_none());
    }
}
