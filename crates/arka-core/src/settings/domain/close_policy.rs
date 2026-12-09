//! F-42: política de cierre de la ventana principal.
//!
//! Función pura: el ajuste × bandeja disponible × operaciones en curso deciden si la ventana se
//! oculta, la app sale o hay que pedir confirmación. El shell (Tauri) solo ejecuta la decisión.

use arka_contract::CloseBehavior;

/// Qué ha pedido el usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseTrigger {
    /// Botón de cerrar de la ventana (o Alt+F4).
    CloseButton,
    /// «Salir» de verdad: menú de la bandeja o Cmd/Ctrl+Q.
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    /// Ocultar la ventana; la app sigue en la bandeja.
    Hide,
    /// Terminar la app.
    Quit,
    /// Hay operaciones en curso: la interfaz pide confirmación antes de salir.
    ConfirmQuit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseContext {
    pub trigger: CloseTrigger,
    pub behavior: CloseBehavior,
    /// Hay icono en la bandeja (en Linux puede no haber StatusNotifier).
    pub tray_available: bool,
    /// Operaciones largas en curso (push, clone, indexación…).
    pub operations_running: usize,
}

impl CloseContext {
    /// «Segundo plano» elegido, pero sin bandeja: se cae a «salir» (y se avisa una vez).
    pub fn falls_back_to_quit(&self) -> bool {
        self.behavior == CloseBehavior::Background && !self.tray_available
    }
}

pub fn decide_close(ctx: CloseContext) -> CloseDecision {
    let hide = ctx.trigger == CloseTrigger::CloseButton
        && ctx.behavior == CloseBehavior::Background
        && ctx.tray_available;
    if hide {
        CloseDecision::Hide
    } else if ctx.operations_running > 0 {
        CloseDecision::ConfirmQuit
    } else {
        CloseDecision::Quit
    }
}

/// F-42.8: arrancado por el sistema con el ajuste activo y bandeja: la ventana empieza oculta.
/// Sin bandeja nunca se oculta (no habría forma de volver a ella).
pub fn starts_hidden(launched_at_login: bool, launch_at_login: bool, tray_available: bool) -> bool {
    launched_at_login && launch_at_login && tray_available
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(
        trigger: CloseTrigger,
        behavior: CloseBehavior,
        tray_available: bool,
        operations_running: usize,
    ) -> CloseContext {
        CloseContext {
            trigger,
            behavior,
            tray_available,
            operations_running,
        }
    }

    #[test]
    fn f_42_cerrar_en_segundo_plano_con_bandeja_oculta_aunque_haya_trabajo() {
        for running in [0, 3] {
            assert_eq!(
                decide_close(ctx(
                    CloseTrigger::CloseButton,
                    CloseBehavior::Background,
                    true,
                    running
                )),
                CloseDecision::Hide
            );
        }
    }

    #[test]
    fn f_42_cerrar_con_salir_se_comporta_como_hoy_salvo_trabajo_en_curso() {
        assert_eq!(
            decide_close(ctx(CloseTrigger::CloseButton, CloseBehavior::Quit, true, 0)),
            CloseDecision::Quit
        );
        assert_eq!(
            decide_close(ctx(CloseTrigger::CloseButton, CloseBehavior::Quit, true, 1)),
            CloseDecision::ConfirmQuit
        );
    }

    #[test]
    fn f_42_sin_bandeja_segundo_plano_cae_a_salir() {
        let idle = ctx(
            CloseTrigger::CloseButton,
            CloseBehavior::Background,
            false,
            0,
        );
        assert!(idle.falls_back_to_quit());
        assert_eq!(decide_close(idle), CloseDecision::Quit);
        let busy = CloseContext {
            operations_running: 2,
            ..idle
        };
        assert_eq!(decide_close(busy), CloseDecision::ConfirmQuit);
        assert!(
            !ctx(CloseTrigger::CloseButton, CloseBehavior::Quit, false, 0).falls_back_to_quit()
        );
        assert!(
            !ctx(
                CloseTrigger::CloseButton,
                CloseBehavior::Background,
                true,
                0
            )
            .falls_back_to_quit()
        );
    }

    #[test]
    fn f_42_salir_de_verdad_pide_confirmacion_solo_con_trabajo_en_curso() {
        for behavior in [CloseBehavior::Background, CloseBehavior::Quit] {
            for tray in [true, false] {
                assert_eq!(
                    decide_close(ctx(CloseTrigger::Quit, behavior, tray, 0)),
                    CloseDecision::Quit
                );
                assert_eq!(
                    decide_close(ctx(CloseTrigger::Quit, behavior, tray, 1)),
                    CloseDecision::ConfirmQuit
                );
            }
        }
    }

    #[test]
    fn f_42_8_solo_arranca_oculta_si_la_lanzo_el_sistema_con_el_ajuste_y_hay_bandeja() {
        assert!(starts_hidden(true, true, true));
        assert!(!starts_hidden(true, true, false), "sin bandeja, visible");
        assert!(!starts_hidden(false, true, true), "abierta a mano, visible");
        assert!(!starts_hidden(true, false, true), "ajuste desactivado");
    }
}
