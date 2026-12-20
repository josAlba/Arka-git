//! Lógica pura del asistente (#224/#225/#227): indicador «investigando», resumen de la
//! investigación, uso del contexto y sugerencias del estado vacío.
//!
//! Se prueba en nativo (`cargo test -p arka-ui`); la vista solo pinta el resultado y traduce
//! cada variante con claves literales de i18n.

use arka_contract::{AgentProgressDto, AgentStepDto, AgentStepStatusDto};

/// Tipo de paso de la investigación (decide icono y verbo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    Search,
    RepoMap,
    ReadFile,
    Context,
    Git,
    History,
    Other,
}

impl StepKind {
    pub fn from_tool(tool: &str) -> Self {
        match tool {
            "search" => Self::Search,
            "repo_map" => Self::RepoMap,
            "read_file" => Self::ReadFile,
            "context" => Self::Context,
            "git" => Self::Git,
            "history" => Self::History,
            _ => Self::Other,
        }
    }

    /// Icono (`Icon name=…`) del paso.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::RepoMap => "map",
            Self::ReadFile => "file-text",
            Self::Context => "memory",
            Self::Git => "branch",
            Self::History => "history",
            Self::Other => "sparkle",
        }
    }

    /// Clase CSS del tipo (color del icono).
    pub fn class(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::RepoMap => "repo-map",
            Self::ReadFile => "read-file",
            Self::Context => "context",
            Self::Git => "git",
            Self::History => "history",
            Self::Other => "other",
        }
    }
}

/// Clase CSS del estado de un paso.
pub fn status_class(status: AgentStepStatusDto) -> &'static str {
    match status {
        AgentStepStatusDto::Ok => "ok",
        AgentStepStatusDto::Empty => "no-results",
        AgentStepStatusDto::Error => "error",
    }
}

/// Qué está haciendo el asistente ahora mismo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LivePhase {
    /// Decidiendo el primer paso.
    Thinking,
    /// Analizando lo encontrado para decidir el siguiente paso.
    Analyzing,
    /// Ejecutando una herramienta.
    Running {
        kind: StepKind,
        target: Option<String>,
    },
    /// Redactando la respuesta final con la evidencia reunida.
    Answering,
    /// Chat normal: esperando el primer fragmento.
    Waiting,
    /// Chat normal: llegando la respuesta.
    Writing,
}

impl LivePhase {
    /// Icono animado del indicador.
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Running { kind, .. } => kind.icon(),
            Self::Answering | Self::Writing => "pencil",
            Self::Thinking | Self::Analyzing | Self::Waiting => "sparkle",
        }
    }
}

/// Estado vivo de una ejecución (agente o chat).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRun {
    pub phase: LivePhase,
    /// Pasos ya terminados, en orden.
    pub steps: Vec<AgentStepDto>,
    /// `Date.now()` al empezar (ms).
    pub started_ms: u64,
}

impl LiveRun {
    pub fn agent(started_ms: u64) -> Self {
        Self {
            phase: LivePhase::Thinking,
            steps: Vec::new(),
            started_ms,
        }
    }

    pub fn chat(started_ms: u64) -> Self {
        Self {
            phase: LivePhase::Waiting,
            steps: Vec::new(),
            started_ms,
        }
    }

    /// Aplica un evento de progreso del agente.
    pub fn apply(&mut self, progress: AgentProgressDto) {
        match progress {
            AgentProgressDto::Thinking { index } => {
                self.phase = if index == 0 && self.steps.is_empty() {
                    LivePhase::Thinking
                } else {
                    LivePhase::Analyzing
                };
            }
            AgentProgressDto::Tool { tool, target, .. } => {
                self.phase = LivePhase::Running {
                    kind: StepKind::from_tool(&tool),
                    target: target.filter(|t| !t.trim().is_empty()),
                };
            }
            AgentProgressDto::Done { step, .. } => self.steps.push(step),
            AgentProgressDto::Answering => self.phase = LivePhase::Answering,
        }
    }

    /// El chat recibió texto: ya está escribiendo.
    pub fn writing(&mut self) {
        self.phase = LivePhase::Writing;
    }

