//! #270 (F-10): fila de un tag en la barra lateral.
//!
//! La fila es un `<button>` que se alcanza con el teclado. Su nombre accesible reúne lo
//! que la fila enseña con iconos e insignias (anotado, fecha, publicado o solo local),
//! para que un lector de pantalla no dependa del `title` de cada icono. Sin DOM: los
//! textos llegan ya traducidos.

/// Nombre accesible de la fila: `nombre anotado fecha, estado remoto`.
///
/// Empieza por el texto visible tal cual se lee (WCAG 2.5.3, «etiqueta en el nombre») y
/// añade después lo que solo se ve como icono. `annotated` es la etiqueta traducida de
/// «anotado» (`None` en un tag ligero); las partes vacías se omiten.
#[must_use]
pub fn tag_row_label(name: &str, annotated: Option<&str>, date: &str, remote: &str) -> String {
    let visible = [Some(name), annotated, Some(date)]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match remote.trim() {
        "" => visible,
        remote => format!("{visible}, {remote}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_270_tag_label_names_every_visible_part() {
        assert_eq!(
            tag_row_label(
                "v0.5.0",
                Some("anotado"),
                "2026-12-01",
                "Publicado en el remoto"
            ),
            "v0.5.0 anotado 2026-12-01, Publicado en el remoto"
        );
    }

    #[test]
    fn issue_270_lightweight_tag_omits_the_annotated_part() {
        assert_eq!(
            tag_row_label("v0.4.0", None, "2026-11-02", "Solo local"),
            "v0.4.0 2026-11-02, Solo local"
        );
    }

    /// WCAG 2.5.3 (axe `label-content-name-mismatch`): el texto visible de la fila, tal
    /// cual se lee, tiene que estar dentro del nombre accesible.
    #[test]
    fn issue_270_label_contains_the_visible_text_in_order() {
        let label = tag_row_label("v0.5.0", Some("anotado"), "2026-12-01", "Solo local");
        assert!(label.starts_with("v0.5.0 anotado 2026-12-01"));
    }

    #[test]
    fn issue_270_empty_parts_are_skipped() {
        assert_eq!(
            tag_row_label("v1", Some(" "), "", "Solo local"),
            "v1, Solo local"
        );
    }
}
