//! F-07.6: lógica pura del Conflict Wizard (se prueba en nativo).
//!
//! Decide textos según la operación, el progreso archivo a archivo, los atajos del editor y
//! cuándo abrir el wizard solo. Toda la lógica de git vive en el backend.

use crate::i18n::ts;
use arka_contract::{ConflictSessionDto, ConflictSessionFileDto, OperationStepDto, RepoOperation};

/// Pasos del wizard: resumen → archivo a archivo → revisión → continuar.
pub const STEP_SUMMARY: usize = 0;
pub const STEP_FILES: usize = 1;
pub const STEP_REVIEW: usize = 2;
pub const STEP_FINISH: usize = 3;

/// Nombre técnico de la operación (no se traduce, igual que en el banner).
pub fn operation_name(operation: Option<RepoOperation>) -> &'static str {
    match operation {
        Some(RepoOperation::Merge) => "merge",
        Some(RepoOperation::Rebase) => "rebase",
        Some(RepoOperation::CherryPick) => "cherry-pick",
        Some(RepoOperation::Revert) => "revert",
        Some(RepoOperation::Am) => "am",
        None => "stash",
    }
}

/// Texto del botón final («Continuar merge», «Continuar rebase»…). Sin operación (p. ej.
/// tras un `stash pop`) no hay nada que continuar: basta con marcar los archivos.
pub fn continue_label(operation: Option<RepoOperation>) -> &'static str {
    match operation {
        Some(RepoOperation::Merge) => ts("conflict_wizard.continue_merge"),
        Some(RepoOperation::Rebase) => ts("conflict_wizard.continue_rebase"),
        Some(RepoOperation::CherryPick) => ts("conflict_wizard.continue_cherry_pick"),
        Some(RepoOperation::Revert) => ts("conflict_wizard.continue_revert"),
        Some(RepoOperation::Am) => ts("conflict_wizard.continue_am"),
        None => ts("conflict_wizard.finish"),
    }
}

/// Textos que explican «nuestro» y «suyo» en lenguaje claro. En un rebase están
/// invertidos: «nuestro» es la base nueva y «suyo» tu propio commit.
pub fn sides_text(operation: Option<RepoOperation>, swapped: bool) -> (&'static str, &'static str) {
    if swapped {
        return (
            ts("conflict_wizard.ours_rebase"),
            ts("conflict_wizard.theirs_rebase"),
        );
    }
    match operation {
        Some(RepoOperation::Merge) => (
            ts("conflict_wizard.ours_merge"),
            ts("conflict_wizard.theirs_merge"),
        ),
        Some(RepoOperation::CherryPick) => (
            ts("conflict_wizard.ours_branch"),
            ts("conflict_wizard.theirs_cherry_pick"),
        ),
        Some(RepoOperation::Revert) => (
            ts("conflict_wizard.ours_branch"),
            ts("conflict_wizard.theirs_revert"),
        ),
        Some(RepoOperation::Am) => (
            ts("conflict_wizard.ours_branch"),
            ts("conflict_wizard.theirs_am"),
        ),
        Some(RepoOperation::Rebase) => (
            ts("conflict_wizard.ours_rebase"),
            ts("conflict_wizard.theirs_rebase"),
        ),
        None => (
            ts("conflict_wizard.ours_branch"),
            ts("conflict_wizard.theirs_stash"),
        ),
    }
}

/// «commit 3/7» (dato técnico, no se traduce).
pub fn step_label(step: Option<OperationStepDto>) -> Option<String> {
    step.map(|s| format!("commit {}/{}", s.current, s.total))
}

/// Bloques en conflicto que quedan en total.
pub fn total_blocks(files: &[ConflictSessionFileDto]) -> u32 {
    files.iter().map(|f| f.blocks).sum()
}

/// Archivos del recorrido. Se conservan los que ya se marcaron (para mostrar el progreso)
/// y se añaden los nuevos; si la operación pasó a otro commit, el recorrido empieza de cero.
pub fn track_files(
    known: &[String],
    previous_step: Option<OperationStepDto>,
    session: &ConflictSessionDto,
) -> Vec<String> {
    let mut out: Vec<String> = if previous_step == session.step {
        known.to_vec()
    } else {
        Vec::new()
    };
    for file in &session.files {
        if !out.contains(&file.path) {
            out.push(file.path.clone());
        }
    }
    out
}

/// `(resueltos, total)`: un archivo está resuelto cuando ya no figura como sin fusionar.
pub fn progress(known: &[String], pending: &[ConflictSessionFileDto]) -> (usize, usize) {
    let resolved = known
        .iter()
        .filter(|path| !pending.iter().any(|f| &f.path == *path))
        .count();
    (resolved, known.len().max(pending.len()))
}

