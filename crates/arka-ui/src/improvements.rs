//! F-41: lógica pura del panel de mejoras con IA (filtros, grupos, insignias y textos). Sin DOM.

use arka_contract::{
    AiCodeEstimateDto, AiLikelihoodDto, ImprovementCategoryDto, ImprovementFindingDto,
    ImprovementSeverityDto,
};

/// Severidades en el orden en que se muestran.
pub const SEVERITIES: [ImprovementSeverityDto; 3] = [
    ImprovementSeverityDto::Important,
    ImprovementSeverityDto::Minor,
    ImprovementSeverityDto::Nit,
];

/// Categorías en el orden del filtro.
pub const CATEGORIES: [ImprovementCategoryDto; 7] = [
    ImprovementCategoryDto::Simplification,
    ImprovementCategoryDto::Readability,
    ImprovementCategoryDto::Performance,
    ImprovementCategoryDto::Errors,
    ImprovementCategoryDto::Security,
    ImprovementCategoryDto::Tests,
    ImprovementCategoryDto::Architecture,
];

/// Filtros del panel de resultados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindingFilter {
    /// Severidades visibles (`important`, `minor`, `nit`).
    pub severities: [bool; 3],
    pub category: Option<ImprovementCategoryDto>,
    /// «Revisar con más cuidado»: solo bloques con estimación media o alta de código IA.
    pub careful: bool,
}

impl Default for FindingFilter {
    fn default() -> Self {
        Self {
            severities: [true; 3],
            category: None,
            careful: false,
        }
    }
}

pub fn severity_index(s: ImprovementSeverityDto) -> usize {
    match s {
        ImprovementSeverityDto::Important => 0,
        ImprovementSeverityDto::Minor => 1,
        ImprovementSeverityDto::Nit => 2,
    }
}

/// Valor estable de una categoría (para `<select>` y clases CSS).
pub fn category_value(c: ImprovementCategoryDto) -> &'static str {
    match c {
        ImprovementCategoryDto::Simplification => "simplification",
        ImprovementCategoryDto::Readability => "readability",
        ImprovementCategoryDto::Performance => "performance",
        ImprovementCategoryDto::Errors => "errors",
        ImprovementCategoryDto::Security => "security",
        ImprovementCategoryDto::Tests => "tests",
        ImprovementCategoryDto::Architecture => "architecture",
    }
}

pub fn category_from_value(v: &str) -> Option<ImprovementCategoryDto> {
    CATEGORIES.into_iter().find(|c| category_value(*c) == v)
}

pub fn severity_value(s: ImprovementSeverityDto) -> &'static str {
    match s {
        ImprovementSeverityDto::Important => "important",
        ImprovementSeverityDto::Minor => "minor",
        ImprovementSeverityDto::Nit => "nit",
    }
}

fn overlaps(f: &ImprovementFindingDto, e: &AiCodeEstimateDto) -> bool {
    if f.path != e.path {
        return false;
    }
    match (e.start_line, e.end_line) {
        (Some(s), Some(end)) => f.start_line <= end && s <= f.end_line,
        (Some(s), None) => f.start_line <= s && s <= f.end_line,
        _ => true,
    }
}

/// Estimación más alta (media o alta) que cubre el hallazgo; las bajas no se muestran.
pub fn estimate_for<'a>(
    f: &ImprovementFindingDto,
    estimates: &'a [AiCodeEstimateDto],
) -> Option<&'a AiCodeEstimateDto> {
    estimates
        .iter()
        .filter(|e| e.likelihood >= AiLikelihoodDto::Medium && overlaps(f, e))
        .max_by_key(|e| e.likelihood)
}

/// Hallazgos visibles con los filtros, sin los descartados.
pub fn visible_findings(
    findings: &[ImprovementFindingDto],
    discarded: &[String],
    filter: &FindingFilter,
    estimates: &[AiCodeEstimateDto],
) -> Vec<ImprovementFindingDto> {
    findings
        .iter()
        .filter(|f| !discarded.contains(&f.id))
        .filter(|f| filter.severities[severity_index(f.severity)])
        .filter(|f| filter.category.is_none_or(|c| c == f.category))
        .filter(|f| !filter.careful || estimate_for(f, estimates).is_some())
        .cloned()
        .collect()
}

