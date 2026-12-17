//! F-41: análisis de mejoras de código con IA y estimación de código probablemente generado por IA.
//!
//! Lógica pura: presupuesto del diff (con la política de secretos de F-21.30), prompts, parser
//! tolerante de la respuesta del modelo, señales de metadatos y normalización de diffs sugeridos.

use arka_contract::{
    AiCodeEstimateDto, AiLikelihoodDto, AiSignalSourceDto, FindingBasisDto, ImprovementCategoryDto,
    ImprovementFindingDto, ImprovementSeverityDto, Language,
};
use serde_json::Value;

use super::ai::{annotate_diff, first_value, normalize_path, number, text};
use super::target::safe_path;
use crate::shared::ai::SecretsPolicy;
use crate::shared::{AppResult, DomainError};

/// Presupuesto total de diff (caracteres ya numerados) que se envía al modelo.
pub const MAX_IMPROVEMENTS_DIFF_CHARS: usize = 48_000;
/// Mínimo por archivo aunque haya muchos (si no cabe, el archivo no se analiza).
pub const MIN_FILE_CHARS: usize = 1_500;
/// Presupuesto del contexto del repositorio (memoria + convenciones).
pub const MAX_CONTEXT_CHARS: usize = 10_000;
/// Máximo de hallazgos que se muestran.
pub const MAX_FINDINGS: usize = 40;
/// Máximo de estimaciones de IA que se muestran.
pub const MAX_ESTIMATES: usize = 60;
/// Tamaño máximo de un diff sugerido que se acepta aplicar.
pub const MAX_PATCH_BYTES: usize = 200_000;
const MAX_SIGNALS: usize = 5;
const MAX_SIGNAL_CHARS: usize = 200;
const DIFF_HEADER: &str = "diff --git ";

const LOCKFILES: [&str; 7] = [
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "Cargo.lock",
    "composer.lock",
    "poetry.lock",
    "go.sum",
];

/// Herramientas de IA que delatan los trailers y marcas de los mensajes de commit.
const AI_TOOLS: [&str; 16] = [
    "claude",
    "anthropic",
    "copilot",
    "chatgpt",
    "openai",
    "gpt-",
    "gemini",
    "cursor",
    "devin",
    "codex",
    "aider",
    "codeium",
    "windsurf",
    "tabnine",
    "codewhisperer",
    "amazon q",
];

/// Diff recortado al presupuesto, numerado y sin archivos bloqueados.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BudgetedDiff {
    /// Texto que se envía (diff numerado con marcadores de recorte).
    pub text: String,
    /// Archivos que se envían (enteros o recortados).
    pub files: Vec<String>,
    /// Archivos que nunca se envían: política de secretos, lockfiles o binarios.
    pub omitted: Vec<String>,
    /// Archivos recortados o que no caben en el presupuesto.
    pub truncated: Vec<String>,
    /// Líneas añadidas o borradas que se envían.
    pub lines: u32,
}

/// Ruta de la cabecera `diff --git a/<x> b/<y>` (la de `b/`).
fn header_path(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.strip_prefix("diff --git a/")?;
        rest.match_indices(" b/")
            .find(|(i, _)| *i >= 1 && rest.len() > i + 3)
            .map(|(i, _)| rest[i + 3..].to_string())
    })
}

/// Trocea un diff unificado por archivo.
fn split_files(diff: &str) -> Vec<(String, &str)> {
    let mut starts: Vec<usize> = diff
        .match_indices(DIFF_HEADER)
        .map(|(i, _)| i)
        .filter(|&i| i == 0 || diff.as_bytes()[i - 1] == b'\n')
        .collect();
    if starts.is_empty() {
        return Vec::new();
    }
    starts.push(diff.len());
    starts
        .windows(2)
        .map(|w| &diff[w[0]..w[1]])
        .filter_map(|t| header_path(t).map(|p| (p, t)))
        .collect()
}

fn is_lockfile(path: &str) -> bool {
    LOCKFILES.contains(&path.rsplit('/').next().unwrap_or(path))
}

fn is_binary(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("Binary files") || l.starts_with("GIT binary patch"))
}

fn changed_lines(text: &str) -> u32 {
    text.lines()
        .filter(|l| {
            let rest = l.split_once(' ').map_or("", |(_, r)| r);
            (l.starts_with('R') || l.starts_with('L'))
                && (rest.starts_with("+ ") || rest.starts_with("- ") || rest == "+" || rest == "-")
        })
        .count() as u32
}

