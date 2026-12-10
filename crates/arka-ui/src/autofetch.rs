//! F-08.1: fetch automático del repositorio abierto. Lógica pura (se prueba en nativo): cuándo
//! toca lanzarlo, el estado que ve el indicador de la barra y sus textos.

use crate::format::relative_from_diff;
use crate::i18n::{t, tf};

/// Opciones del selector de Ajustes (`0` = desactivado).
pub const AUTO_FETCH_OPTIONS: [u32; 7] = [0, 1, 5, 10, 15, 30, 60];

/// Cada cuánto se comprueba si toca un fetch (y se refresca el «hace X»).
pub const CHECK_PERIOD_MS: u32 = 15_000;

/// Último fetch del repositorio (automático o manual) tal como lo ve el indicador.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FetchState {
    /// Último intento, con éxito o sin él: marca el siguiente fetch automático.
    pub last_attempt_ms: Option<f64>,
    pub last_success_ms: Option<f64>,
    pub running: bool,
    /// Error del último intento; se muestra solo en el tooltip, sin toasts.
    pub error: Option<String>,
}

impl FetchState {
    pub fn started(&mut self, now_ms: f64) {
        self.running = true;
        self.last_attempt_ms = Some(now_ms);
    }

    pub fn succeeded(&mut self, now_ms: f64) {
        self.running = false;
        self.last_attempt_ms = Some(now_ms);
        self.last_success_ms = Some(now_ms);
        self.error = None;
    }

    pub fn failed(&mut self, now_ms: f64, message: impl Into<String>) {
        self.running = false;
        self.last_attempt_ms = Some(now_ms);
        self.error = Some(message.into());
    }

    /// F-08.1/F-28: un fallo del fetch automático se notifica solo si el intento anterior no
    /// falló ya; si la red sigue caída no se insiste cada pocos minutos.
    pub fn should_notify_failure(&self) -> bool {
        self.error.is_none()
    }
}

/// Lo que impide un fetch automático aunque haya pasado el intervalo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Blockers {
    /// Ya hay un fetch/pull/push en curso en el repositorio.
    pub network_busy: bool,
    /// La ventana está oculta (`document.hidden`).
    pub hidden: bool,
    /// El repositorio no tiene remotos.
    pub no_remote: bool,
}

impl Blockers {
    fn any(self) -> bool {
        self.network_busy || self.hidden || self.no_remote
    }
}

/// F-42: la ventana oculta pausa el fetch automático, salvo que esté en la bandeja: Arka
/// sigue trabajando en segundo plano.
pub fn paused_by_hidden_window(document_hidden: bool, hidden_to_tray: bool) -> bool {
    document_hidden && !hidden_to_tray
}

/// ¿Toca un fetch automático ahora? `armed_ms` es cuándo se armó el temporizador (al abrir el
/// repo o cambiar el ajuste); cuenta solo si el repo no tiene aún ningún intento.
pub fn is_due(
    state: &FetchState,
    now_ms: f64,
    armed_ms: f64,
    minutes: u32,
    blockers: Blockers,
) -> bool {
    if minutes == 0 || state.running || blockers.any() {
        return false;
    }
    let since = state.last_attempt_ms.unwrap_or(armed_ms);
    now_ms - since >= f64::from(minutes) * 60_000.0
}

/// Texto discreto del indicador: «Traído hace 2 minutos», «Comprobando origin…» o nada.
pub fn status_label(state: &FetchState, now_ms: f64) -> Option<String> {
    if state.running {
        return Some(t("repo.autofetch_running"));
    }
    let at = state.last_success_ms?;
    Some(tf(
        "repo.autofetch_last",
        &[("ago", relative_from_diff((at - now_ms) / 1000.0))],
    ))
}

/// Tooltip del indicador: el error del último intento o la explicación del ajuste.
pub fn status_tooltip(state: &FetchState, minutes: u32) -> String {
    if let Some(error) = &state.error {
        return tf("repo.autofetch_failed", &[("error", error.clone())]);
    }
    if minutes == 0 {
        t("repo.autofetch_off")
    } else {
        tf("repo.autofetch_every", &[("n", minutes.to_string())])
    }
}