    /// Milisegundos transcurridos hasta `now_ms`.
    pub fn elapsed_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.started_ms)
    }
}

/// Tiempo transcurrido legible: `0 s`, `42 s`, `1 min 13 s`, `2 min`, `1 h 5 min`.
pub fn format_elapsed(ms: u64) -> String {
    let secs = ms / 1000;
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    match (h, m, s) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// Recorta un objetivo largo para el indicador (sin partir caracteres).
pub fn short_target(target: &str, max: usize) -> String {
    let target = target.trim();
    if target.chars().count() <= max {
        return target.to_string();
    }
    let cut: String = target.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// Ruta de archivo de una cita (`src/a.rs:10-20@abc1234` → `src/a.rs`). `None` si no es una ruta.
pub fn citation_path(citation: &str) -> Option<String> {
    let citation = citation.trim();
    let without_rev = citation.split('@').next().unwrap_or(citation);
    let path = match without_rev.rsplit_once(':') {
        Some((path, lines))
            if !lines.is_empty() && lines.chars().all(|c| c.is_ascii_digit() || c == '-') =>
        {
            path
        }
        _ => without_rev,
    };
    let path = path.trim().trim_start_matches("./");
    let looks_like_path = !path.is_empty()
        && !path.contains(char::is_whitespace)
        && !path.contains("://")
        && !path.starts_with('/')
        && !path.ends_with('/')
        && path
            .rsplit('/')
            .next()
            .is_some_and(|file| file.contains('.') || !path.contains('/') && file.len() > 1);
    looks_like_path.then(|| path.to_string())
}

/// Archivos de un paso (sin repetir): las citas y, al leer, el archivo leído. Un paso con error
/// no enlaza nada (p. ej. un `.env` excluido por la política de secretos).
pub fn step_files(step: &AgentStepDto) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    if step.status == AgentStepStatusDto::Error {
        return files;
    }
    let read = (StepKind::from_tool(&step.tool) == StepKind::ReadFile)
        .then(|| step.target.as_deref().and_then(citation_path))
        .flatten();
    for path in read
        .into_iter()
        .chain(step.citations.iter().filter_map(|c| citation_path(c)))
    {
        if !files.contains(&path) {
            files.push(path);
        }
    }
    files
}

/// Resumen de una línea de la investigación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TraceSummary {
    pub steps: usize,
    /// Archivos distintos leídos con éxito.
    pub files_read: usize,
    pub empty: usize,
    pub errors: usize,
}

pub fn summarize(steps: &[AgentStepDto]) -> TraceSummary {
    let mut read: Vec<String> = Vec::new();
    let mut summary = TraceSummary {
        steps: steps.len(),
        ..TraceSummary::default()
    };
    for step in steps {
        match step.status {
            AgentStepStatusDto::Error => summary.errors += 1,
            AgentStepStatusDto::Empty => summary.empty += 1,
            AgentStepStatusDto::Ok => {
                if StepKind::from_tool(&step.tool) == StepKind::ReadFile
                    && let Some(path) = step_files(step).into_iter().next()
                    && !read.contains(&path)
                {
                    read.push(path);
                }
            }
        }
    }
    summary.files_read = read.len();
    summary
}

/// Nivel del indicador de contexto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageLevel {
    Normal,
    Warning,
    Danger,
}

/// Uso estimado de la ventana de contexto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextUsage {
    pub used: u64,
    pub limit: u64,
    pub percent: u32,
    pub level: UsageLevel,
}

pub fn context_usage(used: u64, limit: u64) -> ContextUsage {
    let limit = limit.max(1);
    let percent = (used.saturating_mul(100) / limit).min(100) as u32;
    // Con algo de uso nunca se muestra «0 %»: se redondea hacia arriba a 1.
    let percent = if used > 0 && percent == 0 { 1 } else { percent };
    let level = if percent >= 90 {
        UsageLevel::Danger
    } else if percent >= 70 {
        UsageLevel::Warning
    } else {
        UsageLevel::Normal
    };
    ContextUsage {
        used,
        limit,
        percent,
        level,
    }
}

