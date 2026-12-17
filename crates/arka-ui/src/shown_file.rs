//! A8 (#412): al refrescar el estado del repositorio (p. ej. al recuperar el foco) no se pierde la
//! selección de hunks ni las resoluciones de conflicto sin guardar del archivo abierto.
//!
//! El estado solo se vacía si cambia el archivo elegido o si, al recargarlo, su huella cambió.

/// Archivo cuyo diff o editor de conflictos se está mostrando.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownFile {
    pub path: String,
    /// Lado del diff (preparado o no). En el editor de conflictos siempre es `false`.
    pub staged: bool,
    /// Huella del contenido devuelta por la query (`FileDiffDto`/`ConflictFileDto`).
    pub fingerprint: String,
}

impl ShownFile {
    pub fn new(path: impl Into<String>, staged: bool, fingerprint: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            staged,
            fingerprint: fingerprint.into(),
        }
    }

    /// El archivo elegido es el que ya se muestra: se recarga sin vaciar su estado.
    pub fn is_target(shown: Option<&ShownFile>, path: &str, staged: bool) -> bool {
        shown.is_some_and(|s| s.path == path && s.staged == staged)
    }

    /// Tras recargar, el estado (selección o resoluciones) se conserva si nada ha cambiado.
    pub fn keeps_state(shown: Option<&ShownFile>, reloaded: &ShownFile) -> bool {
        shown == Some(reloaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_a8_mismo_archivo_se_recarga_sin_vaciar() {
        let shown = ShownFile::new("a.rs", false, "f1");
        assert!(ShownFile::is_target(Some(&shown), "a.rs", false));
        assert!(!ShownFile::is_target(Some(&shown), "a.rs", true));
        assert!(!ShownFile::is_target(Some(&shown), "b.rs", false));
        assert!(!ShownFile::is_target(None, "a.rs", false));
    }

    #[test]
    fn audit_a8_la_seleccion_se_conserva_solo_si_la_huella_no_cambia() {
        let shown = ShownFile::new("a.rs", false, "f1");
        assert!(ShownFile::keeps_state(
            Some(&shown),
            &ShownFile::new("a.rs", false, "f1")
        ));
        assert!(!ShownFile::keeps_state(
            Some(&shown),
            &ShownFile::new("a.rs", false, "f2")
        ));
        assert!(!ShownFile::keeps_state(
            Some(&shown),
            &ShownFile::new("b.rs", false, "f1")
        ));
        assert!(!ShownFile::keeps_state(
            None,
            &ShownFile::new("a.rs", false, "f1")
        ));
    }
}
