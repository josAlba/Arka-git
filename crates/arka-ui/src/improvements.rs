//! F-41: lógica pura del panel de mejoras con IA (filtros, grupos, insignias y textos). Sin DOM.

use arka_contract::{
    AiCodeEstimateDto, AiLikelihoodDto, ImprovementCategoryDto, ImprovementFindingDto,
    ImprovementSeverityDto, ImprovementsProgressDto,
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

// ───────────── Progreso del análisis en curso (F-41) ─────────────

/// Claves del JSON que marcan avance. `"aiLikelihood"` no contiene `"likelihood"` (mayúscula).
const KEYS: [&str; 5] = [
    "\"findings\"",
    "\"severity\"",
    "\"path\"",
    "\"aiLikelihood\"",
    "\"likelihood\"",
];
const MAX_KEY: usize = 14;

/// Lo que se deduce del JSON parcial que va llegando: hallazgos, estimaciones y último archivo.
/// Es incremental: cada fragmento solo se recorre una vez (más un margen para claves partidas).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamScan {
    buffer: String,
    pos: usize,
    /// Caracteres de respuesta recibidos.
    pub chars: usize,
    /// Caracteres de razonamiento (el modelo piensa antes de responder).
    pub thinking: usize,
    /// Hallazgos empezados (`"severity"` dentro de `findings`).
    pub findings: usize,
    /// Bloques evaluados en `aiLikelihood`.
    pub estimates: usize,
    /// El modelo ya escribe la estimación de código IA.
    pub in_estimates: bool,
    /// Último archivo mencionado completo.
    pub last_path: Option<String>,
}

/// Valor de cadena tras una clave (`: "valor"`). `None` si aún no ha llegado entero;
/// `Some(None)` si no es una cadena.
fn string_value(rest: &str) -> Option<Option<String>> {
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix(':') else {
        return if rest.is_empty() { None } else { Some(None) };
    };
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix('"') else {
        return if rest.is_empty() { None } else { Some(None) };
    };
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(Some(out)),
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
    None
}

impl StreamScan {
    /// Aplica un evento del stream (`ImprovementsProgressDto` en JSON); ignora lo que no lo sea.
    pub fn apply(&mut self, event: &str) {
        match serde_json::from_str::<ImprovementsProgressDto>(event) {
            Ok(ImprovementsProgressDto::Text { text }) => self.push(&text),
            Ok(ImprovementsProgressDto::Thinking { chars }) => self.thinking += chars as usize,
            Err(_) => {}
        }
    }

    /// El modelo razona y aún no ha empezado a responder.
    pub fn is_thinking(&self) -> bool {
        self.thinking > 0 && self.chars == 0
    }

    /// Añade un fragmento del stream y actualiza los contadores.
    pub fn push(&mut self, chunk: &str) {
        self.chars += chunk.chars().count();
        self.buffer.push_str(chunk);
        loop {
            let hay = &self.buffer[self.pos..];
            let Some((i, key)) = KEYS
                .iter()
                .filter_map(|k| hay.find(k).map(|i| (i, *k)))
                .min_by_key(|(i, _)| *i)
            else {
                break;
            };
            let at = self.pos + i;
            match key {
                "\"findings\"" => self.in_estimates = false,
                "\"severity\"" if !self.in_estimates => self.findings += 1,
                "\"aiLikelihood\"" => self.in_estimates = true,
                "\"likelihood\"" if self.in_estimates => self.estimates += 1,
                "\"path\"" => match string_value(&self.buffer[at + key.len()..]) {
                    Some(Some(p)) if !p.trim().is_empty() => self.last_path = Some(p),
                    Some(_) => {}
                    None => {
                        // Ruta a medias: se relee cuando llegue el resto.
                        self.pos = at;
                        return;
                    }
                },
                _ => {}
            }
            self.pos = at + key.len();
        }
        // Deja margen para una clave partida entre fragmentos.
        let mut keep = self.buffer.len().saturating_sub(MAX_KEY - 1).max(self.pos);
        while !self.buffer.is_char_boundary(keep) {
            keep -= 1;
        }
        self.pos = keep.max(self.pos);
    }
}

/// Pasos visibles mientras se analiza.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStep {
    /// Diff recortado y enviado.
    Prepared,
    /// Esperando el primer fragmento del proveedor.
    Waiting,
    /// El modelo redacta las mejoras.
    Findings,
    /// El modelo estima el código probablemente generado por IA.
    AiEstimate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Done,
    Active,
    Pending,
}

/// Estado de cada paso según lo recibido.
pub fn run_steps(scan: &StreamScan, detect_ai: bool) -> Vec<(RunStep, StepState)> {
    use StepState::{Active, Done, Pending};
    let started = scan.chars > 0;
    let estimating = detect_ai && scan.in_estimates;
    let mut steps = vec![
        (RunStep::Prepared, Done),
        (RunStep::Waiting, if started { Done } else { Active }),
        (
            RunStep::Findings,
            match (started, estimating) {
                (false, _) => Pending,
                (true, false) => Active,
                (true, true) => Done,
            },
        ),
    ];
    if detect_ai {
        steps.push((
            RunStep::AiEstimate,
            if estimating { Active } else { Pending },
        ));
    }
    steps
}

/// El proveedor lleva un rato sin responder: se tranquiliza al usuario.
pub fn slow_start(scan: &StreamScan, elapsed_ms: u64) -> bool {
    scan.chars == 0 && scan.thinking == 0 && elapsed_ms >= 15_000
}

/// Tokens aproximados de salida: misma regla que la estimación de entrada (~4 caracteres/token).
pub fn output_tokens(chars: usize) -> u64 {
    (chars as u64).div_ceil(4)
}