/// Tokens en formato compacto: `950`, `4.1k`, `128k`, `1.2M`.
pub fn format_tokens(n: u64) -> String {
    fn compact(value: f64, unit: &str) -> String {
        let rounded = (value * 10.0).round() / 10.0;
        if rounded >= 10.0 || rounded.fract() == 0.0 {
            format!("{}{unit}", rounded.round() as u64)
        } else {
            format!("{rounded:.1}{unit}")
        }
    }
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => {
            let k = n as f64 / 1000.0;
            if k >= 999.5 {
                compact(n as f64 / 1_000_000.0, "M")
            } else {
                compact(k, "k")
            }
        }
        _ => compact(n as f64 / 1_000_000.0, "M"),
    }
}

/// Modo del composer: chat con contexto, investigación o plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ComposerMode {
    #[default]
    Context,
    Investigate,
    Plan,
}

impl ComposerMode {
    pub const ALL: [ComposerMode; 3] = [Self::Context, Self::Investigate, Self::Plan];

    pub fn icon(self) -> &'static str {
        match self {
            Self::Context => "sparkle",
            Self::Investigate => "search",
            Self::Plan => "list",
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Context => "context",
            Self::Investigate => "investigate",
            Self::Plan => "plan",
        }
    }

    /// Modo siguiente/anterior con las flechas (navegación de un grupo de radios).
    pub fn cycle(self, forward: bool) -> Self {
        let i = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        let n = Self::ALL.len();
        Self::ALL[if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        }]
    }
}

/// Pregunta sugerida en el estado vacío (#227); el texto se traduce en la vista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suggestion {
    Overview,
    Changes,
    Release,
    Plan,
}

impl Suggestion {
    pub const ALL: [Suggestion; 4] = [Self::Overview, Self::Changes, Self::Release, Self::Plan];

    /// Modo con el que se envía.
    pub fn mode(self) -> ComposerMode {
        match self {
            Self::Overview => ComposerMode::Investigate,
            Self::Changes | Self::Release => ComposerMode::Context,
            Self::Plan => ComposerMode::Plan,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Overview => "map",
            Self::Changes => "pencil",
            Self::Release => "tag",
            Self::Plan => "list",
        }
    }

    /// «Resume mis cambios» necesita los cambios sin commit como adjunto.
    pub fn attaches_changes(self) -> bool {
        self == Self::Changes
    }
}

// ─────────────── #392: compositor y acciones ───────────────

/// Capacidad declarada de un modelo para mostrarla junto al selector del compositor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelCapability {
    Vision,
}

impl ModelCapability {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Vision => "eye",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Vision => "assistant.capability_vision",
        }
    }
}

/// Capacidades conocidas del modelo por su identificador (heurística por familia).
pub fn model_capabilities(model: &str) -> Vec<ModelCapability> {
    let m = model.to_ascii_lowercase();
    let vision = [
        "claude", "gpt-4o", "gpt-4.1", "gpt-4.5", "gpt-5", "gemini", "vision", "o3", "o4",
    ]
    .iter()
    .any(|k| m.contains(k));
    if vision {
        vec![ModelCapability::Vision]
    } else {
        Vec::new()
    }
}

/// Precio aproximado por millón de tokens (entrada, salida) en USD.
fn model_pricing(model: &str) -> Option<(f64, f64)> {
    let m = model.to_ascii_lowercase();
    if m.contains("free") {
        return Some((0.0, 0.0));
    }
    if m.contains("claude-opus") {
        return Some((15.0, 75.0));
    }
    if m.contains("claude-sonnet") {
        return Some((3.0, 15.0));
    }
    if m.contains("claude-haiku") {
        return Some((0.8, 4.0));
    }
    if m.contains("gpt-4o-mini") {
        return Some((0.15, 0.6));
    }
    if m.contains("gpt-4o") {
        return Some((2.5, 10.0));
    }
    if m.contains("gpt-4.1") {
        return Some((2.0, 8.0));
    }
    if m.contains("gemini-2.5-pro") {
        return Some((1.25, 10.0));
    }
    if m.contains("gemini") {
        return Some((0.3, 2.5));
    }
    None
}

