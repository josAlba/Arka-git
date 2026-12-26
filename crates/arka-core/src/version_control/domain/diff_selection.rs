//! Selección de hunks/líneas sobre un diff unificado (F-04.2/F-04.3).
//!
//! El parser convierte la salida de `git diff` en una estructura estable y el constructor de
//! parches genera un patch parcial que `git apply` pueda aplicar sobre el índice
//! (`--cached`) o sobre el árbol de trabajo:
//!
//! - **Forward** (stage): el lado viejo del parche es el índice y se aplican solo los cambios
//!   seleccionados hacia el árbol de trabajo.
//! - **Reverse** (unstage/discard): el lado viejo del parche es el lado nuevo del diff (índice o
//!   árbol de trabajo) y se revierten solo los cambios seleccionados.
//!
//! Los cambios no seleccionados se convierten en contexto (si existen en el lado destino) o se
//! omiten (si no existen), de modo que `git apply` nunca toca lo que el usuario no marcó.

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::shared::{AppResult, fail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Add,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// Contenido sin el prefijo `+`, `-` o espacio.
    pub text: String,
    /// La línea original iba seguida de `\ No newline at end of file`.
    pub no_newline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub old_start: u32,
    pub old_count: u32,
    pub new_start: u32,
    pub new_count: u32,
    /// Texto tras el `@@` de cierre (incluye el espacio inicial, p. ej. ` fn main()`).
    pub section: String,
    pub lines: Vec<DiffLine>,
}

/// Diff de un único archivo, ya separado en hunks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDiff {
    /// Etiqueta cruda de `--- ` (p. ej. `a/src/lib.rs`); `None` si es `/dev/null`.
    pub old_path: Option<String>,
    /// Etiqueta cruda de `+++ ` (p. ej. `b/src/lib.rs`); `None` si es `/dev/null`.
    pub new_path: Option<String>,
    /// Modo del archivo (`100644`, `100755`…) si aparece en la cabecera.
    pub mode: Option<String>,
    /// Líneas de cabecera que se conservan (`diff --git`, `index`, `similarity`…).
    pub header: Vec<String>,
    pub hunks: Vec<DiffHunk>,
    pub binary: bool,
}

impl FileDiff {
    pub fn is_empty(&self) -> bool {
        self.hunks.is_empty()
    }
}

/// Selección de líneas cambiadas dentro de un hunk. `lines` vacío = todo el hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkSelection {
    pub hunk: usize,
    pub lines: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchDirection {
    /// Aplica los cambios seleccionados del lado viejo al nuevo.
    Forward,
    /// Revierte los cambios seleccionados del lado nuevo al viejo.
    Reverse,
}

