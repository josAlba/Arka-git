//! F-33.7: seguimiento de correcciones.
//!
//! Dado el diff de un archivo entre el commit sobre el que se hizo un comentario y el head actual
//! (`git diff <commit> <head> -- <ruta>`), decide si las líneas comentadas han cambiado desde entonces.
//! Lógica pura: solo interpreta texto.

use arka_contract::{FixStatusDto, ReviewSideDto};

/// Lee `@@ -a[,b] +c[,d] @@` y devuelve `(a, b)` (inicio y longitud del lado viejo).
fn old_range(header: &str) -> Option<(u32, u32)> {
    let rest = header.strip_prefix("@@ -")?;
    let range = rest.split_whitespace().next()?;
    let (start, len) = match range.split_once(',') {
        Some((s, l)) => (s.parse().ok()?, l.parse().ok()?),
        None => (range.parse().ok()?, 1),
    };
    Some((start, len))
}

/// ¿Alguna línea de `start..=end` (numeración del commit del comentario) se borró o modificó, o se
/// insertó algo entre ellas? Un archivo borrado cuenta como cambiado.
pub fn commented_lines_changed(diff: &str, start: u32, end: u32) -> bool {
    let (start, end) = (start.min(end), start.max(end));
    let mut old_no: Option<u32> = None;
    for raw in diff.lines() {
        if raw.starts_with("deleted file mode") || raw == "+++ /dev/null" {
            return true;
        }
        if raw.starts_with("@@ ") {
            old_no = old_range(raw).map(|(s, len)| if len == 0 { s + 1 } else { s });
            continue;
        }
        let Some(no) = old_no else { continue };
        match raw.as_bytes().first() {
            Some(b'-') => {
                if (start..=end).contains(&no) {
                    return true;
                }
                old_no = Some(no + 1);
            }
            // Inserción antes de la línea vieja `no`: solo cuenta si cae dentro del bloque comentado.
            Some(b'+') => {
                if start < no && no <= end {
                    return true;
                }
            }
            Some(b'\\') => {}
            _ => old_no = Some(no + 1),
        }
    }
    false
}

/// Estado de un comentario frente al head actual. `diff` es `None` si no se pudo calcular (p. ej. el
/// commit del comentario no está en local).
pub fn fix_status(
    commit: &str,
    head: &str,
    side: ReviewSideDto,
    lines: (u32, u32),
    diff: Option<&str>,
) -> FixStatusDto {
    if same_commit(commit, head) {
        return FixStatusDto::Current;
    }
    // El lado base no cambia al avanzar el head: lo comentado sigue ahí.
    if side == ReviewSideDto::Left {
        return FixStatusDto::Pending;
    }
    match diff {
        None => FixStatusDto::Unknown,
        Some(d) if commented_lines_changed(d, lines.0, lines.1) => FixStatusDto::PossiblyFixed,
        Some(_) => FixStatusDto::Pending,
    }
}

/// Dos hashes del mismo commit (uno puede estar abreviado).
pub fn same_commit(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    !a.is_empty() && !b.is_empty() && (a.starts_with(b) || b.starts_with(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/src/a.rs b/src/a.rs
index 1111111..2222222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -10,5 +10,6 @@ fn main() {
 let a = 1;
 let b = 2;
-let c = nombre;
+let c = validar(nombre);
+let d = 4;
 let e = 5;
 let f = 6;
@@ -40,0 +42,2 @@ fn otra() {
+// nuevo
+// más
";

    #[test]
    fn f_33_7_una_linea_modificada_esta_posiblemente_corregida() {
        assert!(commented_lines_changed(DIFF, 12, 12));
    }

    #[test]
    fn f_33_7_las_lineas_de_contexto_y_las_de_fuera_del_hunk_no_cambian() {
        for line in [10, 11, 13, 14, 1, 30, 41] {
            assert!(!commented_lines_changed(DIFF, line, line), "línea {line}");
        }
    }

    #[test]
    fn f_33_7_una_insercion_dentro_de_un_bloque_comentado_cuenta_y_en_el_borde_no() {
        // `@@ -40,0 +42,2 @@` inserta tras la línea 40, es decir, antes de la 41.
        assert!(commented_lines_changed(DIFF, 40, 41));
        assert!(!commented_lines_changed(DIFF, 41, 45));
        assert!(!commented_lines_changed(DIFF, 38, 40));
        // Rango al revés: se normaliza.
        assert!(commented_lines_changed(DIFF, 13, 11));
    }

    #[test]
    fn f_33_7_un_archivo_borrado_esta_posiblemente_corregido() {
        let deleted = "diff --git a/x b/x\ndeleted file mode 100644\n--- a/x\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n";
        assert!(commented_lines_changed(deleted, 50, 50));
    }

    #[test]
    fn f_33_7_sin_diff_no_hay_cambios() {
        assert!(!commented_lines_changed("", 3, 3));
    }

    #[test]
    fn f_33_7_estado_segun_commit_lado_y_diff() {
        let r = ReviewSideDto::Right;
        assert_eq!(
            fix_status("abc1234", "abc1234def", r, (12, 12), Some(DIFF)),
            FixStatusDto::Current
        );
        assert_eq!(
            fix_status("aaa", "bbb", r, (12, 12), Some(DIFF)),
            FixStatusDto::PossiblyFixed
        );
        assert_eq!(
            fix_status("aaa", "bbb", r, (11, 11), Some(DIFF)),
            FixStatusDto::Pending
        );
        assert_eq!(
            fix_status("aaa", "bbb", r, (12, 12), None),
            FixStatusDto::Unknown
        );
        assert_eq!(
            fix_status("aaa", "bbb", ReviewSideDto::Left, (12, 12), Some(DIFF)),
            FixStatusDto::Pending
        );
    }

    #[test]
    fn f_33_7_hashes_vacios_no_son_el_mismo_commit() {
        assert!(!same_commit("", "abc"));
        assert!(same_commit("abc", "abcdef"));
        assert!(!same_commit("abd", "abcdef"));
    }
}
