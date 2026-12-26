//! F-33: lógica pura de la vista «Revisión» (filtros, progreso, anclas de comentarios). Sin DOM.

use arka_contract::{
    AiReviewReportDto, FixStatusDto, PullRequestDto, ReviewCommentDto, ReviewFileDto,
    ReviewFileStateDto, ReviewSideDto, ReviewSuggestionDto, ReviewTargetDto,
};

use crate::diff::{DiffKind, DiffLine};

/// F-33.2: filtro de la lista de archivos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReviewFilter {
    #[default]
    All,
    Pending,
    Reviewed,
}

/// Archivos que muestra el filtro. «Cambió desde tu revisión» cuenta como pendiente.
pub fn filter_files(files: &[ReviewFileDto], filter: ReviewFilter) -> Vec<ReviewFileDto> {
    files
        .iter()
        .filter(|f| match filter {
            ReviewFilter::All => true,
            ReviewFilter::Pending => f.state != ReviewFileStateDto::Reviewed,
            ReviewFilter::Reviewed => f.state == ReviewFileStateDto::Reviewed,
        })
        .cloned()
        .collect()
}

/// Porcentaje entero de archivos revisados (0 si no hay archivos).
pub fn progress_percent(reviewed: u32, total: u32) -> u32 {
    (reviewed.min(total) * 100).checked_div(total).unwrap_or(0)
}

/// Marca un archivo como revisado o no en la copia local (actualización optimista) y recalcula el
/// contador.
pub fn apply_mark(files: &mut [ReviewFileDto], path: &str, reviewed: bool) -> u32 {
    for f in files.iter_mut().filter(|f| f.path == path) {
        f.state = if reviewed {
            ReviewFileStateDto::Reviewed
        } else {
            ReviewFileStateDto::Pending
        };
    }
    files
        .iter()
        .filter(|f| f.state == ReviewFileStateDto::Reviewed)
        .count() as u32
}

/// F-33.1: revisión de una PR: base y head en `origin`.
pub fn pr_target(pr: &PullRequestDto) -> ReviewTargetDto {
    ReviewTargetDto {
        base: format!("origin/{}", pr.base_ref),
        head: format!("origin/{}", pr.head_ref),
        pr: Some(pr.number),
    }
}

/// F-33.1: revisión de una rama frente a su base.
pub fn branch_target(base: &str, head: &str) -> ReviewTargetDto {
    ReviewTargetDto {
        base: base.to_string(),
        head: head.to_string(),
        pr: None,
    }
}

/// Lado y número de línea al que se ancla un comentario en una línea del diff.
pub fn line_anchor(line: &DiffLine) -> Option<(ReviewSideDto, u32)> {
    match line.kind {
        DiffKind::Del => line.old_no.map(|n| (ReviewSideDto::Left, n)),
        DiffKind::Add | DiffKind::Ctx => line.new_no.map(|n| (ReviewSideDto::Right, n)),
        DiffKind::Hunk | DiffKind::Meta => None,
    }
}

/// Comentarios (borradores y publicados) de una línea concreta.
pub fn comments_at<'a>(
    comments: &'a [ReviewCommentDto],
    path: &str,
    anchor: (ReviewSideDto, u32),
) -> Vec<&'a ReviewCommentDto> {
    comments
        .iter()
        .filter(|c| c.path == path && c.side == anchor.0 && c.line == anchor.1)
        .collect()
}

/// Clase CSS del badge de seguimiento; `None` = sin badge.
pub fn fix_class(status: FixStatusDto) -> Option<&'static str> {
    match status {
        FixStatusDto::Pending => Some("fix-pending"),
        FixStatusDto::PossiblyFixed => Some("fix-fixed"),
        FixStatusDto::Current | FixStatusDto::Unknown => None,
    }
}

/// Texto del borrador que nace de una sugerencia de la IA.
pub fn suggestion_body(s: &ReviewSuggestionDto, suggestion_label: &str) -> String {
    match s
        .suggestion
        .as_deref()
        .map(str::trim)
        .filter(|x| !x.is_empty())
    {
        Some(fix) => format!("{}\n\n{suggestion_label}: {fix}", s.message.trim()),
        None => s.message.trim().to_string(),
    }
}

/// Aviso que acompaña a las sugerencias de la IA (con los archivos afectados).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiReviewNote {
    Omitted(String),
    Truncated(String),
    Incomplete,
    Nothing,
}