/// Huella estable del diff: la UI la envía de vuelta para detectar cambios concurrentes.
pub fn diff_fingerprint(diff: &str) -> String {
    // FNV-1a de 64 bits: sin dependencias, determinista y suficiente para detectar staleness.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in diff.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Convierte la salida de `git diff` en un `FileDiff` (solo el primer archivo).
pub fn parse_file_diff(diff: &str) -> FileDiff {
    let mut file = FileDiff::default();
    let mut current: Option<DiffHunk> = None;
    let mut saw_file = false;

    for raw in diff.split('\n') {
        if raw.starts_with("diff --git ") {
            if saw_file {
                break;
            }
            saw_file = true;
            file.header.push(raw.to_string());
            continue;
        }

        if let Some(rest) = raw.strip_prefix("@@ ") {
            if let Some(hunk) = current.take() {
                file.hunks.push(hunk);
            }
            if let Some(mut hunk) = parse_hunk_header(rest) {
                // Las líneas del hunk conservan el orden y los marcadores de fin de archivo.
                hunk.lines = Vec::new();
                current = Some(hunk);
            }
            continue;
        }

        if let Some(hunk) = current.as_mut() {
            if raw.starts_with("\\ No newline at end of file") {
                if let Some(last) = hunk.lines.last_mut() {
                    last.no_newline = true;
                }
                continue;
            }
            let Some((prefix, text)) = split_prefix(raw) else {
                continue;
            };
            let line = DiffLine {
                kind: prefix,
                text: text.to_string(),
                no_newline: false,
            };
            hunk.lines.push(line);
            continue;
        }

        // Cabecera del archivo (antes del primer hunk).
        if let Some(rest) = raw.strip_prefix("--- ") {
            file.old_path = path_label(rest);
            continue;
        }
        if let Some(rest) = raw.strip_prefix("+++ ") {
            file.new_path = path_label(rest);
            continue;
        }
        if let Some(rest) = raw.strip_prefix("new file mode ") {
            file.mode = Some(rest.trim().to_string());
            continue;
        }
        if let Some(rest) = raw.strip_prefix("deleted file mode ") {
            file.mode = Some(rest.trim().to_string());
            continue;
        }
        if raw.starts_with("Binary files ") || raw.starts_with("GIT binary patch") {
            file.binary = true;
        }
        if raw.starts_with("index ")
            && let Some(mode) = raw.split_whitespace().nth(2)
        {
            file.mode = Some(mode.to_string());
        }
        if !raw.is_empty() {
            file.header.push(raw.to_string());
        }
    }

    if let Some(hunk) = current {
        file.hunks.push(hunk);
    }
    file
}

/// Separa el prefijo de una línea de contenido (`+`, `-` o espacio).
fn split_prefix(raw: &str) -> Option<(DiffLineKind, &str)> {
    let first = raw.chars().next()?;
    let kind = match first {
        '+' => DiffLineKind::Add,
        '-' => DiffLineKind::Remove,
        ' ' => DiffLineKind::Context,
        _ => return None,
    };
    Some((kind, &raw[first.len_utf8()..]))
}

fn path_label(rest: &str) -> Option<String> {
    let value = rest.trim();
    (value != "/dev/null").then(|| value.to_string())
}

fn parse_hunk_header(rest: &str) -> Option<DiffHunk> {
    let rest = rest.strip_prefix('-')?;
    let (old_start, old_count, rest) = take_range(rest)?;
    let rest = rest.strip_prefix(" +")?;
    let (new_start, new_count, rest) = take_range(rest)?;
    let section = rest.strip_prefix(" @@")?.to_string();
    Some(DiffHunk {
        old_start,
        old_count,
        new_start,
        new_count,
        section,
        lines: Vec::new(),
    })
}

/// Consume `inicio[,longitud]`. Si falta la longitud, vale 1.
fn take_range(s: &str) -> Option<(u32, u32, &str)> {
    let digits = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if digits == 0 {
        return None;
    }
    let start = s[..digits].parse().ok()?;
    let rest = &s[digits..];
    let Some(after) = rest.strip_prefix(',') else {
        return Some((start, 1, rest));
    };
    let n = after
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after.len());
    if n == 0 {
        return None;
    }
    let count = after[..n].parse().ok()?;
    Some((start, count, &after[n..]))
}

