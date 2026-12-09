//! Progreso visible al eliminar un worktree (F-16.3). Lógica pura: se prueba en nativo.
//!
//! `git worktree remove` borra la carpeta archivo a archivo; con `vendor/` o `node_modules/`
//! puede tardar minutos y, sin más pista que un spinner, parece colgado.

use arka_contract::remove_worktree_phase as phase;

/// Fase previa al comando: la UI cierra los terminales abiertos en el worktree.
pub const DELETE_PHASE_TERMINALS: &str = "worktrees.phase_terminals";
/// Fase en la que git borra los archivos (la que puede tardar).
pub const DELETE_PHASE_REMOVE_KEY: &str = "worktrees.phase_remove";
/// A partir de cuántos segundos borrando se explica por qué tarda.
const SLOW_AFTER_SECS: u32 = 15;

/// Clave i18n de una fase emitida por el backend; `None` si no es una fase conocida.
pub fn delete_phase_key(chunk: &str) -> Option<&'static str> {
    match chunk {
        phase::CHECK => Some("worktrees.phase_check"),
        phase::STATUS => Some("worktrees.phase_status"),
        phase::MERGED => Some("worktrees.phase_merged"),
        phase::REMOVE => Some(DELETE_PHASE_REMOVE_KEY),
        phase::BRANCH => Some("worktrees.phase_branch"),
        _ => None,
    }
}

/// Tiempo transcurrido legible: `42 s`, `1 min 05 s`.
pub fn elapsed_label(secs: u32) -> String {
    if secs < 60 {
        format!("{secs} s")
    } else {
        format!("{} min {:02} s", secs / 60, secs % 60)
    }
}

/// Muestra la explicación de «tarda porque hay muchos archivos» solo cuando procede.
pub fn show_slow_hint(phase: Option<&str>, secs: u32) -> bool {
    phase == Some(DELETE_PHASE_REMOVE_KEY) && secs >= SLOW_AFTER_SECS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_16_3_cada_fase_del_borrado_tiene_un_texto_traducido() {
        for p in [
            phase::CHECK,
            phase::STATUS,
            phase::MERGED,
            phase::REMOVE,
            phase::BRANCH,
        ] {
            let key = delete_phase_key(p).unwrap_or_else(|| panic!("fase sin texto: {p}"));
            assert!(crate::i18n::entry(key).is_some(), "clave ausente: {key}");
        }
        assert!(crate::i18n::entry(DELETE_PHASE_TERMINALS).is_some());
        assert!(crate::i18n::entry("worktrees.phase_slow").is_some());
        assert_eq!(delete_phase_key("Receiving objects: 10%"), None);
    }

    #[test]
    fn f_16_3_el_tiempo_transcurrido_se_lee_de_un_vistazo() {
        assert_eq!(elapsed_label(0), "0 s");
        assert_eq!(elapsed_label(42), "42 s");
        assert_eq!(elapsed_label(65), "1 min 05 s");
        assert_eq!(elapsed_label(600), "10 min 00 s");
    }

    #[test]
    fn f_16_3_explica_la_espera_solo_al_borrar_archivos_y_tras_un_rato() {
        assert!(!show_slow_hint(Some(DELETE_PHASE_REMOVE_KEY), 5));
        assert!(show_slow_hint(Some(DELETE_PHASE_REMOVE_KEY), 15));
        assert!(!show_slow_hint(Some(DELETE_PHASE_TERMINALS), 60));
        assert!(!show_slow_hint(None, 60));
    }
}