/// Avisos de una revisión con IA. «Nada que comentar» solo se dice si el modelo respondió entero.
pub fn ai_review_notes(r: &AiReviewReportDto) -> Vec<AiReviewNote> {
    let mut out = Vec::new();
    if !r.omitted.is_empty() {
        out.push(AiReviewNote::Omitted(r.omitted.join(", ")));
    }
    if !r.truncated.is_empty() {
        out.push(AiReviewNote::Truncated(r.truncated.join(", ")));
    }
    if r.incomplete {
        out.push(AiReviewNote::Incomplete);
    } else if r.suggestions.is_empty() {
        out.push(AiReviewNote::Nothing);
    }
    out
}

/// Texto corto de una ref o un hash para la cabecera.
pub fn target_label(target: &ReviewTargetDto) -> String {
    format!("{}…{}", target.base, target.head)
}

/// GitHub identifica los merges y squash con estos dos formatos.
pub fn pull_number(summary: &str) -> Option<u32> {
    let n = if let Some(rest) = summary.strip_prefix("Merge pull request #") {
        rest.split_whitespace().next()?
    } else {
        summary.strip_suffix(')')?.rsplit_once("(#")?.1
    };
    n.parse().ok().filter(|n| *n > 0)
}

/// En un merge de GitHub, seguir el segundo padre hasta encontrar el historial
/// del primero. Si falta la intersección en esta página, no inferir pertenencia.
pub fn merged_topics<'a, P: Iterator<Item = &'a str>>(
    rows: impl Iterator<Item = (&'a str, P, &'a str)>,
) -> std::collections::BTreeMap<&'a str, u32> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut parents = BTreeMap::new();
    let mut merges = Vec::new();
    for (hash, mut refs, summary) in rows {
        if let Some(first) = refs.next() {
            parents.insert(hash, first);
            if let Some(second) = refs.next()
                && refs.next().is_none()
                && let Some(number) = pull_number(summary)
            {
                merges.push((first, second, number));
            }
        }
    }
    let mut groups = BTreeMap::new();
    for (mut base, mut topic, number) in merges.into_iter().rev() {
        let mut common = BTreeSet::new();
        while common.insert(base) {
            let Some(parent) = parents.get(base) else {
                break;
            };
            base = parent;
        }
        let mut side = BTreeSet::new();
        while !common.contains(topic) && side.insert(topic) {
            let Some(parent) = parents.get(topic) else {
                break;
            };
            topic = parent;
        }
        if common.contains(topic) {
            for hash in side {
                groups.entry(hash).or_insert(number);
            }
        }
    }
    groups
}

#[test]
fn groups_only_explicit_pull_requests() {
    assert_eq!(
        pull_number("Merge pull request #425 from org/topic"),
        Some(425)
    );
    assert_eq!(pull_number("feat: publicar (#427)"), Some(427));
    assert_eq!(pull_number("fix #12"), None);
    assert_eq!(pull_number("fix (#0)"), None);
}