/// Coste estimado en USD a partir de los tokens estimados (el proveedor no informa del uso real).
pub fn estimated_cost_usd(model: &str, input_tokens: u64, output_tokens: u64) -> Option<f64> {
    let (input_price, output_price) = model_pricing(model)?;
    Some(
        (input_tokens as f64 / 1_000_000.0) * input_price
            + (output_tokens as f64 / 1_000_000.0) * output_price,
    )
}

/// Coste estimado legible (p. ej. «≈ $0.00»).
pub fn format_cost(model: &str, input_tokens: u64, output_tokens: u64) -> Option<String> {
    let cost = estimated_cost_usd(model, input_tokens, output_tokens)?;
    if cost == 0.0 {
        Some("≈ $0.00".to_string())
    } else if cost < 0.01 {
        Some(format!("≈ ${cost:.4}"))
    } else {
        Some(format!("≈ ${cost:.2}"))
    }
}

/// Símbolos del efecto al escribir. Los índices coinciden con las preferencias guardadas.
pub fn typing_icons(style: u8) -> &'static [&'static str] {
    if style == 0 {
        &[
            "branch",
            "commit",
            "pull-request",
            "merge",
            "tag",
            "push",
            "stash",
            "pull",
        ]
    } else {
        &[
            "terminal",
            "branch",
            "bug",
            "commit",
            "pull-request",
            "file-text",
            "merge",
            "tag",
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::ConfidenceDto;

    fn step(
        tool: &str,
        status: AgentStepStatusDto,
        target: Option<&str>,
        cites: &[&str],
    ) -> AgentStepDto {
        AgentStepDto {
            tool: tool.into(),
            detail: format!("{tool} detalle"),
            citations: cites.iter().map(|c| (*c).to_string()).collect(),
            confidence: ConfidenceDto::Extracted,
            status,
            target: target.map(str::to_string),
        }
    }

    #[test]
    fn i_224_formatea_el_tiempo_transcurrido() {
        assert_eq!(format_elapsed(0), "0 s");
        assert_eq!(format_elapsed(999), "0 s");
        assert_eq!(format_elapsed(42_000), "42 s");
        assert_eq!(format_elapsed(73_000), "1 min 13 s");
        assert_eq!(format_elapsed(120_400), "2 min");
        assert_eq!(format_elapsed(3_600_000), "1 h");
        assert_eq!(format_elapsed(3_900_000), "1 h 5 min");
    }

    #[test]
    fn i_225_cada_tipo_de_paso_tiene_su_icono() {
        let icons: Vec<&str> = [
            "search",
            "repo_map",
            "read_file",
            "context",
            "git",
            "history",
            "otra",
        ]
        .iter()
        .map(|t| StepKind::from_tool(t).icon())
        .collect();
        assert_eq!(
            icons,
            [
                "search",
                "map",
                "file-text",
                "memory",
                "branch",
                "history",
                "sparkle"
            ]
        );
        assert_eq!(StepKind::from_tool("repo_map").class(), "repo-map");
        assert_eq!(status_class(AgentStepStatusDto::Empty), "no-results");
    }

    #[test]
    fn i_224_el_progreso_mueve_la_fase_y_acumula_pasos() {
        let mut run = LiveRun::agent(1_000);
        assert_eq!(run.phase, LivePhase::Thinking);
        run.apply(AgentProgressDto::Tool {
            index: 0,
            tool: "search".into(),
            target: Some("favicon".into()),
        });
        assert_eq!(
            run.phase,
            LivePhase::Running {
                kind: StepKind::Search,
                target: Some("favicon".into())
            }
        );
        run.apply(AgentProgressDto::Done {
            index: 0,
            step: step("search", AgentStepStatusDto::Empty, Some("favicon"), &[]),
        });
        run.apply(AgentProgressDto::Thinking { index: 1 });
        assert_eq!(run.phase, LivePhase::Analyzing);
        assert_eq!(run.phase.icon(), "sparkle");
        assert_eq!(run.steps.len(), 1);
        run.apply(AgentProgressDto::Tool {
            index: 1,
            tool: "repo_map".into(),
            target: Some("  ".into()),
        });
        assert_eq!(
            run.phase,
            LivePhase::Running {
                kind: StepKind::RepoMap,
                target: None
            }
        );
        assert_eq!(run.phase.icon(), "map");
        run.apply(AgentProgressDto::Answering);
        assert_eq!(run.phase, LivePhase::Answering);
        assert_eq!(run.phase.icon(), "pencil");
        assert_eq!(run.elapsed_ms(74_000), 73_000);
        assert_eq!(run.elapsed_ms(0), 0, "reloj hacia atrás");

        let mut chat = LiveRun::chat(0);
        assert_eq!(chat.phase, LivePhase::Waiting);
        chat.writing();
        assert_eq!(chat.phase, LivePhase::Writing);
    }

    #[test]
    fn i_224_recorta_objetivos_largos() {
        assert_eq!(short_target(" corto ", 10), "corto");
        assert_eq!(short_target("ñandúñandúñandú", 6), "ñandú…");
    }

    #[test]
    fn i_225_extrae_rutas_de_las_citas() {
        assert_eq!(
            citation_path("src/a.rs:10-20@abc1234").as_deref(),
            Some("src/a.rs")
        );
        assert_eq!(citation_path("README.md").as_deref(), Some("README.md"));
        assert_eq!(
            citation_path("./crates/x/lib.rs:7").as_deref(),
            Some("crates/x/lib.rs")
        );
        assert_eq!(citation_path("Makefile").as_deref(), Some("Makefile"));
        for bad in [
            "",
            "no es ruta",
            "https://x.dev/a.rs",
            "/etc/passwd",
            "src/",
        ] {
            assert_eq!(citation_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn i_225_archivos_de_un_paso_sin_repetir() {
        let s = step(
            "read_file",
            AgentStepStatusDto::Ok,
            Some("README.md"),
            &["README.md", "src/main.rs:1-4@abc"],
        );
        assert_eq!(step_files(&s), vec!["README.md", "src/main.rs"]);
        let search = step("search", AgentStepStatusDto::Ok, Some("favicon"), &[]);
        assert!(
            step_files(&search).is_empty(),
            "la consulta no es un archivo"
        );
        let denied = step("read_file", AgentStepStatusDto::Error, Some(".env"), &[]);
        assert!(
            step_files(&denied).is_empty(),
            "no se enlaza lo que no se pudo leer"
        );
    }

    #[test]
    fn i_225_resume_la_investigacion_en_una_linea() {
        let steps = vec![
            step("repo_map", AgentStepStatusDto::Ok, None, &[]),
            step("search", AgentStepStatusDto::Empty, Some("favicon"), &[]),
            step(
                "read_file",
                AgentStepStatusDto::Ok,
                Some("README.md"),
                &["README.md"],
            ),
            step(
                "read_file",
                AgentStepStatusDto::Ok,
                Some("README.md"),
                &["README.md"],
            ),
            step(
                "read_file",
                AgentStepStatusDto::Ok,
                Some("index.html"),
                &["index.html"],
            ),
            step("read_file", AgentStepStatusDto::Error, Some(".env"), &[]),
            step("git", AgentStepStatusDto::Ok, Some("recent"), &[]),
            step(
                "context",
                AgentStepStatusDto::Ok,
                Some("favicon"),
                &["src/a.rs:1-2@x"],
            ),
        ];
        assert_eq!(
            summarize(&steps),
            TraceSummary {
                steps: 8,
                files_read: 2,
                empty: 1,
                errors: 1
            }
        );
        assert_eq!(summarize(&[]), TraceSummary::default());
    }

    #[test]
    fn i_227_uso_del_contexto_comprensible() {
        let u = context_usage(4_100, 128_000);
        assert_eq!((u.percent, u.level), (3, UsageLevel::Normal));
        assert_eq!(context_usage(10, 128_000).percent, 1, "nunca «0 %» con uso");
        assert_eq!(context_usage(0, 128_000).percent, 0);
        assert_eq!(context_usage(90_000, 128_000).level, UsageLevel::Warning);
        assert_eq!(context_usage(500_000, 128_000).percent, 100);
        assert_eq!(context_usage(500_000, 128_000).level, UsageLevel::Danger);
        assert_eq!(
            context_usage(5, 0).percent,
            100,
            "límite 0 no divide por cero"
        );
    }

    #[test]
    fn i_227_tokens_compactos() {
        assert_eq!(format_tokens(0), "0");
        assert_eq!(format_tokens(950), "950");
        assert_eq!(format_tokens(4_100), "4.1k");
        assert_eq!(format_tokens(4_000), "4k");
        assert_eq!(format_tokens(12_345), "12k");
        assert_eq!(format_tokens(128_000), "128k");
        assert_eq!(format_tokens(999_999), "1M");
        assert_eq!(format_tokens(1_200_000), "1.2M");
    }

    #[test]
    fn i_227_los_modos_del_composer_rotan_con_las_flechas() {
        assert_eq!(ComposerMode::default(), ComposerMode::Context);
        assert_eq!(ComposerMode::Context.cycle(true), ComposerMode::Investigate);
        assert_eq!(ComposerMode::Plan.cycle(true), ComposerMode::Context);
        assert_eq!(ComposerMode::Context.cycle(false), ComposerMode::Plan);
        assert_eq!(ComposerMode::Investigate.icon(), "search");
    }

    #[test]
    fn i392_capacidades_del_modelo_en_el_compositor() {
        assert_eq!(
            model_capabilities("anthropic/claude-opus-5.5"),
            vec![ModelCapability::Vision]
        );
        assert_eq!(
            model_capabilities("openai/gpt-4o-mini"),
            vec![ModelCapability::Vision]
        );
        assert_eq!(
            model_capabilities("google/gemini-2.5-pro"),
            vec![ModelCapability::Vision]
        );
        assert!(model_capabilities("openrouter/free").is_empty());
        assert!(model_capabilities("meta-llama/llama-3").is_empty());
        assert_eq!(ModelCapability::Vision.icon(), "eye");
        assert_eq!(
            ModelCapability::Vision.label_key(),
            "assistant.capability_vision"
        );
    }

    #[test]
    fn i392_coste_estimado_por_modelo_y_tokens() {
        assert_eq!(
            estimated_cost_usd("openrouter/free", 1_000_000, 1_000_000),
            Some(0.0)
        );
        let opus = estimated_cost_usd("anthropic/claude-opus-5.5", 1_000_000, 1_000_000).unwrap();
        assert!((opus - 90.0).abs() < 1e-9);
        assert_eq!(estimated_cost_usd("modelo/desconocido", 10, 10), None);
        assert_eq!(
            format_cost("openrouter/free", 1_000, 2_000).as_deref(),
            Some("≈ $0.00")
        );
        assert_eq!(
            format_cost("anthropic/claude-opus-5.5", 0, 0).as_deref(),
            Some("≈ $0.00")
        );
        assert!(format_cost("modelo/desconocido", 10, 10).is_none());
    }

    #[test]
    fn i_227_las_sugerencias_eligen_modo_e_icono() {
        let modes: Vec<ComposerMode> = Suggestion::ALL.iter().map(|s| s.mode()).collect();
        assert_eq!(
            modes,
            [
                ComposerMode::Investigate,
                ComposerMode::Context,
                ComposerMode::Context,
                ComposerMode::Plan
            ]
        );
        assert!(Suggestion::Changes.attaches_changes());
        assert!(!Suggestion::Release.attaches_changes());
        assert_eq!(Suggestion::Overview.icon(), "map");
    }
}

#[test]
fn typing_effects_rotate_git_and_developer_symbols() {
    for style in [0, 1] {
        let icons = typing_icons(style);
        assert!(icons.contains(&"branch"));
        assert!(icons.contains(&"commit"));
        assert!(
            icons
                .iter()
                .all(|name| crate::icon_set::svg(name).is_some())
        );
        assert!(
            !icons
                .iter()
                .any(|name| matches!(*name, "package" | "send" | "sparkle"))
        );
    }
    assert!(typing_icons(1).contains(&"terminal"));
    assert!(typing_icons(0).contains(&"merge"));
}
