//! F-05: fila de una rama (local o remota) en la barra lateral.
//!
//! Como las filas de tags (#270), la fila es un `<button>` que se alcanza con el teclado y
//! sus acciones van como hermanas. Su nombre accesible empieza por el texto visible y añade
//! lo que la fila solo enseña con iconos (rama actual, si está en el remoto). Sin DOM: los
//! textos llegan ya traducidos.

/// Nombre accesible de la fila: `nombre ↑ahead ↓behind, extra, extra`.
///
/// Empieza por el texto visible tal cual se lee (WCAG 2.5.3, «etiqueta en el nombre»): el
/// nombre y las insignias de commits por delante (`↑n`) y por detrás (`↓n`), que solo se
/// pintan si son mayores que cero. Después, separadas por comas, las `extras` no vacías.
#[must_use]
pub fn branch_row_label(name: &str, ahead: u32, behind: u32, extras: &[&str]) -> String {
    let mut visible = vec![name.trim().to_string()];
    if ahead > 0 {
        visible.push(format!("↑{ahead}"));
    }
    if behind > 0 {
        visible.push(format!("↓{behind}"));
    }
    let mut label = visible.join(" ");
    for extra in extras.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
        label.push_str(", ");
        label.push_str(extra);
    }
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_label_names_the_visible_badges_and_the_icon_states() {
        assert_eq!(
            branch_row_label("main", 2, 1, &["Rama actual", "También en el remoto"]),
            "main ↑2 ↓1, Rama actual, También en el remoto"
        );
    }

    #[test]
    fn branch_label_omits_zero_counters_and_empty_extras() {
        assert_eq!(
            branch_row_label("feature/login", 0, 0, &["", "Solo local"]),
            "feature/login, Solo local"
        );
    }

    /// WCAG 2.5.3 (axe `label-content-name-mismatch`): el nombre accesible empieza por el
    /// texto visible de la fila, en el mismo orden.
    #[test]
    fn branch_label_starts_with_the_visible_text() {
        let label = branch_row_label("develop", 0, 3, &["Solo local"]);
        assert!(label.starts_with("develop ↓3"));
    }

    #[test]
    fn remote_branch_label_without_extras_is_the_visible_text() {
        assert_eq!(
            branch_row_label("origin/develop", 0, 0, &[]),
            "origin/develop"
        );
    }
}