/// Grupos no vacíos por severidad, en orden de importancia.
pub fn group_by_severity(
    list: &[ImprovementFindingDto],
) -> Vec<(ImprovementSeverityDto, Vec<ImprovementFindingDto>)> {
    SEVERITIES
        .into_iter()
        .map(|s| {
            (
                s,
                list.iter()
                    .filter(|f| f.severity == s)
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, l)| !l.is_empty())
        .collect()
}

/// Recuento por severidad (sin descartados).
pub fn severity_counts(findings: &[ImprovementFindingDto], discarded: &[String]) -> [usize; 3] {
    let mut out = [0; 3];
    for f in findings.iter().filter(|f| !discarded.contains(&f.id)) {
        out[severity_index(f.severity)] += 1;
    }
    out
}

/// Archivos con alguna estimación media o alta.
pub fn careful_files(estimates: &[AiCodeEstimateDto]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in estimates
        .iter()
        .filter(|e| e.likelihood >= AiLikelihoodDto::Medium)
    {
        if !out.contains(&e.path) {
            out.push(e.path.clone());
        }
    }
    out
}

/// `ruta:12` o `ruta:12-15`.
pub fn location(f: &ImprovementFindingDto) -> String {
    if f.end_line > f.start_line {
        format!("{}:{}-{}", f.path, f.start_line, f.end_line)
    } else {
        format!("{}:{}", f.path, f.start_line)
    }
}

/// Rango de líneas de una estimación (vacío si es de todo el archivo).
pub fn estimate_location(e: &AiCodeEstimateDto) -> String {
    match (e.start_line, e.end_line) {
        (Some(s), Some(end)) if end > s => format!("{}:{s}-{end}", e.path),
        (Some(s), _) => format!("{}:{s}", e.path),
        _ => e.path.clone(),
    }
}

/// Texto del borrador de comentario (F-33) a partir de un hallazgo.
pub fn draft_body(f: &ImprovementFindingDto) -> String {
    match &f.suggested_diff {
        Some(diff) => format!("{}\n\n```diff\n{}```", f.message, diff),
        None => f.message.clone(),
    }
}

/// Texto que se copia: cabecera con etiquetas ya traducidas, ubicación, explicación y diff.
pub fn finding_markdown(f: &ImprovementFindingDto, severity: &str, category: &str) -> String {
    format!(
        "**[{severity} · {category}]** `{}`\n\n{}",
        location(f),
        draft_body(f)
    )
}

/// Tokens abreviados: `850`, `12.3k`.
pub fn format_tokens(n: u64) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{:.1}k", n as f64 / 1000.0)
    }
}

