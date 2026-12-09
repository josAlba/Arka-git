//! F-42.5: estado de la interfaz que sobrevive a salir del todo y relanzar Arka.
//!
//! Lógica pura (se prueba en nativo): qué se guarda, cómo se lee y cómo se toleran datos
//! antiguos o corruptos. El `Store` solo lo lee al arrancar y lo escribe en `localStorage`.
//!
//! Mientras la ventana solo está oculta en la bandeja, el WASM sigue vivo y no hace falta
//! restaurar nada: esto es para el relanzamiento.

use std::collections::BTreeMap;

use arka_contract::HistoryFilterDto;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Clave de `localStorage`. Las pestañas abiertas siguen en `arka.tabs` (compatibilidad).
pub const SESSION_KEY: &str = "arka.session";

/// Versión del formato. Un número mayor (de una versión futura de Arka) se ignora.
pub const SESSION_VERSION: u32 = 1;

/// Terminales por repositorio que se reabren como mucho (el estado debe ser pequeño).
pub const MAX_TERMINALS_PER_REPO: usize = 8;

/// F-42.7: caracteres del borrador del asistente que se guardan como mucho.
pub const MAX_DRAFT_CHARS: usize = 8_000;

/// Pestaña activa de la ventana.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "path")]
pub enum ActiveTab {
    #[default]
    Projects,
    Settings,
    Repo(String),
}

/// Terminal abierta: tras relanzar se reabre con el mismo `cwd` y un shell nuevo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSession {
    pub cwd: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub color: u8,
}

/// Estado de una pestaña de repositorio.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RepoSession {
    /// Id estable de la vista (`graph`, `changes`…); uno desconocido vuelve al Historial.
    pub view: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<String>,
    #[serde(skip_serializing_if = "is_default_filter")]
    pub filter: HistoryFilterDto,
    pub assistant_open: bool,
    /// Conversación del asistente abierta (el historial ya vive en el backend).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    pub terminal_panel_open: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terminals: Vec<TerminalSession>,
    /// F-42.6: desplazamiento vertical del Historial (px).
    #[serde(skip_serializing_if = "is_zero")]
    pub history_scroll: f64,
    /// F-42.7: texto sin enviar del asistente.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assistant_draft: String,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// F-42.6: un desplazamiento guardado inválido (negativo, NaN…) vuelve arriba del todo.
pub fn sanitize_scroll(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value.round()
    } else {
        0.0
    }
}

/// F-42.7: recorta el borrador a `MAX_DRAFT_CHARS` sin partir caracteres.
pub fn clamp_draft(draft: &str) -> String {
    draft.chars().take(MAX_DRAFT_CHARS).collect()
}

fn is_default_filter(filter: &HistoryFilterDto) -> bool {
    *filter == HistoryFilterDto::default()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionState {
    pub version: u32,
    pub active: ActiveTab,
    pub repos: BTreeMap<String, RepoSession>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            version: SESSION_VERSION,
            active: ActiveTab::Projects,
            repos: BTreeMap::new(),
        }
    }
}