/// Construye el patch parcial de una selección. Devuelve `vc.no-selection` si no hay cambios
/// marcados, `vc.selection-invalid` si la selección no encaja en el diff y `vc.diff-not-utf8` si el
/// parche contendría texto que git no entregó en UTF-8.
pub fn build_selection_patch(
    diff: &FileDiff,
    selection: &[HunkSelection],
    direction: PatchDirection,
) -> AppResult<String> {
    if diff.binary {
        return fail(
            "vc.diff-unsupported",
            "No se puede seleccionar por líneas en un archivo binario",
        );
    }
    if diff.hunks.is_empty() {
        return fail("vc.diff-empty", "El archivo no tiene cambios de texto");
    }
    if selection.is_empty() {
        return fail("vc.no-selection", "Selecciona al menos un hunk o una línea");
    }

    let mut selected_by_hunk = HashSet::new();
    for item in selection {
        if item.hunk >= diff.hunks.len() {
            return fail(
                "vc.selection-invalid",
                "La selección apunta a un hunk que ya no existe",
            );
        }
        if !selected_by_hunk.insert(item.hunk) {
            return fail(
                "vc.selection-invalid",
                "La selección contiene un hunk repetido",
            );
        }
    }

    let mut body = String::new();
    let mut delta: i64 = 0;
    let mut total_adds = 0usize;
    let mut total_removes = 0usize;
    let mut total_context = 0usize;
    let mut selected_adds = 0usize;
    let mut selected_removes = 0usize;

    for (index, hunk) in diff.hunks.iter().enumerate() {
        for line in &hunk.lines {
            match line.kind {
                DiffLineKind::Add => total_adds += 1,
                DiffLineKind::Remove => total_removes += 1,
                DiffLineKind::Context => total_context += 1,
            }
        }

        let Some(item) = selection.iter().find(|s| s.hunk == index) else {
            continue;
        };
        let selected = resolve_lines(hunk, item)?;
        if selected.is_empty() {
            return fail(
                "vc.selection-invalid",
                format!("El hunk {} no tiene líneas cambiadas", index + 1),
            );
        }

        let (from_start, old_count, new_count, hunk_body, adds, removes) =
            build_hunk(hunk, &selected, direction, delta);
        if adds == 0 && removes == 0 {
            return fail(
                "vc.selection-invalid",
                "La selección no contiene cambios que aplicar",
            );
        }
        selected_adds += adds;
        selected_removes += removes;
        write!(
            body,
            "@@ -{from_start},{old_count} +{},{new_count} @@{}\n{}",
            to_start(from_start, old_count, new_count, delta),
            hunk.section,
            hunk_body
        )
        .expect("escritura en String");
        delta += i64::from(new_count) - i64::from(old_count);
    }

    if selected_adds == 0 && selected_removes == 0 {
        return fail("vc.no-selection", "Selecciona al menos un hunk o una línea");
    }

    let forward = direction == PatchDirection::Forward;
    let old_absent = if forward {
        diff.old_path.is_none()
    } else {
        diff.new_path.is_none()
    };
    let new_absent = if forward {
        diff.new_path.is_none()
            && total_context == 0
            && total_adds == 0
            && selected_removes == total_removes
    } else {
        diff.old_path.is_none()
            && total_context == 0
            && total_removes == 0
            && selected_adds == total_adds
    };

    let old_label = if old_absent {
        None
    } else if forward {
        diff.old_path.as_ref().or(diff.new_path.as_ref())
    } else {
        diff.new_path.as_ref().or(diff.old_path.as_ref())
    };
    let new_label = if new_absent {
        None
    } else if forward {
        diff.new_path.as_ref().or(diff.old_path.as_ref())
    } else {
        diff.old_path.as_ref().or(diff.new_path.as_ref())
    };

    let mut patch = String::new();
    // Solo se aplican las líneas elegidas: el cambio de permisos no forma parte de la selección.
    let header = diff
        .header
        .iter()
        .filter(|l| !l.starts_with("old mode ") && !l.starts_with("new mode "));
    for line in header {
        patch.push_str(line);
        patch.push('\n');
    }
    let mode = diff.mode.as_deref().unwrap_or("100644");
    if old_absent && !new_absent {
        writeln!(patch, "new file mode {mode}").expect("escritura en String");
    } else if new_absent {
        writeln!(patch, "deleted file mode {mode}").expect("escritura en String");
    }
    writeln!(
        patch,
        "--- {}",
        old_label.map_or("/dev/null", String::as_str)
    )
    .expect("escritura en String");
    writeln!(
        patch,
        "+++ {}",
        new_label.map_or("/dev/null", String::as_str)
    )
    .expect("escritura en String");
    patch.push_str(&body);
    // La salida de git llega decodificada: los bytes que no eran UTF-8 ya son `U+FFFD` y aplicar el
    // parche los escribiría en el índice o en el archivo.
    if patch.contains(char::REPLACEMENT_CHARACTER) {
        return fail(
            "vc.diff-not-utf8",
            "Las líneas elegidas (o su contexto) no están en UTF-8 y se corromperían. Prepara o descarta el archivo completo.",
        );
    }
    Ok(patch)
}

fn resolve_lines(hunk: &DiffHunk, item: &HunkSelection) -> AppResult<HashSet<usize>> {
    let changed: Vec<usize> = hunk
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.kind != DiffLineKind::Context)
        .map(|(i, _)| i)
        .collect();
    if item.lines.is_empty() {
        return Ok(changed.into_iter().collect());
    }
    let mut selected = HashSet::new();
    for index in &item.lines {
        let Some(line) = hunk.lines.get(*index) else {
            return fail(
                "vc.selection-invalid",
                "La selección apunta a una línea que ya no existe",
            );
        };
        if line.kind == DiffLineKind::Context {
            return fail(
                "vc.selection-invalid",
                "Solo se pueden seleccionar líneas añadidas o borradas",
            );
        }
        selected.insert(*index);
    }
    Ok(selected)
}