/// Velocidad aproximada de salida en tokens por segundo, si ya hay algo que medir.
pub fn tokens_per_second(chars: usize, elapsed_ms: u64) -> Option<u64> {
    if chars == 0 || elapsed_ms == 0 {
        return None;
    }
    Some(output_tokens(chars) * 1000 / elapsed_ms)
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

    // ── Progreso del análisis en curso (stream JSON parcial) ──

    fn scan_of(chunks: &[&str]) -> StreamScan {
        let mut s = StreamScan::default();
        for c in chunks {
            s.push(c);
        }
        s
    }

    #[test]
    fn f_41_progreso_sin_respuesta_espera_al_proveedor() {
        let s = StreamScan::default();
        assert_eq!(s.chars, 0);
        assert_eq!(
            run_steps(&s, true),
            vec![
                (RunStep::Prepared, StepState::Done),
                (RunStep::Waiting, StepState::Active),
                (RunStep::Findings, StepState::Pending),
                (RunStep::AiEstimate, StepState::Pending),
            ]
        );
    }

    #[test]
    fn f_41_progreso_cuenta_hallazgos_y_ultimo_archivo_aunque_lleguen_partidos() {
        let s = scan_of(&[
            "```json\n{\"findings\":[{\"category\":\"errors\",\"sev",
            "erity\":\"important\",\"pa",
            "th\": \"src/a",
            ".rs\",\"message\":\"x\"},{\"severity\":\"nit\",\"path\":\"src/b.rs\"",
        ]);
        assert_eq!(s.findings, 2);
        assert_eq!(s.last_path.as_deref(), Some("src/b.rs"));
        assert!(!s.in_estimates);
        assert!(s.chars > 0);
        assert_eq!(
            run_steps(&s, true),
            vec![
                (RunStep::Prepared, StepState::Done),
                (RunStep::Waiting, StepState::Done),
                (RunStep::Findings, StepState::Active),
                (RunStep::AiEstimate, StepState::Pending),
            ]
        );
    }

    #[test]
    fn f_41_progreso_ruta_incompleta_no_se_muestra_hasta_cerrarse() {
        let mut s = scan_of(&["{\"findings\":[{\"path\":\"src/lar"]);
        assert_eq!(s.last_path, None);
        s.push("go.rs\"}");
        assert_eq!(s.last_path.as_deref(), Some("src/largo.rs"));
    }

    #[test]
    fn f_41_progreso_pasa_a_estimar_ia_y_no_confunde_claves() {
        let s = scan_of(&[
            "{\"findings\":[{\"severity\":\"minor\",\"path\":\"a.rs\"}],\"aiLikeli",
            "hood\":[{\"path\":\"b.rs\",\"likelihood\":\"high\"},{\"path\":\"c.rs\",\"likelihood\":\"low\"}",
        ]);
        assert_eq!(s.findings, 1);
        assert_eq!(s.estimates, 2);
        assert!(s.in_estimates);
        assert_eq!(s.last_path.as_deref(), Some("c.rs"));
        assert_eq!(run_steps(&s, true)[2], (RunStep::Findings, StepState::Done));
        assert_eq!(
            run_steps(&s, true)[3],
            (RunStep::AiEstimate, StepState::Active)
        );
    }

    #[test]
    fn f_41_progreso_sin_deteccion_ia_no_muestra_ese_paso() {
        let s = scan_of(&["{\"findings\":[],\"aiLikelihood\":[]}"]);
        let steps = run_steps(&s, false);
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[2], (RunStep::Findings, StepState::Active));
    }

    #[test]
    fn f_41_progreso_cuenta_caracteres_unicode() {
        let s = scan_of(&["ñá", "€"]);
        assert_eq!(s.chars, 3);
    }

    #[test]
    fn f_41_progreso_avisa_si_el_modelo_tarda_en_empezar() {
        let mut s = StreamScan::default();
        assert!(!slow_start(&s, 14_999));
        assert!(slow_start(&s, 15_000));
        s.push("{");
        assert!(!slow_start(&s, 60_000));
    }

    #[test]
    fn f_41_progreso_estima_tokens_de_salida_y_velocidad() {
        assert_eq!(output_tokens(0), 0);
        assert_eq!(output_tokens(1), 1);
        assert_eq!(output_tokens(8), 2);
        assert_eq!(output_tokens(9), 3);
        // Sin tiempo o sin salida no hay velocidad.
        assert_eq!(tokens_per_second(400, 0), None);
        assert_eq!(tokens_per_second(0, 5_000), None);
        assert_eq!(tokens_per_second(400, 2_000), Some(50));
    }

    #[test]
    fn f_41_progreso_distingue_razonamiento_de_respuesta() {
        let mut s = StreamScan::default();
        s.apply(r#"{"kind":"thinking","chars":120}"#);
        s.apply(r#"{"kind":"thinking","chars":80}"#);
        assert_eq!((s.thinking, s.chars), (200, 0));
        // Razonar es trabajar: no se muestra el aviso de «tarda en empezar».
        assert!(!slow_start(&s, 60_000));
        assert!(s.is_thinking());
        assert_eq!(
            run_steps(&s, false)[1],
            (RunStep::Waiting, StepState::Active)
        );
        s.apply(r#"{"kind":"text","text":"{\"findings\":[{\"severity\":\"nit\""}"#);
        assert_eq!(s.findings, 1);
        assert!(!s.is_thinking());
        // Fragmentos que no son eventos se ignoran sin romper nada.
        s.apply("basura");
        assert_eq!(s.chars, r#"{"findings":[{"severity":"nit""#.chars().count());
    }
}
