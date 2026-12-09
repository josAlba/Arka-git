//! F-36: lógica pura de los wizards de exportar e importar parches (tests nativos).

use arka_contract::{PatchApplyModeDto, PatchPreviewDto, PatchRangeDto, PatchSourceDto};

/// Qué se exporta desde el menú del Historial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportScope {
    /// Solo el commit elegido.
    Commit,
    /// Desde un commit o ref (excluido) hasta el commit elegido.
    Range,
    /// Los commits de una rama que no están en su base.
    Branch,
}

/// Rango del contrato a partir del formulario; `None` si falta un dato.
pub fn export_range(
    scope: ExportScope,
    commit: &str,
    from: &str,
    branch: &str,
    base: &str,
) -> Option<PatchRangeDto> {
    let filled = |s: &str| {
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_string())
    };
    match scope {
        ExportScope::Commit => Some(PatchRangeDto::Commit {
            rev: filled(commit)?,
        }),
        ExportScope::Range => Some(PatchRangeDto::Range {
            from: filled(from)?,
            to: filled(commit)?,
        }),
        ExportScope::Branch => Some(PatchRangeDto::Range {
            from: filled(base)?,
            to: filled(branch)?,
        }),
    }
}

fn short(rev: &str) -> String {
    let hex = rev.len() >= 12 && rev.chars().all(|c| c.is_ascii_hexdigit());
    if hex {
        rev[..7].to_string()
    } else {
        rev.to_string()
    }
}

/// Comando equivalente que se enseña en el wizard (`CommandPreview`).
pub fn export_command(range: Option<&PatchRangeDto>, single: bool, dir: &str) -> String {
    let revs = match range {
        Some(PatchRangeDto::Commit { rev }) => format!("-1 {}", short(rev)),
        Some(PatchRangeDto::Range { from, to }) => format!("{}..{}", short(from), short(to)),
        None => "…".into(),
    };
    let dir = if dir.trim().is_empty() {
        "<carpeta>"
    } else {
        dir.trim()
    };
    if single {
        format!("git format-patch --stdout {revs} > {dir}/…")
    } else {
        format!("git format-patch -o {dir} {revs}")
    }
}

/// Comando equivalente del import.
pub fn import_command(mode: PatchApplyModeDto, source: &PatchSourceDto) -> String {
    let input = match source {
        PatchSourceDto::Files { paths } if paths.len() == 1 => file_name(&paths[0]).to_string(),
        PatchSourceDto::Files { paths } => format!("<{} archivos>", paths.len()),
        PatchSourceDto::Text { .. } => "<portapapeles>".into(),
    };
    match mode {
        PatchApplyModeDto::Am => format!("git am --3way < {input}"),
        PatchApplyModeDto::Apply => format!("git apply < {input}"),
    }
}

/// Último segmento de una ruta Unix o Windows.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Modo propuesto: `git am` si el parche trae autor y asunto; si no, solo árbol de trabajo.
pub fn default_mode(preview: &PatchPreviewDto) -> PatchApplyModeDto {
    if preview.is_mailbox {
        PatchApplyModeDto::Am
    } else {
        PatchApplyModeDto::Apply
    }
}

/// Si el modo elegido se puede usar con este parche.
///
/// `git am` necesita cabeceras de correo; los conflictos se resuelven luego con el editor (F-07).
/// `git apply` es todo o nada: si la comprobación falla no se ofrece.
pub fn mode_available(preview: &PatchPreviewDto, mode: PatchApplyModeDto) -> bool {
    match mode {
        PatchApplyModeDto::Am => preview.is_mailbox,
        PatchApplyModeDto::Apply => preview.applies,
    }
}

/// Totales para el resumen: (archivos, líneas añadidas, líneas quitadas).
pub fn totals(preview: &PatchPreviewDto) -> (usize, u32, u32) {
    let add = preview.files.iter().map(|f| f.additions).sum();
    let del = preview.files.iter().map(|f| f.deletions).sum();
    (preview.files.len(), add, del)
}

/// La fuente tiene algo que previsualizar.
pub fn source_ready(source: &PatchSourceDto) -> bool {
    match source {
        PatchSourceDto::Files { paths } => !paths.is_empty(),
        PatchSourceDto::Text { content } => !content.trim().is_empty(),
    }
}

