//! Reglas del formulario de commit (F-04.4, F-04.5, #277). Lógica pura: se prueba en nativo.
//!
//! El mismo `CommitForm` se usa en la vista Cambios y al pie del panel WIP del Historial;
//! aquí vive todo lo que decide qué muestra: el contador del resumen, si el botón Commit está
//! habilitado y, si no, por qué; el rótulo del botón y si la IA puede generar el mensaje.

use crate::i18n::{t, tf};

/// Longitud recomendada del resumen (convención de git: la primera línea cabe en 72 columnas).
pub const SUMMARY_LIMIT: usize = 72;

/// Contador del resumen: «n/72» y si se ha pasado del límite recomendado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryCounter {
    pub text: String,
    pub over: bool,
}

/// Cuenta caracteres (no bytes): «ñ» o un emoji cuentan como uno.
pub fn summary_counter(summary: &str) -> SummaryCounter {
    let n = summary.chars().count();
    SummaryCounter {
        text: format!("{n}/{SUMMARY_LIMIT}"),
        over: n > SUMMARY_LIMIT,
    }
}

/// Motivo por el que todavía no se puede hacer commit, en orden de prioridad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitBlock {
    /// Hay archivos en conflicto: primero hay que resolverlos.
    Conflicts,
    /// No hay nada preparado y no es un *amend*.
    NothingStaged,
    /// El resumen está vacío o solo tiene espacios.
    EmptySummary,
}

impl CommitBlock {
    /// Pista que se muestra bajo el botón deshabilitado.
    pub fn hint(self) -> String {
        match self {
            CommitBlock::Conflicts => t("changes.resolve_first"),
            CommitBlock::NothingStaged => t("changes.stage_at_least_one"),
            CommitBlock::EmptySummary => t("changes.write_summary"),
        }
    }
}

/// Estado del formulario que decide si el commit está permitido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitState<'a> {
    pub staged: usize,
    pub conflicts: usize,
    pub amend: bool,
    pub summary: &'a str,
}

/// Tras un commit se vacía el mensaje, salvo que mientras tanto (hooks lentos) se haya escrito otro.
pub fn clears_message(current: (&str, &str), committed: (&str, &str)) -> bool {
    current == committed
}

/// F-04.5: sin conflictos, con algo preparado (o *amend*) y con resumen. `None` = se puede.
pub fn commit_block(state: CommitState<'_>) -> Option<CommitBlock> {
    if state.conflicts > 0 {
        Some(CommitBlock::Conflicts)
    } else if state.staged == 0 && !state.amend {
        Some(CommitBlock::NothingStaged)
    } else if state.summary.trim().is_empty() {
        Some(CommitBlock::EmptySummary)
    } else {
        None
    }
}

/// Rótulo del botón Commit: qué se va a hacer y en qué rama («ver antes de hacer»).
pub fn commit_label(staged: usize, amend: bool, branch: Option<&str>) -> String {
    let action = if amend {
        t("changes.amend")
    } else if staged > 0 {
        tf("changes.commit_count", &[("n", staged.to_string())])
    } else {
        t("changes.commit")
    };
    let branch = branch
        .map(str::to_string)
        .unwrap_or_else(|| t("changed_files.detached"));
    format!("{action} · {branch}")
}

/// F-12.2: la IA genera el mensaje a partir del diff preparado; sin nada preparado no hay
/// de dónde sacarlo. Devuelve la pista del botón (motivo si está deshabilitado).
pub fn ai_hint(staged: usize) -> (bool, String) {
    if staged == 0 {
        (false, t("changes.stage_first"))
    } else {
        (true, t("changes.generate_ai_hint"))
    }
}

/// #362: «Push tras commit». Un *amend* reescribe un commit que puede estar publicado: subirlo
/// exigiría forzar el push, que tiene su propio wizard. Por eso tras un *amend* no se publica solo.
pub fn push_after_commit(push_after: bool, amend: bool) -> bool {
    push_after && !amend
}

