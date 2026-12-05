//! Value object de F-17.3: interpretación legible de `git fsck`.

/// Clase de hallazgo de fsck que la interfaz trata de forma distinta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsckFindingKind {
    /// Objeto inalcanzable pero válido (no es un error; se puede recuperar o limpiar).
    Dangling,
    /// Referencia u objeto roto/faltante.
    Broken,
}

/// Un objeto concreto señalado por `git fsck`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsckFinding {
    pub kind: FsckFindingKind,
    /// `commit`, `blob`, `tree`, `tag`… cuando git lo indica.
    pub object_type: Option<String>,
    /// Hash completo o la referencia que git haya podido leer.
    pub hash: String,
    /// Línea original para mostrar contexto (p. ej. `broken link from tree …`).
    pub message: Option<String>,
}

/// Resultado interpretado de `git fsck`; `ok()` solo se preocupa de lo que está roto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FsckReport {
    pub dangling: Vec<FsckFinding>,
    pub broken: Vec<FsckFinding>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

fn finding(
    kind: FsckFindingKind,
    rest: &str,
    line: &str,
    include_message: bool,
) -> Option<FsckFinding> {
    let mut parts = rest.split_whitespace();
    let object_type = parts.next()?.to_string();
    let hash = parts.next()?.to_string();
    Some(FsckFinding {
        kind,
        object_type: Some(object_type),
        hash,
        message: include_message.then(|| line.trim().to_string()),
    })
}

impl FsckReport {
    /// Interpreta stdout y stderr de `git fsck` sin depender de la versión de git.
    ///
    /// Las líneas de progreso (`Checking objects…`) y los totales se ignoran.
    pub fn parse(output: &str) -> Self {
        let mut report = Self::default();
        for raw in output.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("dangling ") {
                if let Some(f) = finding(FsckFindingKind::Dangling, rest, line, false) {
                    report.dangling.push(f);
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("unreachable ") {
                if let Some(f) = finding(FsckFindingKind::Dangling, rest, line, true) {
                    report.dangling.push(f);
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("missing ") {
                if let Some(f) = finding(FsckFindingKind::Broken, rest, line, true) {
                    report.broken.push(f);
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("broken link from ") {
                if let Some(f) = finding(FsckFindingKind::Broken, rest, line, true) {
                    report.broken.push(f);
                } else {
                    report.errors.push(line.to_string());
                }
                continue;
            }
            if line.starts_with("warning:")
                || line.starts_with("warning in ")
                || line.starts_with("notice:")
            {
                report.warnings.push(line.to_string());
                continue;
            }
            if line.starts_with("error:")
                || line.starts_with("error in ")
                || line.starts_with("fatal:")
            {
                report.errors.push(line.to_string());
            }
        }
        report
    }

    /// Solo cuenta lo que compromete la integridad; dangling y avisos no invalidan el repo.
    pub fn ok(&self) -> bool {
        self.broken.is_empty() && self.errors.is_empty()
    }

    /// Número total de hallazgos, para el resumen de la UI.
    pub fn findings(&self) -> usize {
        self.dangling.len() + self.broken.len() + self.warnings.len() + self.errors.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_17_3_un_repositorio_limpio_no_tiene_hallazgos() {
        let report = FsckReport::parse("");
        assert!(report.ok());
        assert_eq!(report.findings(), 0);
        assert_eq!(report, FsckReport::default());
    }

    #[test]
    fn f_17_3_interpreta_objetos_dangling_de_todos_los_tipos() {
        let output = "\
Checking object directories: 100% (256/256), done.
dangling commit 1234567890abcdef
dangling blob abcdef1234567890
dangling tree 0011223344556677
dangling tag 8899aabbccddeeff
";
        let report = FsckReport::parse(output);
        assert!(report.ok(), "dangling no rompe el repositorio");
        assert_eq!(report.dangling.len(), 4);
        assert_eq!(report.dangling[0].object_type.as_deref(), Some("commit"));
        assert_eq!(report.dangling[1].hash, "abcdef1234567890");
        assert_eq!(report.errors.len(), 0);
    }

    #[test]
    fn f_17_3_detecta_enlaces_rotos_y_objetos_faltantes() {
        let output = "\
broken link from    tree 1111111111111111
              to    blob 2222222222222222
missing blob 2222222222222222
";
        let report = FsckReport::parse(output);
        assert!(!report.ok());
        assert_eq!(report.broken.len(), 2);
        assert_eq!(report.broken[0].object_type.as_deref(), Some("tree"));
        assert_eq!(report.broken[1].object_type.as_deref(), Some("blob"));
        assert_eq!(report.broken[1].hash, "2222222222222222");
    }

    #[test]
    fn f_17_3_separa_avisos_de_errores_fatales() {
        let output = "\
warning in tree 1234: extraEntry
notice: HEAD points to an unborn branch
error: inflate: data stream error (incorrect header check)
fatal: loose object 9999 (stored in .git/objects/99/99) is corrupt
";
        let report = FsckReport::parse(output);
        assert!(!report.ok());
        assert_eq!(report.warnings.len(), 2);
        assert_eq!(report.errors.len(), 2);
        assert!(report.errors[0].contains("inflate"));
        assert!(report.errors[1].contains("is corrupt"));
    }

    #[test]
    fn f_17_3_ignora_lineas_de_ruido() {
        let report = FsckReport::parse(
            "Checking ref database: 100% (1/1), done.\nVerifying commits in commit graph: done.\n",
        );
        assert!(report.ok());
        assert_eq!(report.findings(), 0);
    }
}