/// Recorta por líneas completas a `budget` caracteres con un marcador explícito.
fn clip_lines(text: &str, budget: usize) -> (String, bool) {
    if text.chars().count() <= budget {
        return (text.to_string(), false);
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut size = 0;
    let mut kept = 0;
    for l in &lines {
        let len = l.chars().count() + 1;
        if size + len > budget {
            break;
        }
        size += len;
        kept += 1;
    }
    let mut out = lines[..kept].join("\n");
    out.push_str(&format!(
        "\n[… {} more lines of this file were NOT analyzed (budget)]\n",
        lines.len() - kept
    ));
    (out, true)
}

/// F-41.2: aplica la política de secretos y el presupuesto al diff (por archivo, con marcador).
pub fn budget_diff(diff: &str, max_chars: usize, policy: &SecretsPolicy) -> BudgetedDiff {
    let mut out = BudgetedDiff::default();
    let mut kept = Vec::new();
    for (path, text) in split_files(diff) {
        if policy.is_denied_path(&path) || is_lockfile(&path) || is_binary(text) {
            out.omitted.push(path);
        } else {
            kept.push((path, text));
        }
    }
    let per_file = MIN_FILE_CHARS.max(max_chars / kept.len().max(1));
    let mut used = 0usize;
    for (path, text) in kept {
        if used + MIN_FILE_CHARS.min(per_file) > max_chars {
            out.truncated.push(path);
            continue;
        }
        let annotated = policy.scrub(&annotate_diff(text)).text;
        let room = per_file.min(max_chars - used);
        let (clipped, cut) = clip_lines(&annotated, room);
        used += clipped.chars().count();
        out.lines += changed_lines(&clipped);
        out.text.push_str(&clipped);
        if !clipped.ends_with('\n') {
            out.text.push('\n');
        }
        if cut {
            out.truncated.push(path.clone());
        }
        out.files.push(path);
    }
    out
}

fn language_name(language: Language) -> &'static str {
    match language {
        Language::Es => "Spanish",
        Language::En => "English",
    }
}

/// F-41.3/F-41.5: instrucciones del sistema.
pub fn improvements_system_prompt(language: Language, detect_ai: bool) -> String {
    let ai = if detect_ai {
        " Also estimate, per file or block, how likely it is that the added code was written by an AI \
assistant, ONLY from concrete stylistic signals (redundant or over-explanatory comments, generic names, \
boilerplate, uniform mass changes). This is a heuristic, never a verdict about authorship: do not judge \
people. Add \"aiLikelihood\":[{\"path\":\"src/file.rs\",\"startLine\":10,\"endLine\":30,\
\"likelihood\":\"low|medium|high\",\"signals\":[\"short concrete signal\"]}] to the JSON (omit blocks \
without signals)."
    } else {
        ""
    };
    format!(
        "You are a senior engineer reviewing a change for concrete, actionable code improvements. \
Categories: simplification (duplication, complexity), readability (names, clarity), performance, errors \
(error handling, bugs), security, tests (missing tests), architecture (consistency with the repository \
conventions and decisions given as context). Severity: important, minor or nit. Each diff line is prefixed \
with its number: R<n> is line n of the new version and L<n> of the old one. Cite only lines shown. Set \
\"basis\" to \"evidence\" when the problem is visible in the diff or the context, and \"inference\" when it \
depends on code you cannot see. When you propose a change, add \"suggestedDiff\": a unified diff against \
the NEW version with \"--- a/<path>\" and \"+++ b/<path>\" headers and context lines copied exactly from the \
new version (without the R/L prefixes). Do not invent problems or comment on formatting. Answer ONLY with \
JSON: {{\"findings\":[{{\"category\":\"readability\",\"severity\":\"minor\",\"path\":\"src/file.rs\",\
\"startLine\":12,\"endLine\":14,\"message\":\"what to improve and why\",\"basis\":\"evidence\",\
\"suggestedDiff\":\"optional\"}}]}}. If there is nothing relevant answer {{\"findings\":[]}}.{ai} Write \
messages and signals in {lang}.",
        lang = language_name(language)
    )
}

/// F-41.3: mensaje del usuario con el contexto del repositorio y el diff presupuestado.
pub fn improvements_user_prompt(context: &str, diff: &BudgetedDiff) -> String {
    let mut out = String::new();
    if !context.trim().is_empty() {
        out.push_str("## Repository context\n\n");
        out.push_str(context.trim());
        out.push_str("\n\n");
    }
    if !diff.omitted.is_empty() {
        out.push_str(&format!(
            "Files not sent (secrets policy, lockfile or binary): {}.\n",
            diff.omitted.join(", ")
        ));
    }
    if !diff.truncated.is_empty() {
        out.push_str(&format!(
            "Files cut by the budget (analyze only what is shown): {}.\n",
            diff.truncated.join(", ")
        ));
    }
    out.push_str("## Change to analyze\n\n");
    out.push_str(&diff.text);
    out
}

