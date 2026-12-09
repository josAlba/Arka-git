//! F-06 (#279): lógica pura del wizard de reset («ver antes de hacer»).
//!
//! Qué le pasa a HEAD, al índice y al árbol de trabajo con cada tipo, cómo se nombra el destino
//! resuelto y qué cambios se pierden. Se prueba en nativo; la vista vive en
//! `screens/wizards/reset.rs`.

use arka_contract::{ResetKindDto, ResetPreviewDto};

/// Los tres tipos, en el orden de la tabla de efectos (de menos a más destructivo).
pub const RESET_KINDS: [ResetKindDto; 3] =
    [ResetKindDto::Soft, ResetKindDto::Mixed, ResetKindDto::Hard];

/// Qué le pasa a una zona (HEAD, índice o árbol de trabajo) con un tipo de reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetEffect {
    /// HEAD se mueve al destino.
    MovesHead,
    /// Se conserva tal cual.
    Kept,
    /// El índice conserva los cambios de los commits que salen (preparados).
    KeptStaged,
    /// El índice se reinicia y los cambios quedan sin preparar.
    Unstaged,
    /// El índice se reinicia al destino.
    Reset,
    /// Los cambios del árbol de trabajo se descartan.
    Discarded,
}

impl ResetEffect {
    /// Tono para la clase CSS (`reset-diagram-value <tono>`).
    pub fn tone(self) -> &'static str {
        match self {
            ResetEffect::MovesHead => "moved",
            ResetEffect::Kept | ResetEffect::KeptStaged => "kept",
            ResetEffect::Unstaged | ResetEffect::Reset | ResetEffect::Discarded => "reset",
        }
    }
}

/// Efecto de un tipo de reset en `[HEAD, índice, árbol de trabajo]`.
pub fn reset_effects(kind: ResetKindDto) -> [ResetEffect; 3] {
    let (index, worktree) = match kind {
        ResetKindDto::Soft => (ResetEffect::KeptStaged, ResetEffect::Kept),
        ResetKindDto::Mixed => (ResetEffect::Unstaged, ResetEffect::Kept),
        ResetKindDto::Hard => (ResetEffect::Reset, ResetEffect::Discarded),
    };
    [ResetEffect::MovesHead, index, worktree]
}

/// Destino resuelto para el resumen: «a1b2c3d · feat: algo» (solo el hash si no hay asunto).
pub fn target_label(preview: &ResetPreviewDto) -> String {
    let summary = preview.target_summary.trim();
    if summary.is_empty() {
        preview.short_target.clone()
    } else {
        format!("{} · {summary}", preview.short_target)
    }
}

/// Qué pasa con los cambios de los commits que salen de la rama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeavingFate {
    /// `--soft`: quedan preparados.
    Staged,
    /// `--mixed`: quedan sin preparar en el árbol de trabajo.
    Unstaged,
    /// `--hard`: desaparecen del árbol (solo se recuperan desde Reflog).
    Discarded,
}

pub fn leaving_fate(kind: ResetKindDto) -> LeavingFate {
    match kind {
        ResetKindDto::Soft => LeavingFate::Staged,
        ResetKindDto::Mixed => LeavingFate::Unstaged,
        ResetKindDto::Hard => LeavingFate::Discarded,
    }
}

/// Cambios sin commit que se pierden: solo con `--hard` (soft y mixed los conservan).
pub fn lost_changes(kind: ResetKindDto, preview: &ResetPreviewDto) -> Option<&[String]> {
    (kind == ResetKindDto::Hard).then_some(preview.uncommitted.as_slice())
}

/// Se puede confirmar: hay vista previa, no hay operación a medias y, con `--hard`, se ha
/// escrito el nombre de la rama.
pub fn can_confirm(
    kind: ResetKindDto,
    preview: Option<&ResetPreviewDto>,
    typed: &str,
    branch: &str,
) -> bool {
    match preview {
        Some(p) if !p.in_progress => kind != ResetKindDto::Hard || typed == branch,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview() -> ResetPreviewDto {
        ResetPreviewDto {
            target: "1111111aaaa".into(),
            short_target: "1111111".into(),
            target_summary: "feat: base".into(),
            head: "2222222bbbb".into(),
            branch: Some("main".into()),
            uncommitted: vec!["a.rs".into()],
            ..Default::default()
        }
    }

    #[test]
    fn f_06_279_tabla_de_efectos_por_tipo() {
        use ResetEffect::*;
        assert_eq!(
            reset_effects(ResetKindDto::Soft),
            [MovesHead, KeptStaged, Kept]
        );
        assert_eq!(
            reset_effects(ResetKindDto::Mixed),
            [MovesHead, Unstaged, Kept]
        );
        assert_eq!(
            reset_effects(ResetKindDto::Hard),
            [MovesHead, Reset, Discarded]
        );
        assert_eq!(RESET_KINDS.len(), 3);
        assert_eq!(MovesHead.tone(), "moved");
        assert_eq!(KeptStaged.tone(), "kept");
        assert_eq!(Discarded.tone(), "reset");
    }

    #[test]
    fn f_06_279_el_resumen_nombra_el_destino_con_hash_y_mensaje() {
        assert_eq!(target_label(&preview()), "1111111 · feat: base");
        let sin_asunto = ResetPreviewDto {
            target_summary: "  ".into(),
            ..preview()
        };
        assert_eq!(target_label(&sin_asunto), "1111111");
    }

    #[test]
    fn f_06_279_solo_hard_pierde_los_cambios_sin_commit() {
        let p = preview();
        assert_eq!(
            lost_changes(ResetKindDto::Hard, &p),
            Some(&["a.rs".to_string()][..])
        );
        assert_eq!(lost_changes(ResetKindDto::Mixed, &p), None);
        assert_eq!(lost_changes(ResetKindDto::Soft, &p), None);
        assert_eq!(leaving_fate(ResetKindDto::Soft), LeavingFate::Staged);
        assert_eq!(leaving_fate(ResetKindDto::Mixed), LeavingFate::Unstaged);
        assert_eq!(leaving_fate(ResetKindDto::Hard), LeavingFate::Discarded);
    }

    #[test]
    fn f_06_279_confirmar_exige_vista_previa_sin_operacion_en_curso() {
        let p = preview();
        assert!(can_confirm(ResetKindDto::Mixed, Some(&p), "", "main"));
        assert!(!can_confirm(ResetKindDto::Mixed, None, "", "main"));
        assert!(!can_confirm(ResetKindDto::Hard, Some(&p), "mai", "main"));
        assert!(can_confirm(ResetKindDto::Hard, Some(&p), "main", "main"));
        let busy = ResetPreviewDto {
            in_progress: true,
            ..preview()
        };
        assert!(!can_confirm(ResetKindDto::Soft, Some(&busy), "", "main"));
    }
}
