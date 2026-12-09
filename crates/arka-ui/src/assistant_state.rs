//! Lógica pura del asistente (#224/#225/#227): indicador «investigando», resumen de la
//! investigación, uso del contexto y sugerencias del estado vacío.
//!
//! Se prueba en nativo (`cargo test -p arka-ui`); la vista solo pinta el resultado y traduce
//! cada variante con claves literales de i18n.

use arka_contract::{AgentProgressDto, AgentStepDto};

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

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{AgentStepStatusDto, ConfidenceDto};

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
}