#[test]
fn groups_merged_topic_until_shared_history() {
    let commits = [
        (
            "merge",
            vec!["main", "b"],
            "Merge pull request #9 from dev/topic",
        ),
        ("b", vec!["a"], "second"),
        ("a", vec!["base"], "first"),
        ("main", vec!["base"], "other"),
        ("base", vec![], "initial"),
    ];
    let groups = merged_topics(commits.iter().map(|(h, p, s)| (*h, p.iter().copied(), *s)));
    assert_eq!(groups.get("a"), Some(&9));
    assert_eq!(groups.get("b"), Some(&9));
    assert!(!groups.contains_key("base"));
    assert!(!groups.contains_key("main"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse_unified_diff;

    fn file(path: &str, state: ReviewFileStateDto) -> ReviewFileDto {
        ReviewFileDto {
            path: path.into(),
            original_path: None,
            status: "M".into(),
            additions: 1,
            deletions: 0,
            blob: "b".into(),
            state,
        }
    }

    fn comment(path: &str, side: ReviewSideDto, line: u32) -> ReviewCommentDto {
        ReviewCommentDto {
            id: format!("{path}:{line}"),
            path: path.into(),
            line,
            side,
            body: "x".into(),
            commit: "c".into(),
            draft: true,
            author: None,
            url: None,
            created_at: String::new(),
            fix_status: FixStatusDto::Current,
        }
    }

    #[test]
    fn f_33_2_filtra_pendientes_y_revisados() {
        let files = vec![
            file("a", ReviewFileStateDto::Reviewed),
            file("b", ReviewFileStateDto::Pending),
            file("c", ReviewFileStateDto::Changed),
        ];
        let names = |f: ReviewFilter| -> Vec<String> {
            filter_files(&files, f)
                .into_iter()
                .map(|f| f.path)
                .collect()
        };
        assert_eq!(names(ReviewFilter::All), ["a", "b", "c"]);
        assert_eq!(names(ReviewFilter::Pending), ["b", "c"]);
        assert_eq!(names(ReviewFilter::Reviewed), ["a"]);
    }

    #[test]
    fn f_33_2_progreso_y_marcado_optimista() {
        assert_eq!(progress_percent(7, 12), 58);
        assert_eq!(progress_percent(0, 0), 0);
        assert_eq!(progress_percent(5, 3), 100);
        let mut files = vec![
            file("a", ReviewFileStateDto::Pending),
            file("b", ReviewFileStateDto::Changed),
        ];
        assert_eq!(apply_mark(&mut files, "a", true), 1);
        assert_eq!(apply_mark(&mut files, "b", true), 2);
        assert_eq!(apply_mark(&mut files, "a", false), 1);
        assert_eq!(files[0].state, ReviewFileStateDto::Pending);
    }

    #[test]
    fn f_33_1_objetivos_de_pr_y_rama() {
        let pr = PullRequestDto {
            number: 7,
            title: "t".into(),
            author: "a".into(),
            author_avatar: None,
            author_email: None,
            head_ref: "feature/x".into(),
            base_ref: "main".into(),
            is_draft: false,
            url: String::new(),
            labels: vec![],
            reviewers: vec![],
            review_decision: None,
            updated_at: String::new(),
            checks: Default::default(),
        };
        let t = pr_target(&pr);
        assert_eq!(
            (t.base.as_str(), t.head.as_str(), t.pr),
            ("origin/main", "origin/feature/x", Some(7))
        );
        let b = branch_target("main", "feature/y");
        assert_eq!(b.pr, None);
        assert_eq!(target_label(&b), "main…feature/y");
    }

    #[test]
    fn f_33_3_anclas_de_linea_y_comentarios_de_una_linea() {
        let lines = parse_unified_diff("@@ -3,2 +3,2 @@\n ctx\n-viejo\n+nuevo\n");
        let anchors: Vec<_> = lines.iter().map(line_anchor).collect();
        assert_eq!(
            anchors,
            vec![
                None,
                Some((ReviewSideDto::Right, 3)),
                Some((ReviewSideDto::Left, 4)),
                Some((ReviewSideDto::Right, 4)),
            ]
        );
        let list = vec![
            comment("a.rs", ReviewSideDto::Right, 4),
            comment("a.rs", ReviewSideDto::Left, 4),
            comment("b.rs", ReviewSideDto::Right, 4),
        ];
        let at = comments_at(&list, "a.rs", (ReviewSideDto::Right, 4));
        assert_eq!(at.len(), 1);
        assert_eq!(at[0].side, ReviewSideDto::Right);
    }

    #[test]
    fn f_33_6_avisa_de_lo_que_la_ia_no_vio_o_no_termino() {
        let mut r = AiReviewReportDto::default();
        assert_eq!(ai_review_notes(&r), [AiReviewNote::Nothing]);
        r.incomplete = true;
        assert_eq!(ai_review_notes(&r), [AiReviewNote::Incomplete]);
        r.omitted = vec![".env".into(), "Cargo.lock".into()];
        r.truncated = vec!["src/a.rs".into()];
        assert_eq!(
            ai_review_notes(&r),
            [
                AiReviewNote::Omitted(".env, Cargo.lock".into()),
                AiReviewNote::Truncated("src/a.rs".into()),
                AiReviewNote::Incomplete,
            ]
        );
    }

    #[test]
    fn f_33_6_y_f_33_7_textos_de_sugerencias_y_badges() {
        let mut s = ReviewSuggestionDto {
            path: "a".into(),
            line: 1,
            side: ReviewSideDto::Right,
            severity: Default::default(),
            message: " Falta validar ".into(),
            suggestion: Some("usa validar()".into()),
        };
        assert_eq!(
            suggestion_body(&s, "Sugerencia"),
            "Falta validar\n\nSugerencia: usa validar()"
        );
        s.suggestion = Some("  ".into());
        assert_eq!(suggestion_body(&s, "Sugerencia"), "Falta validar");
        assert_eq!(fix_class(FixStatusDto::PossiblyFixed), Some("fix-fixed"));
        assert_eq!(fix_class(FixStatusDto::Pending), Some("fix-pending"));
        assert_eq!(fix_class(FixStatusDto::Current), None);
        assert_eq!(fix_class(FixStatusDto::Unknown), None);
    }
}