/// Clase de cada línea del diff sugerido.
pub fn diff_line_class(line: &str) -> &'static str {
    if line.starts_with("+++") || line.starts_with("---") {
        "meta"
    } else if line.starts_with("@@") {
        "hunk"
    } else if line.starts_with('+') {
        "add"
    } else if line.starts_with('-') {
        "del"
    } else {
        "ctx"
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::{AiSignalSourceDto, FindingBasisDto};

    use super::*;

    fn finding(
        id: &str,
        severity: ImprovementSeverityDto,
        category: ImprovementCategoryDto,
        lines: (u32, u32),
    ) -> ImprovementFindingDto {
        ImprovementFindingDto {
            id: id.into(),
            category,
            severity,
            path: "src/a.rs".into(),
            start_line: lines.0,
            end_line: lines.1,
            message: format!("mensaje {id}"),
            suggested_diff: None,
            basis: FindingBasisDto::Evidence,
        }
    }

    fn estimate(lines: Option<(u32, u32)>, likelihood: AiLikelihoodDto) -> AiCodeEstimateDto {
        AiCodeEstimateDto {
            path: "src/a.rs".into(),
            start_line: lines.map(|l| l.0),
            end_line: lines.map(|l| l.1),
            likelihood,
            source: AiSignalSourceDto::Model,
            signals: vec!["Comentarios redundantes".into()],
        }
    }

    fn sample() -> Vec<ImprovementFindingDto> {
        vec![
            finding(
                "f1",
                ImprovementSeverityDto::Important,
                ImprovementCategoryDto::Security,
                (3, 5),
            ),
            finding(
                "f2",
                ImprovementSeverityDto::Minor,
                ImprovementCategoryDto::Readability,
                (20, 20),
            ),
            finding(
                "f3",
                ImprovementSeverityDto::Nit,
                ImprovementCategoryDto::Readability,
                (40, 42),
            ),
        ]
    }

    #[test]
    fn f_41_3_filtra_por_severidad_categoria_y_descartados() {
        let all = sample();
        let ids = |l: Vec<ImprovementFindingDto>| l.into_iter().map(|f| f.id).collect::<Vec<_>>();
        let mut filter = FindingFilter::default();
        assert_eq!(
            ids(visible_findings(&all, &[], &filter, &[])),
            ["f1", "f2", "f3"]
        );
        filter.severities[0] = false;
        assert_eq!(ids(visible_findings(&all, &[], &filter, &[])), ["f2", "f3"]);
        filter.category = Some(ImprovementCategoryDto::Readability);
        assert_eq!(
            ids(visible_findings(&all, &["f3".into()], &filter, &[])),
            ["f2"]
        );
        assert_eq!(severity_counts(&all, &["f3".into()]), [1, 1, 0]);
    }

    #[test]
    fn f_41_5_revisar_con_cuidado_solo_muestra_bloques_con_estimacion_media_o_alta() {
        let all = sample();
        let estimates = vec![
            estimate(Some((1, 10)), AiLikelihoodDto::Medium),
            estimate(Some((40, 41)), AiLikelihoodDto::Low),
        ];
        let filter = FindingFilter {
            careful: true,
            ..Default::default()
        };
        let got = visible_findings(&all, &[], &filter, &estimates);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "f1");
        assert!(estimate_for(&all[2], &estimates).is_none());
        let whole_file = vec![estimate(None, AiLikelihoodDto::High)];
        assert_eq!(visible_findings(&all, &[], &filter, &whole_file).len(), 3);
        assert_eq!(careful_files(&estimates), vec!["src/a.rs"]);
        assert!(careful_files(&estimates[1..]).is_empty());
    }

    #[test]
    fn f_41_3_agrupa_por_severidad_y_construye_textos() {
        let all = sample();
        let groups = group_by_severity(&all[1..]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, ImprovementSeverityDto::Minor);
        assert_eq!(location(&all[0]), "src/a.rs:3-5");
        assert_eq!(location(&all[1]), "src/a.rs:20");
        let mut with_diff = all[0].clone();
        with_diff.suggested_diff = Some("--- a/x\n+++ b/x\n".into());
        assert_eq!(
            draft_body(&with_diff),
            "mensaje f1\n\n```diff\n--- a/x\n+++ b/x\n```"
        );
        let md = finding_markdown(&all[1], "Menor", "Legibilidad");
        assert!(md.starts_with("**[Menor · Legibilidad]** `src/a.rs:20`"));
        assert_eq!(format_tokens(850), "850");
        assert_eq!(format_tokens(12_340), "12.3k");
        assert_eq!(diff_line_class("+++ b/x"), "meta");
        assert_eq!(diff_line_class("+x"), "add");
        assert_eq!(diff_line_class("-x"), "del");
        assert_eq!(diff_line_class("@@ -1 +1 @@"), "hunk");
        assert_eq!(
            category_from_value(category_value(ImprovementCategoryDto::Tests)),
            Some(ImprovementCategoryDto::Tests)
        );
        assert_eq!(
            estimate_location(&estimate(Some((1, 4)), AiLikelihoodDto::Medium)),
            "src/a.rs:1-4"
        );
        assert_eq!(
            estimate_location(&estimate(None, AiLikelihoodDto::Medium)),
            "src/a.rs"
        );
    }
}