/// Siguiente archivo que aún tiene marcadores, empezando tras `current` y dando la vuelta.
pub fn next_with_markers(
    files: &[ConflictSessionFileDto],
    current: Option<&str>,
) -> Option<String> {
    let start = current
        .and_then(|c| files.iter().position(|f| f.path == c))
        .map_or(0, |i| i + 1);
    files
        .iter()
        .cycle()
        .skip(start)
        .take(files.len())
        .find(|f| f.has_markers && Some(f.path.as_str()) != current)
        .map(|f| f.path.clone())
}

/// Archivo a mostrar en el editor: el elegido si sigue pendiente; si no, el primero con
/// marcadores; si no, el primero de la lista.
pub fn pick_file(files: &[ConflictSessionFileDto], selected: Option<&str>) -> Option<String> {
    if let Some(sel) = selected
        && files.iter().any(|f| f.path == sel)
    {
        return Some(sel.to_string());
    }
    files
        .iter()
        .find(|f| f.has_markers)
        .or_else(|| files.first())
        .map(|f| f.path.clone())
}

/// Al paso final solo se llega con todos los archivos marcados (F-07.5).
pub fn can_finish(session: &ConflictSessionDto) -> bool {
    session.files.is_empty()
}

/// Acción del editor de conflictos asociada a una tecla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorKey {
    Ours,
    Theirs,
    BothOursFirst,
    BothTheirsFirst,
    Next,
    Previous,
}

/// Atajos del editor (solo con el foco en él y nunca mientras se escribe):
/// `O` nuestro, `T` suyo, `B` ambos (nuestro primero), `⇧B` ambos (suyo primero),
/// `N`/`J` siguiente bloque y `P`/`K` anterior.
pub fn editor_key(key: &str, typing: bool, ctrl: bool, meta: bool, alt: bool) -> Option<EditorKey> {
    if typing || ctrl || meta || alt {
        return None;
    }
    match key {
        "o" | "O" => Some(EditorKey::Ours),
        "t" | "T" => Some(EditorKey::Theirs),
        "b" => Some(EditorKey::BothOursFirst),
        "B" => Some(EditorKey::BothTheirsFirst),
        "n" | "N" | "j" | "J" => Some(EditorKey::Next),
        "p" | "P" | "k" | "K" => Some(EditorKey::Previous),
        _ => None,
    }
}

/// Atajos que se muestran como ayuda en el editor: `(tecla canónica, clave i18n)`.
pub const EDITOR_SHORTCUTS: &[(&str, &str)] = &[
    ("O", "conflict.accept_ours"),
    ("T", "conflict.accept_theirs"),
    ("B", "conflict.both_ours"),
    ("Shift+B", "conflict.both_theirs"),
    ("N", "conflict.next"),
    ("P", "conflict.previous"),
];