/// Recorta un texto a `max` caracteres con marcador.
pub fn clip_context(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((i, _)) => format!("{}\n[… context cut]", &text[..i]),
        None => text.to_string(),
    }
}

/// F-41.5: señales explícitas de IA en los mensajes de commit (trailers y marcas de herramientas).
pub fn ai_metadata_signals(messages: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in messages.iter().flat_map(|m| m.lines()) {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        let tool = AI_TOOLS.iter().any(|t| lower.contains(t));
        let marker = lower.starts_with("co-authored-by:")
            || lower.contains("generated with")
            || lower.contains("generated by")
            || lower.starts_with("assisted-by:");
        if tool && marker && !out.iter().any(|s| s == trimmed) {
            out.push(trimmed.chars().take(MAX_SIGNAL_CHARS).collect());
        }
        if out.len() >= MAX_SIGNALS {
            break;
        }
    }
    out
}

fn category(raw: &str) -> Option<ImprovementCategoryDto> {
    let c = raw.trim().to_lowercase().replace(['_', ' '], "-");
    Some(match c.as_str() {
        "simplification" | "simplify" | "duplication" | "duplicate" | "complexity" => {
            ImprovementCategoryDto::Simplification
        }
        "readability" | "naming" | "names" | "clarity" | "maintainability" => {
            ImprovementCategoryDto::Readability
        }
        "performance" | "perf" | "efficiency" => ImprovementCategoryDto::Performance,
        "errors" | "error" | "error-handling" | "bug" | "bugs" | "correctness" | "reliability" => {
            ImprovementCategoryDto::Errors
        }
        "security" | "safety" | "vulnerability" => ImprovementCategoryDto::Security,
        "tests" | "test" | "testing" | "missing-tests" | "coverage" => {
            ImprovementCategoryDto::Tests
        }
        "architecture" | "design" | "consistency" | "conventions" => {
            ImprovementCategoryDto::Architecture
        }
        _ => return None,
    })
}

fn severity(raw: Option<String>) -> ImprovementSeverityDto {
    match raw.unwrap_or_default().trim().to_lowercase().as_str() {
        "important" | "high" | "major" | "critical" | "error" | "blocker" => {
            ImprovementSeverityDto::Important
        }
        "nit" | "nitpick" | "low" | "trivial" | "info" | "style" => ImprovementSeverityDto::Nit,
        _ => ImprovementSeverityDto::Minor,
    }
}

fn basis(item: &Value) -> FindingBasisDto {
    let evidence = match item.get("basis").or_else(|| item.get("evidence")) {
        Some(Value::String(s)) => {
            let s = s.trim().to_lowercase();
            s == "evidence" || s == "evidenced" || s == "true"
        }
        Some(Value::Bool(b)) => *b,
        _ => false,
    };
    if evidence {
        FindingBasisDto::Evidence
    } else {
        FindingBasisDto::Inference
    }
}

/// `12`, `"12-15"`, `"R12-R15"` o `"src/a.rs:12-15"` → (inicio, fin).
fn parse_range(raw: &str) -> Option<(u32, u32)> {
    let raw = raw.rsplit(':').next().unwrap_or(raw);
    let mut parts = raw.split(['-', '–']);
    let clean = |s: &str| s.trim().trim_start_matches(['R', 'L']).parse::<u32>().ok();
    let start = clean(parts.next()?)?;
    let end = parts.next().and_then(clean).unwrap_or(start);
    Some((start, end.max(start)))
}

fn lines_of(item: &Value) -> Option<(u32, u32)> {
    if let Some(start) = number(item, &["startLine", "start_line", "line", "line_number"]) {
        let end = number(item, &["endLine", "end_line"]).unwrap_or(start);
        return Some((start, end.max(start)));
    }
    text(item, &["lines", "location", "range"]).and_then(|s| parse_range(&s))
}

fn path_of(item: &Value, known: &[String]) -> Option<String> {
    let raw = text(item, &["path", "file", "filename"]).or_else(|| {
        text(item, &["location"]).and_then(|l| l.split_once(':').map(|(p, _)| p.to_string()))
    })?;
    let path = normalize_path(&raw);
    known.iter().find(|p| p.as_str() == path).cloned()
}