impl SessionState {
    /// Lee lo guardado sin fallar nunca: sin datos, corruptos o de una versión futura dan el
    /// estado por defecto; una pestaña ilegible se descarta sin perder las demás.
    pub fn parse(raw: Option<&str>) -> Self {
        let Some(Value::Object(root)) = raw.and_then(|raw| serde_json::from_str(raw).ok()) else {
            return Self::default();
        };
        // Sin `version` se trata como la primera (datos de una build previa al versionado).
        let version = root
            .get("version")
            .map_or(Some(1), |v| v.as_u64().and_then(|v| u32::try_from(v).ok()));
        if !version.is_some_and(|v| (1..=SESSION_VERSION).contains(&v)) {
            return Self::default();
        }
        let active = root
            .get("active")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let repos = match root.get("repos") {
            Some(Value::Object(map)) => map
                .iter()
                .filter_map(|(path, value)| {
                    let mut repo: RepoSession = serde_json::from_value(value.clone()).ok()?;
                    repo.terminals.truncate(MAX_TERMINALS_PER_REPO);
                    repo.history_scroll = sanitize_scroll(repo.history_scroll);
                    repo.assistant_draft = clamp_draft(&repo.assistant_draft);
                    Some((path.clone(), repo))
                })
                .collect(),
            _ => BTreeMap::new(),
        };
        Self {
            version: SESSION_VERSION,
            active,
            repos,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// La pestaña activa a restaurar, solo si sigue abierta (si no, Proyectos).
    pub fn restored_active(&self, open_repos: &[String]) -> ActiveTab {
        match &self.active {
            ActiveTab::Repo(path) if !open_repos.contains(path) => ActiveTab::Projects,
            other => other.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SessionState {
        let mut repos = BTreeMap::new();
        repos.insert(
            "/home/ana/arka".to_string(),
            RepoSession {
                view: "changes".into(),
                worktree: Some("/home/ana/arka-feature".into()),
                selected: Some("a1b2c3".into()),
                filter: HistoryFilterDto {
                    author: Some("Ana".into()),
                    ..Default::default()
                },
                assistant_open: true,
                conversation: Some("conv-1".into()),
                terminal_panel_open: true,
                terminals: vec![TerminalSession {
                    cwd: "/home/ana/arka".into(),
                    branch: "main".into(),
                    color: 2,
                }],
                history_scroll: 1_240.0,
                assistant_draft: "¿Por qué falla el build?".into(),
            },
        );
        SessionState {
            version: SESSION_VERSION,
            active: ActiveTab::Repo("/home/ana/arka".into()),
            repos,
        }
    }

    #[test]
    fn f_42_5_el_estado_hace_ida_y_vuelta() {
        let state = sample();
        assert_eq!(SessionState::parse(Some(&state.to_json())), state);
        let settings = SessionState {
            active: ActiveTab::Settings,
            ..SessionState::default()
        };
        assert_eq!(SessionState::parse(Some(&settings.to_json())), settings);
    }

    #[test]
    fn f_42_5_el_estado_guardado_es_pequeno() {
        let json = SessionState {
            repos: [("/r".to_string(), RepoSession::default())].into(),
            ..SessionState::default()
        }
        .to_json();
        assert!(!json.contains("filter"), "{json}");
        assert!(!json.contains("terminals"), "{json}");
        assert!(!json.contains("historyScroll"), "{json}");
        assert!(!json.contains("assistantDraft"), "{json}");
        assert!(json.contains(r#""version":1"#), "{json}");
    }

    #[test]
    fn f_42_5_migra_datos_sin_version_ni_campos_nuevos() {
        let old = r#"{"active":{"kind":"repo","path":"/r"},"repos":{"/r":{"view":"activity"}}}"#;
        let state = SessionState::parse(Some(old));
        assert_eq!(state.version, SESSION_VERSION);
        assert_eq!(state.active, ActiveTab::Repo("/r".into()));
        let repo = &state.repos["/r"];
        assert_eq!(repo.view, "activity");
        assert!(!repo.assistant_open);
        assert!(repo.terminals.is_empty());
    }

    #[test]
    fn f_42_5_datos_corruptos_o_futuros_vuelven_al_estado_por_defecto() {
        for raw in [
            None,
            Some(""),
            Some("{no es json"),
            Some("[]"),
            Some("42"),
            Some(r#"{"version":99,"active":{"kind":"settings"}}"#),
            Some(r#"{"version":"uno"}"#),
            Some(r#"{"version":0}"#),
        ] {
            assert_eq!(SessionState::parse(raw), SessionState::default(), "{raw:?}");
        }
    }

    #[test]
    fn f_42_5_una_pestana_ilegible_no_se_lleva_por_delante_las_demas() {
        let raw = r#"{"version":1,"active":{"kind":"nope"},"repos":{
            "/ok":{"view":"graph","assistantOpen":true},
            "/mal":{"view":7},
            "/raro":"texto"
        }}"#;
        let state = SessionState::parse(Some(raw));
        assert_eq!(state.active, ActiveTab::Projects, "activa ilegible");
        assert_eq!(state.repos.len(), 1);
        assert!(state.repos["/ok"].assistant_open);
    }

    #[test]
    fn f_42_5_limita_las_terminales_a_reabrir() {
        let mut state = sample();
        let repo = state.repos.get_mut("/home/ana/arka").unwrap();
        repo.terminals = (0..20)
            .map(|i| TerminalSession {
                cwd: format!("/t/{i}"),
                branch: String::new(),
                color: 0,
            })
            .collect();
        let parsed = SessionState::parse(Some(&state.to_json()));
        assert_eq!(
            parsed.repos["/home/ana/arka"].terminals.len(),
            MAX_TERMINALS_PER_REPO
        );
    }

    #[test]
    fn f_42_6_el_scroll_del_historial_se_sanea() {
        assert_eq!(sanitize_scroll(812.4), 812.0);
        for bad in [-5.0, f64::NAN, f64::INFINITY, 0.0] {
            assert_eq!(sanitize_scroll(bad), 0.0, "{bad}");
        }
        let raw = r#"{"version":1,"repos":{"/r":{"view":"graph","historyScroll":-30}}}"#;
        assert_eq!(
            SessionState::parse(Some(raw)).repos["/r"].history_scroll,
            0.0
        );
        let raw = r#"{"version":1,"repos":{"/r":{"historyScroll":"mucho"}}}"#;
        assert!(
            SessionState::parse(Some(raw)).repos.is_empty(),
            "entrada ilegible"
        );
    }

    #[test]
    fn f_42_7_el_borrador_del_asistente_se_guarda_recortado() {
        let long = "ñ".repeat(MAX_DRAFT_CHARS + 50);
        assert_eq!(clamp_draft(&long).chars().count(), MAX_DRAFT_CHARS);
        assert_eq!(clamp_draft("hola"), "hola");
        let state = SessionState {
            repos: [(
                "/r".to_string(),
                RepoSession {
                    assistant_draft: long,
                    ..RepoSession::default()
                },
            )]
            .into(),
            ..SessionState::default()
        };
        let parsed = SessionState::parse(Some(&state.to_json()));
        assert_eq!(
            parsed.repos["/r"].assistant_draft.chars().count(),
            MAX_DRAFT_CHARS
        );
    }

    #[test]
    fn f_42_5_la_pestana_activa_solo_se_restaura_si_sigue_abierta() {
        let state = sample();
        assert_eq!(
            state.restored_active(&["/home/ana/arka".to_string()]),
            ActiveTab::Repo("/home/ana/arka".into())
        );
        assert_eq!(state.restored_active(&[]), ActiveTab::Projects);
        let settings = SessionState {
            active: ActiveTab::Settings,
            ..SessionState::default()
        };
        assert_eq!(settings.restored_active(&[]), ActiveTab::Settings);
    }
}