/// Añade rutas sin repetir (selecciones sucesivas del diálogo).
pub fn merge_paths(current: &mut Vec<String>, picked: Vec<String>) {
    for p in picked {
        if !current.contains(&p) {
            current.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::PatchFileDto;

    use super::*;

    fn preview(is_mailbox: bool, applies: bool) -> PatchPreviewDto {
        PatchPreviewDto {
            commits: vec![],
            files: vec![
                PatchFileDto {
                    path: "a".into(),
                    additions: 3,
                    deletions: 1,
                    binary: false,
                },
                PatchFileDto {
                    path: "b".into(),
                    additions: 2,
                    deletions: 0,
                    binary: true,
                },
            ],
            is_mailbox,
            applies,
            conflicting_files: vec![],
            check_message: None,
        }
    }

    #[test]
    fn f_36_el_formulario_de_exportar_da_el_rango() {
        assert_eq!(
            export_range(ExportScope::Commit, "abc", "", "", ""),
            Some(PatchRangeDto::Commit { rev: "abc".into() })
        );
        assert_eq!(
            export_range(ExportScope::Range, "abc", " v1.0 ", "", ""),
            Some(PatchRangeDto::Range {
                from: "v1.0".into(),
                to: "abc".into()
            })
        );
        assert_eq!(
            export_range(ExportScope::Branch, "abc", "", "feature/x", "main"),
            Some(PatchRangeDto::Range {
                from: "main".into(),
                to: "feature/x".into()
            })
        );
        assert_eq!(export_range(ExportScope::Range, "abc", " ", "", ""), None);
        assert_eq!(
            export_range(ExportScope::Branch, "abc", "", "", "main"),
            None
        );
    }

    #[test]
    fn f_36_el_comando_de_exportar_refleja_formato_y_rango() {
        let hash = "0123456789abcdef0123456789abcdef01234567";
        let commit = PatchRangeDto::Commit { rev: hash.into() };
        assert_eq!(
            export_command(Some(&commit), false, "/tmp/p"),
            "git format-patch -o /tmp/p -1 0123456"
        );
        let range = PatchRangeDto::Range {
            from: "main".into(),
            to: "feature/x".into(),
        };
        assert_eq!(
            export_command(Some(&range), true, ""),
            "git format-patch --stdout main..feature/x > <carpeta>/…"
        );
    }

    #[test]
    fn f_36_el_comando_de_importar_refleja_modo_y_origen() {
        let one = PatchSourceDto::Files {
            paths: vec!["/home/ana/0001-x.patch".into()],
        };
        assert_eq!(
            import_command(PatchApplyModeDto::Am, &one),
            "git am --3way < 0001-x.patch"
        );
        let two = PatchSourceDto::Files {
            paths: vec!["C:\\p\\a.patch".into(), "/b.patch".into()],
        };
        assert_eq!(
            import_command(PatchApplyModeDto::Apply, &two),
            "git apply < <2 archivos>"
        );
        let text = PatchSourceDto::Text {
            content: "diff".into(),
        };
        assert_eq!(
            import_command(PatchApplyModeDto::Apply, &text),
            "git apply < <portapapeles>"
        );
        assert_eq!(file_name("C:\\p\\a.patch"), "a.patch");
    }

    #[test]
    fn f_36_am_solo_con_cabeceras_y_apply_solo_si_aplica_limpio() {
        let mail_conflict = preview(true, false);
        assert_eq!(default_mode(&mail_conflict), PatchApplyModeDto::Am);
        assert!(mode_available(&mail_conflict, PatchApplyModeDto::Am));
        assert!(!mode_available(&mail_conflict, PatchApplyModeDto::Apply));
        let diff = preview(false, true);
        assert_eq!(default_mode(&diff), PatchApplyModeDto::Apply);
        assert!(!mode_available(&diff, PatchApplyModeDto::Am));
        assert!(mode_available(&diff, PatchApplyModeDto::Apply));
    }

    #[test]
    fn f_36_totales_y_fuente_lista() {
        assert_eq!(totals(&preview(true, true)), (2, 5, 1));
        assert!(!source_ready(&PatchSourceDto::Files { paths: vec![] }));
        assert!(!source_ready(&PatchSourceDto::Text {
            content: "  \n".into()
        }));
        assert!(source_ready(&PatchSourceDto::Text {
            content: "diff".into()
        }));
        let mut paths = vec!["/a.patch".to_string()];
        merge_paths(&mut paths, vec!["/a.patch".into(), "/b.patch".into()]);
        assert_eq!(paths, vec!["/a.patch", "/b.patch"]);
    }
}