/// El wizard se abre solo cuando en la misma ruta se pasa de 0 archivos en conflicto a
/// alguno (al fallar un merge, rebase, cherry-pick, pull o stash pop). Abrir un repositorio
/// que ya estaba en conflicto o cambiar de worktree no lo abre: para eso está el banner.
pub fn should_auto_open(previous: Option<(&str, usize)>, path: &str, conflicts: usize) -> bool {
    matches!(previous, Some((p, 0)) if p == path) && conflicts > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, blocks: u32, has_markers: bool) -> ConflictSessionFileDto {
        ConflictSessionFileDto {
            path: path.into(),
            blocks,
            has_markers,
        }
    }

    fn session(step: Option<(u32, u32)>, files: Vec<ConflictSessionFileDto>) -> ConflictSessionDto {
        ConflictSessionDto {
            operation: Some(RepoOperation::Rebase),
            step: step.map(|(current, total)| OperationStepDto { current, total }),
            files,
            ..Default::default()
        }
    }

    #[test]
    fn f_07_6_el_boton_final_nombra_la_operacion() {
        assert_eq!(
            continue_label(Some(RepoOperation::Merge)),
            "Continuar fusión"
        );
        assert_eq!(
            continue_label(Some(RepoOperation::Rebase)),
            "Continuar rebase"
        );
        assert_eq!(continue_label(None), "Terminar");
        assert_eq!(
            operation_name(Some(RepoOperation::CherryPick)),
            "cherry-pick"
        );
    }

    #[test]
    fn f_07_6_en_un_rebase_se_explican_los_lados_invertidos() {
        assert_eq!(
            sides_text(Some(RepoOperation::Rebase), true),
            (
                "La base nueva sobre la que se reaplican tus commits.",
                "Tu commit, que se está reaplicando."
            )
        );
        assert_eq!(
            sides_text(Some(RepoOperation::Merge), false),
            (
                ts("conflict_wizard.ours_merge"),
                ts("conflict_wizard.theirs_merge")
            )
        );
        assert_eq!(
            sides_text(None, false).1,
            ts("conflict_wizard.theirs_stash")
        );
    }

    #[test]
    fn f_07_6_el_paso_del_rebase_se_muestra_como_commit_n_de_m() {
        assert_eq!(
            step_label(Some(OperationStepDto {
                current: 3,
                total: 7
            }))
            .as_deref(),
            Some("commit 3/7")
        );
        assert_eq!(step_label(None), None);
    }

    #[test]
    fn f_07_6_el_progreso_cuenta_los_archivos_ya_marcados() {
        let first = session(None, vec![file("a", 1, true), file("b", 2, true)]);
        let known = track_files(&[], None, &first);
        assert_eq!(progress(&known, &first.files), (0, 2));
        assert_eq!(total_blocks(&first.files), 3);

        let after = session(None, vec![file("b", 2, true)]);
        let known = track_files(&known, None, &after);
        assert_eq!(known, ["a", "b"]);
        assert_eq!(progress(&known, &after.files), (1, 2));

        let done = session(None, vec![]);
        assert_eq!(
            progress(&track_files(&known, None, &done), &done.files),
            (2, 2)
        );
        assert!(can_finish(&done) && !can_finish(&after));
    }

    #[test]
    fn f_07_6_al_pasar_al_siguiente_commit_el_recorrido_empieza_de_cero() {
        let step3 = session(Some((3, 7)), vec![file("a", 1, true)]);
        let known = track_files(&[], None, &step3);
        let step4 = session(Some((4, 7)), vec![file("c", 1, true)]);
        let known = track_files(&known, step3.step, &step4);
        assert_eq!(known, ["c"]);
        assert_eq!(progress(&known, &step4.files), (0, 1));
    }

    #[test]
    fn f_07_6_se_navega_al_siguiente_archivo_con_marcadores() {
        let files = vec![file("a", 1, true), file("b", 0, false), file("c", 1, true)];
        assert_eq!(next_with_markers(&files, Some("a")).as_deref(), Some("c"));
        assert_eq!(next_with_markers(&files, Some("c")).as_deref(), Some("a"));
        assert_eq!(next_with_markers(&files, None).as_deref(), Some("a"));
        assert_eq!(next_with_markers(&[file("a", 1, true)], Some("a")), None);
        assert_eq!(next_with_markers(&[], None), None);
    }

    #[test]
    fn f_07_6_se_elige_el_archivo_del_editor() {
        let files = vec![file("a", 0, false), file("b", 1, true)];
        assert_eq!(pick_file(&files, Some("a")).as_deref(), Some("a"));
        assert_eq!(pick_file(&files, Some("x")).as_deref(), Some("b"));
        assert_eq!(pick_file(&files, None).as_deref(), Some("b"));
        assert_eq!(
            pick_file(&[file("a", 0, false)], None).as_deref(),
            Some("a")
        );
        assert_eq!(pick_file(&[], None), None);
    }

    #[test]
    fn f_07_6_atajos_del_editor_sin_interferir_al_escribir() {
        assert_eq!(
            editor_key("o", false, false, false, false),
            Some(EditorKey::Ours)
        );
        assert_eq!(
            editor_key("t", false, false, false, false),
            Some(EditorKey::Theirs)
        );
        assert_eq!(
            editor_key("b", false, false, false, false),
            Some(EditorKey::BothOursFirst)
        );
        assert_eq!(
            editor_key("B", false, false, false, false),
            Some(EditorKey::BothTheirsFirst)
        );
        assert_eq!(
            editor_key("j", false, false, false, false),
            Some(EditorKey::Next)
        );
        assert_eq!(
            editor_key("k", false, false, false, false),
            Some(EditorKey::Previous)
        );
        assert_eq!(editor_key("o", true, false, false, false), None);
        assert_eq!(editor_key("o", false, true, false, false), None);
        assert_eq!(editor_key("o", false, false, true, false), None);
        assert_eq!(editor_key("x", false, false, false, false), None);
    }

    #[test]
    fn f_07_6_se_abre_solo_al_aparecer_conflictos_en_la_misma_ruta() {
        assert!(should_auto_open(Some(("/r", 0)), "/r", 2));
        assert!(!should_auto_open(None, "/r", 2), "al abrir el repositorio");
        assert!(
            !should_auto_open(Some(("/r", 1)), "/r", 2),
            "ya había conflictos"
        );
        assert!(!should_auto_open(Some(("/w", 0)), "/r", 2), "otro worktree");
        assert!(!should_auto_open(Some(("/r", 0)), "/r", 0));
    }
}