/// Aviso de commits por traer tras un fetch: «↓3 en origin/main».
pub fn incoming_label(behind: u32, upstream: Option<&str>) -> Option<String> {
    let upstream = upstream?;
    (behind > 0).then(|| {
        tf(
            "repo.autofetch_incoming",
            &[
                ("n", behind.to_string()),
                ("upstream", upstream.to_string()),
            ],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: f64 = 60_000.0;

    #[test]
    fn f_08_1_solo_notifica_el_primer_fallo_seguido() {
        let mut s = FetchState::default();
        assert!(s.should_notify_failure(), "primer fallo");
        s.failed(0.0, "sin red");
        assert!(
            !s.should_notify_failure(),
            "el fallo se repite: no se insiste"
        );
        s.succeeded(MIN);
        assert!(s.should_notify_failure(), "tras un éxito vuelve a avisar");
    }

    #[test]
    fn f_08_1_toca_al_cumplirse_el_intervalo_desde_que_se_armo() {
        let state = FetchState::default();
        assert!(!is_due(&state, 4.0 * MIN, 0.0, 5, Blockers::default()));
        assert!(is_due(&state, 5.0 * MIN, 0.0, 5, Blockers::default()));
        assert!(is_due(&state, 61.0 * MIN, 0.0, 60, Blockers::default()));
    }

    #[test]
    fn f_08_1_con_0_minutos_nunca_toca() {
        let state = FetchState::default();
        assert!(!is_due(&state, 1_000.0 * MIN, 0.0, 0, Blockers::default()));
    }

    #[test]
    fn f_08_1_cuenta_desde_el_ultimo_intento_aunque_fallara() {
        let mut state = FetchState::default();
        state.started(10.0 * MIN);
        state.failed(10.5 * MIN, "sin red");
        // El armado es más antiguo, pero manda el último intento: no se reintenta en bucle.
        assert!(!is_due(&state, 14.0 * MIN, 0.0, 5, Blockers::default()));
        assert!(is_due(&state, 15.5 * MIN, 0.0, 5, Blockers::default()));
    }

    #[test]
    fn f_08_1_no_lanza_si_hay_red_en_curso_ventana_oculta_o_sin_remotos() {
        let state = FetchState::default();
        for blockers in [
            Blockers {
                network_busy: true,
                ..Default::default()
            },
            Blockers {
                hidden: true,
                ..Default::default()
            },
            Blockers {
                no_remote: true,
                ..Default::default()
            },
        ] {
            assert!(
                !is_due(&state, 10.0 * MIN, 0.0, 5, blockers),
                "{blockers:?}"
            );
        }
        let mut running = FetchState::default();
        running.started(0.0);
        assert!(!is_due(&running, 10.0 * MIN, 0.0, 5, Blockers::default()));
    }

    #[test]
    fn f_42_4_el_fetch_automatico_sigue_con_la_ventana_en_la_bandeja() {
        assert!(paused_by_hidden_window(true, false), "minimizada: pausa");
        assert!(!paused_by_hidden_window(true, true), "en la bandeja: sigue");
        assert!(!paused_by_hidden_window(false, false));
        assert!(!paused_by_hidden_window(false, true));
    }

    #[test]
    fn f_08_1_el_estado_recuerda_exito_y_error() {
        let mut state = FetchState::default();
        state.started(1.0);
        assert!(state.running);
        state.failed(2.0, "auth");
        assert_eq!(state.error.as_deref(), Some("auth"));
        assert_eq!(state.last_success_ms, None);
        state.started(3.0);
        state.succeeded(4.0);
        assert!(!state.running);
        assert_eq!(state.error, None);
        assert_eq!(state.last_success_ms, Some(4.0));
        assert_eq!(state.last_attempt_ms, Some(4.0));
    }

    #[test]
    fn f_08_1_textos_del_indicador() {
        let mut state = FetchState::default();
        assert_eq!(
            status_label(&state, 0.0),
            None,
            "sin fetch aún, no hay «hace X»"
        );
        state.succeeded(0.0);
        assert_eq!(
            status_label(&state, 2.0 * MIN).as_deref(),
            Some("Traído hace 2 minutos")
        );
        state.started(3.0 * MIN);
        assert_eq!(
            status_label(&state, 3.0 * MIN).as_deref(),
            Some("Comprobando remotos…")
        );
        assert_eq!(
            status_tooltip(&FetchState::default(), 5),
            "Trae cambios automáticamente cada 5 min"
        );
        assert_eq!(
            status_tooltip(&FetchState::default(), 0),
            "Traer automáticamente está desactivado"
        );
        state.failed(4.0 * MIN, "Error de autenticación");
        assert_eq!(
            status_tooltip(&state, 5),
            "No se pudieron traer los cambios automáticamente: Error de autenticación"
        );
    }

    #[test]
    fn f_08_1_aviso_de_commits_por_traer() {
        assert_eq!(
            incoming_label(3, Some("origin/main")).as_deref(),
            Some("↓3 en origin/main")
        );
        assert_eq!(incoming_label(0, Some("origin/main")), None);
        assert_eq!(incoming_label(3, None), None);
    }

    #[test]
    fn f_08_1_opciones_del_ajuste() {
        assert_eq!(AUTO_FETCH_OPTIONS, [0, 1, 5, 10, 15, 30, 60]);
        assert!(AUTO_FETCH_OPTIONS.contains(&arka_contract::DEFAULT_AUTO_FETCH_MINUTES));
        assert!(
            AUTO_FETCH_OPTIONS
                .iter()
                .all(|m| *m <= arka_contract::MAX_AUTO_FETCH_MINUTES)
        );
    }
}