/// `Ctrl/Cmd + Enter` confirma el commit desde el resumen o la descripción.
pub fn is_submit_shortcut(key: &str, meta: bool, ctrl: bool) -> bool {
    key == "Enter" && (meta || ctrl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_04_4_tras_el_commit_no_se_borra_un_mensaje_nuevo() {
        assert!(clears_message(("fix", "a"), ("fix", "a")));
        assert!(!clears_message(("otra cosa", ""), ("fix", "a")));
        assert!(!clears_message(("fix", "a y b"), ("fix", "a")));
    }

    #[test]
    fn i362_push_after_commit_only_when_checked() {
        assert!(push_after_commit(true, false));
        assert!(!push_after_commit(false, false));
    }

    #[test]
    fn i362_no_automatic_push_after_amend() {
        assert!(!push_after_commit(true, true));
    }

    fn state(staged: usize, conflicts: usize, amend: bool, summary: &str) -> CommitState<'_> {
        CommitState {
            staged,
            conflicts,
            amend,
            summary,
        }
    }

    #[test]
    fn issue_277_counter_shows_used_over_limit_in_both_places() {
        assert_eq!(
            summary_counter(""),
            SummaryCounter {
                text: "0/72".into(),
                over: false
            }
        );
        assert_eq!(summary_counter("feat: algo").text, "10/72");
        assert!(!summary_counter(&"a".repeat(72)).over);
        assert!(summary_counter(&"a".repeat(73)).over);
    }

    #[test]
    fn issue_277_counter_counts_characters_not_bytes() {
        assert_eq!(summary_counter("añadir ñandú").text, "12/72");
    }

    #[test]
    fn f04_5_commit_block_reasons_in_priority_order() {
        assert_eq!(
            commit_block(state(0, 1, false, "")),
            Some(CommitBlock::Conflicts)
        );
        assert_eq!(
            commit_block(state(0, 0, false, "x")),
            Some(CommitBlock::NothingStaged)
        );
        assert_eq!(
            commit_block(state(2, 0, false, "   ")),
            Some(CommitBlock::EmptySummary)
        );
        assert_eq!(commit_block(state(2, 0, false, "feat: x")), None);
    }

    #[test]
    fn f04_5_amend_allows_commit_without_staged_files() {
        assert_eq!(commit_block(state(0, 0, true, "fix: x")), None);
        assert_eq!(
            commit_block(state(0, 0, true, "")),
            Some(CommitBlock::EmptySummary)
        );
        assert_eq!(
            commit_block(state(0, 2, true, "fix: x")),
            Some(CommitBlock::Conflicts)
        );
    }

    #[test]
    fn issue_277_every_block_has_a_hint() {
        for block in [
            CommitBlock::Conflicts,
            CommitBlock::NothingStaged,
            CommitBlock::EmptySummary,
        ] {
            assert!(!block.hint().is_empty());
        }
        assert_eq!(
            CommitBlock::NothingStaged.hint(),
            "Prepara al menos un archivo"
        );
    }

    #[test]
    fn issue_277_commit_label_says_what_and_where() {
        assert_eq!(commit_label(3, false, Some("main")), "Commit (3) · main");
        assert_eq!(commit_label(0, false, Some("main")), "Commit · main");
        assert_eq!(commit_label(3, true, Some("dev")), "Corregir último · dev");
        assert_eq!(
            commit_label(1, false, None),
            "Commit (1) · HEAD desacoplado"
        );
    }

    #[test]
    fn f12_2_ai_needs_staged_changes() {
        let (enabled, hint) = ai_hint(0);
        assert!(!enabled);
        assert_eq!(hint, "Prepara algún archivo primero");
        assert!(ai_hint(1).0);
    }

    #[test]
    fn f04_4_ctrl_or_cmd_enter_submits() {
        assert!(is_submit_shortcut("Enter", false, true));
        assert!(is_submit_shortcut("Enter", true, false));
        assert!(!is_submit_shortcut("Enter", false, false));
        assert!(!is_submit_shortcut("a", true, true));
    }
}