type HunkBuild = (u32, u32, u32, String, usize, usize);

fn build_hunk(
    hunk: &DiffHunk,
    selected: &HashSet<usize>,
    direction: PatchDirection,
    _delta: i64,
) -> HunkBuild {
    let mut body = String::new();
    let mut old_count = 0u32;
    let mut new_count = 0u32;
    let mut adds = 0usize;
    let mut removes = 0usize;
    for (index, line) in hunk.lines.iter().enumerate() {
        let is_selected = selected.contains(&index);
        let (prefix, old, new) = match (direction, line.kind, is_selected) {
            (_, DiffLineKind::Context, _) => (' ', true, true),
            (PatchDirection::Forward, DiffLineKind::Add, true) => ('+', false, true),
            (PatchDirection::Forward, DiffLineKind::Add, false) => continue,
            (PatchDirection::Forward, DiffLineKind::Remove, true) => ('-', true, false),
            (PatchDirection::Forward, DiffLineKind::Remove, false) => (' ', true, true),
            (PatchDirection::Reverse, DiffLineKind::Add, true) => ('-', true, false),
            (PatchDirection::Reverse, DiffLineKind::Add, false) => (' ', true, true),
            (PatchDirection::Reverse, DiffLineKind::Remove, true) => ('+', false, true),
            (PatchDirection::Reverse, DiffLineKind::Remove, false) => continue,
        };
        if is_selected {
            match line.kind {
                DiffLineKind::Add => adds += 1,
                DiffLineKind::Remove => removes += 1,
                DiffLineKind::Context => {}
            }
        }
        if old {
            old_count += 1;
        }
        if new {
            new_count += 1;
        }
        push_line(&mut body, prefix, line);
    }
    let from_start = match direction {
        PatchDirection::Forward => hunk.old_start,
        PatchDirection::Reverse => hunk.new_start,
    };
    (from_start, old_count, new_count, body, adds, removes)
}

fn push_line(out: &mut String, prefix: char, line: &DiffLine) {
    out.push(prefix);
    out.push_str(&line.text);
    out.push('\n');
    if line.no_newline {
        out.push_str("\\ No newline at end of file\n");
    }
}