fn strip_fences(raw: &str) -> String {
    raw.lines()
        .filter(|l| !l.trim_start().starts_with("```"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Rutas que toca un diff (`--- a/x`, `+++ b/x`; sin `/dev/null`).
pub fn patch_paths(patch: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in patch.lines() {
        let rest = line
            .strip_prefix("+++ ")
            .or_else(|| line.strip_prefix("--- "));
        let Some(rest) = rest else { continue };
        let raw = rest.split('\t').next().unwrap_or(rest).trim();
        if raw == "/dev/null" || raw.is_empty() {
            continue;
        }
        let path = normalize_path(raw).to_string();
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// F-41.4: normaliza un diff sugerido (sin vallas, con cabeceras) y lo valida contra el cambio.
pub fn normalize_patch(raw: &str, path: &str, known: &[String]) -> Option<String> {
    let body = strip_fences(raw);
    let lines: Vec<&str> = body.lines().collect();
    let first_hunk = lines.iter().position(|l| l.starts_with("@@ -"))?;
    let header = lines[..first_hunk]
        .iter()
        .position(|l| l.starts_with("diff --git ") || l.starts_with("--- "));
    let mut out = String::new();
    let start = match header {
        Some(h) => h,
        None => {
            out.push_str(&format!("--- a/{path}\n+++ b/{path}\n"));
            first_hunk
        }
    };
    let mut in_hunk = false;
    for line in &lines[start..] {
        if line.starts_with("@@ -") {
            in_hunk = true;
        } else if in_hunk {
            match line.chars().next() {
                None => {
                    out.push_str(" \n");
                    continue;
                }
                Some(' ' | '+' | '-' | '\\') => {}
                _ if line.starts_with("diff --git ") => in_hunk = false,
                _ => break,
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    let paths = patch_paths(&out);
    let valid = !paths.is_empty() && paths.iter().all(|p| known.contains(p));
    let has_change = out.lines().any(|l| {
        (l.starts_with('+') && !l.starts_with("+++"))
            || (l.starts_with('-') && !l.starts_with("---"))
    });
    (valid && has_change).then_some(out)
}

/// F-41.4: valida un diff antes de comprobarlo o aplicarlo; devuelve las rutas que toca.
pub fn validate_patch(patch: &str) -> AppResult<Vec<String>> {
    let invalid = |m: &str| Err(DomainError::new("review.invalid-patch", m.to_string()));
    if patch.trim().is_empty() || !patch.contains("@@ -") {
        return invalid("El diff sugerido está vacío o no es un diff unificado");
    }
    if patch.len() > MAX_PATCH_BYTES {
        return invalid("El diff sugerido es demasiado grande");
    }
    let paths = patch_paths(patch);
    if paths.is_empty() {
        return invalid("El diff sugerido no indica qué archivos cambia");
    }
    paths
        .iter()
        .map(|p| {
            safe_path(p).map_err(|_| {
                DomainError::new(
                    "review.invalid-patch",
                    format!("Ruta no válida en el diff sugerido: {p}"),
                )
            })
        })
        .collect()
}

fn to_finding(item: &Value, known: &[String]) -> Option<ImprovementFindingDto> {
    let path = path_of(item, known)?;
    let (start_line, end_line) = lines_of(item).filter(|(s, _)| *s > 0)?;
    let message = text(
        item,
        &["message", "explanation", "description", "body", "comment"],
    )?;
    let category = category(&text(item, &["category", "type", "kind"])?)?;
    let suggested_diff = text(item, &["suggestedDiff", "suggested_diff", "diff", "patch"])
        .and_then(|d| normalize_patch(&d, &path, known));
    Some(ImprovementFindingDto {
        id: String::new(),
        category,
        severity: severity(text(item, &["severity", "priority", "level"])),
        path,
        start_line,
        end_line,
        message,
        suggested_diff,
        basis: basis(item),
    })
}

fn likelihood(raw: &str) -> Option<AiLikelihoodDto> {
    Some(match raw.trim().to_lowercase().as_str() {
        "high" | "likely" | "probable" | "very likely" => AiLikelihoodDto::High,
        "medium" | "possible" | "moderate" => AiLikelihoodDto::Medium,
        "low" | "unlikely" | "none" => AiLikelihoodDto::Low,
        _ => return None,
    })
}

fn signals(item: &Value) -> Vec<String> {
    let mut out: Vec<String> = ["signals", "reasons", "evidence"]
        .iter()
        .filter_map(|k| item.get(*k).and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(MAX_SIGNAL_CHARS).collect())
        .collect();
    if out.is_empty()
        && let Some(reason) = text(item, &["reason", "explanation", "signal"])
    {
        out.push(reason.chars().take(MAX_SIGNAL_CHARS).collect());
    }
    out.truncate(MAX_SIGNALS);
    out
}

/// El juicio del modelo nunca pasa de «media»: la confianza alta exige metadatos explícitos.
fn to_estimate(item: &Value, known: &[String]) -> Option<AiCodeEstimateDto> {
    let path = path_of(item, known)?;
    let level = likelihood(&text(
        item,
        &["likelihood", "probability", "level", "confidence"],
    )?)?;
    let signals = signals(item);
    if signals.is_empty() {
        return None;
    }
    let range = lines_of(item).filter(|(s, _)| *s > 0);
    Some(AiCodeEstimateDto {
        path,
        start_line: range.map(|r| r.0),
        end_line: range.map(|r| r.1),
        likelihood: level.min(AiLikelihoodDto::Medium),
        source: AiSignalSourceDto::Model,
        signals,
    })
}

/// Respuesta del modelo ya validada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedImprovements {
    pub findings: Vec<ImprovementFindingDto>,
    pub estimates: Vec<AiCodeEstimateDto>,
}

fn array(map: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<Vec<Value>> {
    keys.iter()
        .find_map(|k| map.get(*k).and_then(Value::as_array).cloned())
}

/// Primer JSON del texto con hallazgos (`{"findings":[…]}` o un array), tolerando texto y vallas.
fn find_payload(raw: &str) -> Option<(Vec<Value>, Vec<Value>)> {
    for (i, c) in raw.char_indices() {
        if c != '{' && c != '[' {
            continue;
        }
        match first_value(&raw[i..]) {
            Some(Value::Object(map)) => {
                let findings = array(&map, &["findings", "improvements", "issues"]);
                let estimates = array(
                    &map,
                    &["aiLikelihood", "ai_likelihood", "aiEstimates", "ai"],
                );
                if findings.is_some() || estimates.is_some() {
                    return Some((findings.unwrap_or_default(), estimates.unwrap_or_default()));
                }
            }
            Some(Value::Array(items)) if items.iter().any(Value::is_object) => {
                return Some((items, Vec::new()));
            }
            _ => {}
        }
    }
    None
}

/// F-41.3: convierte la respuesta en hallazgos válidos (los inválidos se descartan).
pub fn parse_improvements(raw: &str, known: &[String]) -> ParsedImprovements {
    let Some((items, ai_items)) = find_payload(raw) else {
        return ParsedImprovements::default();
    };
    let mut findings: Vec<ImprovementFindingDto> = Vec::new();
    for f in items.iter().filter_map(|i| to_finding(i, known)) {
        let dup = findings
            .iter()
            .any(|x| x.path == f.path && x.start_line == f.start_line && x.message == f.message);
        if !dup {
            findings.push(f);
        }
        if findings.len() >= MAX_FINDINGS {
            break;
        }
    }
    findings.sort_by_key(|f| f.severity);
    for (n, f) in findings.iter_mut().enumerate() {
        f.id = format!("f{}", n + 1);
    }
    let mut estimates: Vec<AiCodeEstimateDto> = ai_items
        .iter()
        .filter_map(|i| to_estimate(i, known))
        .collect();
    estimates.truncate(MAX_ESTIMATES);
    ParsedImprovements {
        findings,
        estimates,
    }
}

/// F-41.5: con metadatos explícitos, cada archivo analizado es «alta» por metadatos; después el
/// juicio del modelo (ya limitado a «media»).
pub fn merge_estimates(
    files: &[String],
    metadata: &[String],
    model: Vec<AiCodeEstimateDto>,
) -> Vec<AiCodeEstimateDto> {
    let mut out: Vec<AiCodeEstimateDto> = if metadata.is_empty() {
        Vec::new()
    } else {
        files
            .iter()
            .map(|path| AiCodeEstimateDto {
                path: path.clone(),
                start_line: None,
                end_line: None,
                likelihood: AiLikelihoodDto::High,
                source: AiSignalSourceDto::Metadata,
                signals: metadata.to_vec(),
            })
            .collect()
    };
    out.extend(model);
    out
}

/// F-41.3: segundos que el modelo puede razonar sin empezar a responder.
pub const IMPROVEMENTS_THINKING_LIMIT_SECS: i64 = 4 * 60;
/// F-41.3: duración máxima del análisis.
pub const IMPROVEMENTS_TOTAL_LIMIT_SECS: i64 = 12 * 60;

/// F-41.3: error si el análisis se ha pasado de tiempo (`answered` = ya llegó texto de respuesta).
pub fn improvements_overdue(elapsed_secs: i64, answered: bool) -> Option<DomainError> {
    if elapsed_secs >= IMPROVEMENTS_TOTAL_LIMIT_SECS {
        return Some(DomainError::new(
            "ai.timeout",
            format!(
                "El análisis superó {} min sin terminar. Prueba con un modelo más rápido o con un \
                 cambio más pequeño.",
                IMPROVEMENTS_TOTAL_LIMIT_SECS / 60
            ),
        ));
    }
    if !answered && elapsed_secs >= IMPROVEMENTS_THINKING_LIMIT_SECS {
        return Some(DomainError::new(
            "ai.thinking-timeout",
            format!(
                "El modelo lleva {} min razonando sin empezar a responder. Prueba con un modelo \
                 más rápido (mejor sin razonamiento) o con un cambio más pequeño.",
                IMPROVEMENTS_THINKING_LIMIT_SECS / 60
            ),
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_41_3_corta_si_el_modelo_solo_razona_demasiado_tiempo() {
        assert_eq!(
            improvements_overdue(IMPROVEMENTS_THINKING_LIMIT_SECS - 1, false),
            None
        );
        let e = improvements_overdue(IMPROVEMENTS_THINKING_LIMIT_SECS, false).unwrap();
        assert_eq!(e.code, "ai.thinking-timeout");
        assert!(e.message.contains("4 min"), "{}", e.message);
        // Si ya responde, razonar antes no cuenta: solo el límite total.
        assert_eq!(
            improvements_overdue(IMPROVEMENTS_THINKING_LIMIT_SECS, true),
            None
        );
        let e = improvements_overdue(IMPROVEMENTS_TOTAL_LIMIT_SECS, true).unwrap();
        assert_eq!(e.code, "ai.timeout");
        assert!(e.message.contains("12 min"), "{}", e.message);
    }

    fn known() -> Vec<String> {
        vec!["src/a.rs".into(), "web/app.ts".into()]
    }

    fn file_diff(path: &str, lines: usize) -> String {
        let body: String = (1..=lines).map(|n| format!("+línea {n}\n")).collect();
        format!(
            "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -0,0 +1,{lines} @@\n{body}"
        )
    }

    #[test]
    fn f_41_2_omite_secretos_lockfiles_y_binarios_y_numera_el_resto() {
        let diff = format!(
            "{}{}{}diff --git a/img.png b/img.png\nBinary files a/img.png and b/img.png differ\n{}",
            file_diff(".env", 2),
            file_diff("config/secrets.yml", 1),
            file_diff("Cargo.lock", 3),
            file_diff("src/a.rs", 2)
        );
        let b = budget_diff(&diff, 10_000, &SecretsPolicy::default());
        assert_eq!(b.files, vec!["src/a.rs"]);
        assert_eq!(
            b.omitted,
            vec![".env", "config/secrets.yml", "Cargo.lock", "img.png"]
        );
        assert!(b.truncated.is_empty());
        assert_eq!(b.lines, 2);
        assert!(b.text.contains("R1 + línea 1"));
        assert!(!b.text.contains(".env"));
    }

    #[test]
    fn f_41_2_recorta_por_archivo_con_marcador_y_respeta_el_total() {
        let diff = format!(
            "{}{}",
            file_diff("src/a.rs", 400),
            file_diff("web/app.ts", 5)
        );
        let b = budget_diff(&diff, 4_000, &SecretsPolicy::default());
        assert_eq!(b.files, vec!["src/a.rs", "web/app.ts"]);
        assert_eq!(b.truncated, vec!["src/a.rs"]);
        assert!(b.text.contains("NOT analyzed (budget)"));
        assert!(b.text.contains("web/app.ts"));
        assert!(b.text.chars().count() <= 4_200);
        let many: String = (0..10)
            .map(|n| file_diff(&format!("f{n}.rs"), 200))
            .collect();
        let b = budget_diff(&many, 4_000, &SecretsPolicy::default());
        assert!(b.files.len() < 10);
        assert_eq!(
            b.files.len() + b.truncated.iter().filter(|p| !b.files.contains(p)).count(),
            10
        );
    }

    #[test]
    fn f_41_2_redacta_secretos_dentro_del_diff() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -0,0 +1 @@\n+let key = \"AKIAABCDEFGHIJKLMNOP\";\n";
        let b = budget_diff(diff, 10_000, &SecretsPolicy::default());
        assert!(!b.text.contains("AKIAABCDEFGHIJKLMNOP"));
        assert!(b.text.contains("[redacted aws key]"));
    }

    #[test]
    fn audit_8_redacta_el_home_de_la_politica_inyectada() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -0,0 +1 @@\n+let p = \"/home/ana/x\";\n";
        let b = budget_diff(diff, 10_000, &SecretsPolicy::new("/home/ana"));
        assert!(!b.text.contains("/home/ana"), "{}", b.text);
        assert!(b.text.contains("$HOME/x"), "{}", b.text);
    }

    #[test]
    fn f_41_3_lee_json_valido_con_todos_los_campos() {
        let raw = r#"{"findings":[{"category":"readability","severity":"minor","path":"src/a.rs","startLine":3,"endLine":5,"message":"Nombre poco claro","basis":"evidence","suggestedDiff":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3,1 +3,1 @@\n-let x = 1;\n+let total = 1;\n"}]}"#;
        let got = parse_improvements(raw, &known());
        assert_eq!(got.findings.len(), 1);
        let f = &got.findings[0];
        assert_eq!(f.id, "f1");
        assert_eq!(f.category, ImprovementCategoryDto::Readability);
        assert_eq!(f.severity, ImprovementSeverityDto::Minor);
        assert_eq!((f.start_line, f.end_line), (3, 5));
        assert_eq!(f.basis, FindingBasisDto::Evidence);
        assert!(
            f.suggested_diff
                .as_deref()
                .unwrap()
                .contains("+let total = 1;")
        );
        assert!(got.estimates.is_empty());
    }

    #[test]
    fn f_41_3_tolera_vallas_texto_alrededor_y_sinonimos() {
        let raw = "Aquí va:\n```json\n[{\"type\":\"bug\",\"severity\":\"critical\",\"location\":\"b/web/app.ts:R7-R9\",\"explanation\":\"Falta manejar el error\"}]\n```\nFin.";
        let got = parse_improvements(raw, &known());
        assert_eq!(got.findings.len(), 1);
        let f = &got.findings[0];
        assert_eq!(f.path, "web/app.ts");
        assert_eq!((f.start_line, f.end_line), (7, 9));
        assert_eq!(f.category, ImprovementCategoryDto::Errors);
        assert_eq!(f.severity, ImprovementSeverityDto::Important);
        assert_eq!(f.basis, FindingBasisDto::Inference);
    }

    #[test]
    fn f_41_3_basura_o_sin_hallazgos_devuelve_vacio() {
        for raw in ["", "No veo nada.", "{roto", r#"{"findings":[]}"#, "[1,2,3]"] {
            assert_eq!(
                parse_improvements(raw, &known()),
                ParsedImprovements::default()
            );
        }
    }

    #[test]
    fn f_41_3_descarta_hallazgos_invalidos_y_ordena_por_severidad() {
        let raw = r#"{"findings":[
            {"category":"tests","severity":"nit","path":"src/a.rs","line":1,"message":"Añade un test"},
            {"category":"inventada","path":"src/a.rs","line":2,"message":"categoría desconocida"},
            {"category":"security","path":"otro.rs","line":2,"message":"fuera del cambio"},
            {"category":"security","path":"src/a.rs","line":0,"message":"línea 0"},
            {"category":"security","path":"src/a.rs","line":4,"message":"   "},
            {"category":"security","severity":"high","path":"src/a.rs","line":4,"message":"Inyección"},
            {"category":"security","severity":"high","path":"src/a.rs","line":4,"message":"Inyección"},
            {"category":"performance","path":"src/a.rs","line":6,"message":"Sin severidad"},
            "texto"
        ]}"#;
        let got = parse_improvements(raw, &known());
        let summary: Vec<_> = got
            .findings
            .iter()
            .map(|f| (f.id.as_str(), f.severity, f.category))
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    "f1",
                    ImprovementSeverityDto::Important,
                    ImprovementCategoryDto::Security
                ),
                (
                    "f2",
                    ImprovementSeverityDto::Minor,
                    ImprovementCategoryDto::Performance
                ),
                (
                    "f3",
                    ImprovementSeverityDto::Nit,
                    ImprovementCategoryDto::Tests
                ),
            ]
        );
    }

    #[test]
    fn f_41_3_una_respuesta_parcial_se_aprovecha_si_el_json_cierra() {
        // JSON cortado: no hay valor completo → nada (no se inventan hallazgos).
        let cut = r#"{"findings":[{"category":"tests","path":"src/a.rs","line":1,"message":"ok"},{"categ"#;
        assert!(parse_improvements(cut, &known()).findings.is_empty());
        // Saltos de línea literales en las cadenas sí se toleran.
        let raw = "{\"findings\":[{\"category\":\"tests\",\"path\":\"src/a.rs\",\"line\":1,\"message\":\"Dos\nlíneas\"}]}";
        assert_eq!(
            parse_improvements(raw, &known()).findings[0].message,
            "Dos\nlíneas"
        );
    }

    #[test]
    fn f_41_4_normaliza_diffs_sugeridos_y_descarta_los_invalidos() {
        let bare = "```diff\n@@ -3,1 +3,1 @@\n-let x = 1;\n+let total = 1;\n\nTexto que sobra\n```";
        let got = normalize_patch(bare, "src/a.rs", &known()).unwrap();
        assert_eq!(
            got,
            "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3,1 +3,1 @@\n-let x = 1;\n+let total = 1;\n \n"
        );
        let other = "--- a/otro.rs\n+++ b/otro.rs\n@@ -1 +1 @@\n-a\n+b\n";
        assert_eq!(normalize_patch(other, "src/a.rs", &known()), None);
        assert_eq!(normalize_patch("usa total", "src/a.rs", &known()), None);
        let no_change = "@@ -1 +1 @@\n a\n";
        assert_eq!(normalize_patch(no_change, "src/a.rs", &known()), None);
    }

    #[test]
    fn f_41_4_valida_rutas_y_tamano_del_diff() {
        let ok = "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-a\n+b\n";
        assert_eq!(validate_patch(ok).unwrap(), vec!["src/a.rs"]);
        let new_file = "--- /dev/null\n+++ b/src/n.rs\n@@ -0,0 +1 @@\n+b\n";
        assert_eq!(validate_patch(new_file).unwrap(), vec!["src/n.rs"]);
        for bad in [
            "",
            "texto",
            "@@ -1 +1 @@\n-a\n+b\n",
            "--- a/../x\n+++ b/../x\n@@ -1 +1 @@\n-a\n+b\n",
        ] {
            assert_eq!(
                validate_patch(bad).unwrap_err().code,
                "review.invalid-patch"
            );
        }
        let huge = format!("{ok}{}", "+x\n".repeat(MAX_PATCH_BYTES));
        assert!(validate_patch(&huge).is_err());
    }

    #[test]
    fn f_41_5_detecta_trailers_y_marcas_de_herramientas() {
        let msgs = vec![
            "feat: algo\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>".to_string(),
            "fix: otra\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)"
                .to_string(),
            "chore: humano\n\nCo-Authored-By: Ana <ana@x.dev>\nReviewed-by: Luis".to_string(),
        ];
        let got = ai_metadata_signals(&msgs);
        assert_eq!(got.len(), 2);
        assert!(got[0].starts_with("Co-Authored-By: Claude"));
        assert!(got[1].contains("Generated with [Claude Code]"));
        assert!(ai_metadata_signals(&msgs[2..]).is_empty());
    }

    #[test]
    fn f_41_5_el_modelo_nunca_da_confianza_alta_y_los_metadatos_si() {
        let raw = r#"{"findings":[],"aiLikelihood":[
            {"path":"src/a.rs","startLine":1,"endLine":20,"likelihood":"high","signals":["Comentarios redundantes"]},
            {"path":"web/app.ts","likelihood":"medium","reason":"Nombres genéricos"},
            {"path":"src/a.rs","likelihood":"high","signals":[]},
            {"path":"otro.rs","likelihood":"high","signals":["x"]},
            {"path":"src/a.rs","likelihood":"quizá","signals":["x"]}
        ]}"#;
        let got = parse_improvements(raw, &known());
        assert_eq!(got.estimates.len(), 2);
        assert!(
            got.estimates
                .iter()
                .all(|e| e.likelihood <= AiLikelihoodDto::Medium)
        );
        assert_eq!(got.estimates[0].start_line, Some(1));
        assert_eq!(got.estimates[1].signals, vec!["Nombres genéricos"]);
        let merged = merge_estimates(&known(), &[], got.estimates.clone());
        assert!(merged.iter().all(|e| e.likelihood != AiLikelihoodDto::High));
        let merged = merge_estimates(&known(), &["Co-Authored-By: Claude".into()], got.estimates);
        assert_eq!(merged.len(), 4);
        assert_eq!(merged[0].likelihood, AiLikelihoodDto::High);
        assert_eq!(merged[0].source, AiSignalSourceDto::Metadata);
    }

    #[test]
    fn f_41_3_los_prompts_piden_json_estricto_y_avisan_de_lo_omitido() {
        let es = improvements_system_prompt(Language::Es, true);
        assert!(
            es.contains("\"findings\"") && es.contains("Spanish") && es.contains("aiLikelihood")
        );
        assert!(!improvements_system_prompt(Language::En, false).contains("aiLikelihood"));
        let b = BudgetedDiff {
            text: "diff".into(),
            files: vec!["a".into()],
            omitted: vec![".env".into()],
            truncated: vec!["b".into()],
            lines: 1,
        };
        let user = improvements_user_prompt("CLAUDE.md: usa TDD", &b);
        assert!(user.contains("Repository context") && user.contains("usa TDD"));
        assert!(user.contains("not sent") && user.contains(".env"));
        assert!(user.contains("cut by the budget"));
        assert!(!improvements_user_prompt("", &b).contains("Repository context"));
        assert_eq!(clip_context("abcdef", 3), "abc\n[… context cut]");
    }
}