/// Inicio del rango destino. Respeta las convenciones de los hunks con longitud cero.
fn to_start(from_start: u32, from_count: u32, to_count: u32, delta: i64) -> i64 {
    let base = i64::from(from_start) + delta;
    if to_count == 0 {
        base.saturating_sub(1)
    } else if from_count == 0 {
        base + 1
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(diff: &str) -> FileDiff {
        parse_file_diff(diff)
    }

    #[test]
    fn f_04_2_no_construye_parches_con_texto_que_no_era_utf8() {
        let diff = parse_file_diff(
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1,2 @@\n uno\n+caf\u{FFFD}\n\
             @@ -10 +11,2 @@\n diez\n+once\n",
        );
        let build = |hunk| {
            build_selection_patch(
                &diff,
                &[HunkSelection {
                    hunk,
                    lines: vec![],
                }],
                PatchDirection::Forward,
            )
        };
        assert_eq!(build(0).unwrap_err().code, "vc.diff-not-utf8");
        // Un hunk legible del mismo archivo sí se puede preparar.
        assert!(build(1).unwrap().contains("+once"));
    }

    #[test]
    fn f_04_2_parsea_hunks_lineas_y_marcador_sin_newline() {
        let diff = [
            "diff --git a/f b/f",
            "index 111..222 100644",
            "--- a/f",
            "+++ b/f",
            "@@ -1,3 +1,4 @@ fn main()",
            " uno",
            "-dos",
            "+DOS",
            "+extra",
            " tres",
            "\\ No newline at end of file",
            "",
        ]
        .join("\n");
        let f = lines(&diff);
        assert_eq!(f.old_path.as_deref(), Some("a/f"));
        assert_eq!(f.new_path.as_deref(), Some("b/f"));
        assert_eq!(f.mode.as_deref(), Some("100644"));
        assert_eq!(f.hunks.len(), 1);
        let h = &f.hunks[0];
        assert_eq!(
            (h.old_start, h.old_count, h.new_start, h.new_count),
            (1, 3, 1, 4)
        );
        assert_eq!(h.section, " fn main()");
        assert_eq!(
            h.lines.iter().map(|l| l.kind).collect::<Vec<_>>(),
            [
                DiffLineKind::Context,
                DiffLineKind::Remove,
                DiffLineKind::Add,
                DiffLineKind::Add,
                DiffLineKind::Context
            ]
        );
        assert!(h.lines[4].no_newline);
        assert_eq!(h.lines[2].text, "DOS");
    }

    #[test]
    fn f_04_2_valida_cabeceras_y_varios_hunks() {
        let f = lines("@@ -1 +1 @@\n-a\n+b\n@@ -10,0 +11,2 @@\n+x\n+y\n");
        assert_eq!(f.hunks.len(), 2);
        assert_eq!(
            (
                f.hunks[0].old_count,
                f.hunks[0].new_count,
                f.hunks[1].old_count,
                f.hunks[1].new_count
            ),
            (1, 1, 0, 2)
        );
        assert_eq!(parse_file_diff("@@ -a +1 @@").hunks.len(), 0);
    }

    #[test]
    fn f_04_2_stage_de_una_linea_convierte_el_resto_en_contexto() {
        let diff =
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,4 +1,4 @@\n a\n-b\n+B\n c\n-d\n+D\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 0,
                lines: vec![1, 2],
            }],
            PatchDirection::Forward,
        )
        .unwrap();
        // d→D no está seleccionado: la d se conserva como contexto y la D se omite.
        assert!(
            patch.contains("@@ -1,4 +1,4 @@\n a\n-b\n+B\n c\n d\n"),
            "{patch}"
        );
        assert!(!patch.contains("+D"));
        // Cabecera con el mismo path.
        assert!(patch.contains("--- a/f") && patch.contains("+++ b/f"));
    }

    #[test]
    fn f_04_2_stage_de_un_hunk_entero_mantiene_los_demas_fuera() {
        let diff = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n a\n-b\n+B\n@@ -10,2 +10,2 @@\n c\n-d\n+D\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 1,
                lines: vec![],
            }],
            PatchDirection::Forward,
        )
        .unwrap();
        assert!(!patch.contains("-b") && !patch.contains("+B"), "{patch}");
        // El segundo hunk empieza en la misma línea vieja; el nuevo conserva el delta 0.
        assert!(patch.contains("@@ -10,2 +10,2 @@"), "{patch}");
        assert!(patch.contains("-d\n+D\n"));
    }

    #[test]
    fn f_04_2_ajusta_el_inicio_nuevo_segun_el_delta_acumulado() {
        let diff = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,3 @@\n a\n+b\n c\n@@ -6,2 +7,2 @@\n d\n-e\n+E\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[
                HunkSelection {
                    hunk: 0,
                    lines: vec![],
                },
                HunkSelection {
                    hunk: 1,
                    lines: vec![],
                },
            ],
            PatchDirection::Forward,
        )
        .unwrap();
        assert!(patch.contains("@@ -6,2 +7,2 @@"), "{patch}");
    }

    #[test]
    fn f_04_2_reverse_quita_lo_anadido_y_restaura_lo_borrado() {
        let diff = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 0,
                lines: vec![],
            }],
            PatchDirection::Reverse,
        )
        .unwrap();
        assert!(
            patch.contains("--- b/f\n+++ a/f\n@@ -1,3 +1,3 @@\n a\n+b\n-B\n c\n"),
            "{patch}"
        );
    }

    #[test]
    fn f_04_2_archivo_nuevo_parcial_se_marca_como_new_file() {
        let diff = "diff --git a/n b/n\nnew file mode 100644\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,3 @@\n+uno\n+dos\n+tres\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 0,
                lines: vec![1],
            }],
            PatchDirection::Forward,
        )
        .unwrap();
        assert!(patch.contains("new file mode 100644"), "{patch}");
        assert!(patch.contains("--- /dev/null\n+++ b/n"), "{patch}");
        assert!(patch.contains("@@ -0,0 +1,1 @@\n+dos\n"), "{patch}");
    }

    #[test]
    fn f_04_2_archivo_nuevo_reverse_parcial_no_lo_borra() {
        let diff = "diff --git a/n b/n\nnew file mode 100644\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,3 @@\n+uno\n+dos\n+tres\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 0,
                lines: vec![1],
            }],
            PatchDirection::Reverse,
        )
        .unwrap();
        assert!(!patch.contains("deleted file mode"), "{patch}");
        assert!(patch.contains("--- b/n\n+++ b/n"), "{patch}");
        assert!(
            patch.contains("@@ -1,3 +1,2 @@\n uno\n-dos\n tres\n"),
            "{patch}"
        );
    }

    #[test]
    fn f_04_2_archivo_nuevo_reverse_total_lo_borra() {
        let diff = "diff --git a/n b/n\nnew file mode 100644\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n+uno\n+dos\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 0,
                lines: vec![],
            }],
            PatchDirection::Reverse,
        )
        .unwrap();
        assert!(patch.contains("deleted file mode 100644"), "{patch}");
        assert!(patch.contains("+++ /dev/null"), "{patch}");
        assert!(patch.contains("@@ -1,2 +0,0 @@\n-uno\n-dos\n"), "{patch}");
    }

    #[test]
    fn f_04_3_archivo_borrado_parcial_conserva_el_archivo() {
        let diff = "diff --git a/d b/d\ndeleted file mode 100644\n--- a/d\n+++ /dev/null\n@@ -1,3 +0,0 @@\n-a\n-b\n-c\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 0,
                lines: vec![1],
            }],
            PatchDirection::Forward,
        )
        .unwrap();
        assert!(!patch.contains("deleted file mode"), "{patch}");
        assert!(patch.contains("--- a/d\n+++ a/d"), "{patch}");
        assert!(patch.contains("@@ -1,3 +1,2 @@\n a\n-b\n c\n"), "{patch}");
    }

    #[test]
    fn f_04_3_archivo_borrado_reverse_lo_recrea() {
        let diff = "diff --git a/d b/d\ndeleted file mode 100644\n--- a/d\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-a\n-b\n";
        let f = lines(diff);
        let patch = build_selection_patch(
            &f,
            &[HunkSelection {
                hunk: 0,
                lines: vec![1],
            }],
            PatchDirection::Reverse,
        )
        .unwrap();
        assert!(patch.contains("new file mode 100644"), "{patch}");
        assert!(patch.contains("--- /dev/null\n+++ a/d"), "{patch}");
        assert!(patch.contains("@@ -0,0 +1,1 @@\n+b\n"), "{patch}");
    }

    #[test]
    fn f_04_2_errores_de_seleccion() {
        let f = lines("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n a\n-b\n+B\n");
        assert_eq!(
            build_selection_patch(&f, &[], PatchDirection::Forward)
                .unwrap_err()
                .code,
            "vc.no-selection"
        );
        assert_eq!(
            build_selection_patch(
                &f,
                &[HunkSelection {
                    hunk: 0,
                    lines: vec![0]
                }],
                PatchDirection::Forward
            )
            .unwrap_err()
            .code,
            "vc.selection-invalid"
        );
        assert_eq!(
            build_selection_patch(
                &f,
                &[HunkSelection {
                    hunk: 9,
                    lines: vec![1]
                }],
                PatchDirection::Forward
            )
            .unwrap_err()
            .code,
            "vc.selection-invalid"
        );
    }

    #[test]
    fn f_04_2_huella_estable_y_sensible_al_contenido() {
        assert_eq!(diff_fingerprint("abc"), diff_fingerprint("abc"));
        assert_ne!(diff_fingerprint("abc"), diff_fingerprint("abd"));
        assert_eq!(diff_fingerprint("").len(), 16);
    }

    #[test]
    fn f_04_2_la_seleccion_de_lineas_no_arrastra_el_cambio_de_modo() {
        let diff = lines(
            "diff --git a/f b/f\nold mode 100644\nnew mode 100755\nindex 111..222\n\
             --- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\n",
        );
        for direction in [PatchDirection::Forward, PatchDirection::Reverse] {
            let patch = build_selection_patch(
                &diff,
                &[HunkSelection {
                    hunk: 0,
                    lines: vec![],
                }],
                direction,
            )
            .unwrap();
            assert!(!patch.contains("mode"), "{patch}");
        }
    }
}
