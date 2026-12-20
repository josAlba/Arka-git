//! F-36: exportar e importar parches (un handler por mensaje).

use std::path::Path;
use std::sync::Arc;

use arka_contract::{
    OperationOutcomeDto, PatchApplyModeDto, PatchCommitDto, PatchExportDto, PatchPreviewDto,
    PatchSourceDto, VcApplyPatch, VcExportPatches, VcPatchExportPreview, VcPreviewPatch,
};
use async_trait::async_trait;

use super::ports::PatchFileGateway;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    PATCH_MAX_BYTES, parse_apply_check, parse_export_log, patch_file_name, patch_range_args,
    read_patch, validate_out_dir, validate_patch_path,
};

/// Texto completo del parche: archivos validados y concatenados, o el texto pegado.
async fn load_patch(git: &dyn PatchFileGateway, source: &PatchSourceDto) -> AppResult<String> {
    match source {
        PatchSourceDto::Text { content } => Ok(content.clone()),
        PatchSourceDto::Files { paths } => {
            if paths.is_empty() {
                return fail("patch.no-files", "Elige al menos un archivo de parche.");
            }
            let mut text = String::new();
            for path in paths {
                let path = validate_patch_path(path)?;
                let content = git.read_file(path).await?;
                text.push_str(&content);
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                if text.len() > PATCH_MAX_BYTES {
                    return fail(
                        "patch.too-large",
                        "El parche supera los 20 MiB; aplícalo desde la terminal.",
                    );
                }
            }
            Ok(text)
        }
    }
}

/// F-36.1: commits que se exportarían.
pub struct PatchExportPreviewQueryHandler {
    git: Arc<dyn PatchFileGateway>,
}

impl PatchExportPreviewQueryHandler {
    pub fn new(git: Arc<dyn PatchFileGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<VcPatchExportPreview> for PatchExportPreviewQueryHandler {
    async fn handle(&self, p: VcPatchExportPreview, _ctx: &Ctx) -> AppResult<Vec<PatchCommitDto>> {
        let revs = patch_range_args(&p.range)?;
        Ok(parse_export_log(
            &self.git.export_log(&p.repo, &revs).await?,
        ))
    }
}

/// F-36.1: `git format-patch` a un `.patch` único o a una serie numerada.
pub struct ExportPatchesHandler {
    git: Arc<dyn PatchFileGateway>,
}

impl ExportPatchesHandler {
    pub fn new(git: Arc<dyn PatchFileGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<VcExportPatches> for ExportPatchesHandler {
    async fn handle(&self, p: VcExportPatches, _ctx: &Ctx) -> AppResult<PatchExportDto> {
        let revs = patch_range_args(&p.range)?;
        let dir = validate_out_dir(&p.out_dir)?;
        let commits = parse_export_log(&self.git.export_log(&p.repo, &revs).await?);
        let Some(first) = commits.first() else {
            return fail("patch.empty-range", "No hay commits que exportar.");
        };
        let files = if p.single_file {
            let name = patch_file_name(p.file_name.as_deref(), &first.subject)?;
            let path = Path::new(dir).join(name).to_string_lossy().into_owned();
            self.git.export_single(&p.repo, &revs, &path).await?;
            vec![path]
        } else {
            self.git.export_series(&p.repo, &revs, dir).await?
        };
        Ok(PatchExportDto {
            files,
            commits: commits.len() as u32,
        })
    }
}

/// F-36.2: lee un parche y lo comprueba con `git apply --check` sin tocar el repositorio.
pub struct PreviewPatchQueryHandler {
    git: Arc<dyn PatchFileGateway>,
}

impl PreviewPatchQueryHandler {
    pub fn new(git: Arc<dyn PatchFileGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<VcPreviewPatch> for PreviewPatchQueryHandler {
    async fn handle(&self, p: VcPreviewPatch, _ctx: &Ctx) -> AppResult<PatchPreviewDto> {
        let text = load_patch(self.git.as_ref(), &p.source).await?;
        let parsed = read_patch(&text)?;
        let check = self.git.check(&p.repo, &text).await?;
        let check_message = check.map(|m| m.trim().to_string());
        Ok(PatchPreviewDto {
            commits: parsed.commits,
            files: parsed.files,
            is_mailbox: parsed.is_mailbox,
            applies: check_message.is_none(),
            conflicting_files: check_message
                .as_deref()
                .map(parse_apply_check)
                .unwrap_or_default(),
            check_message,
        })
    }
}

/// F-36.3: aplica con `git am --3way` (conserva el autor) o `git apply` (solo árbol de trabajo).
pub struct ApplyPatchHandler {
    git: Arc<dyn PatchFileGateway>,
}

impl ApplyPatchHandler {
    pub fn new(git: Arc<dyn PatchFileGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<VcApplyPatch> for ApplyPatchHandler {
    async fn handle(&self, p: VcApplyPatch, _ctx: &Ctx) -> AppResult<OperationOutcomeDto> {
        let text = load_patch(self.git.as_ref(), &p.source).await?;
        let parsed = read_patch(&text)?;
        match p.mode {
            PatchApplyModeDto::Am => {
                if !parsed.is_mailbox {
                    return fail(
                        "patch.not-a-mailbox",
                        "Este parche no tiene autor ni asunto: aplícalo solo al árbol de trabajo.",
                    );
                }
                let out = self.git.am(&p.repo, &text).await?;
                Ok(OperationOutcomeDto {
                    operation: out.operation,
                    in_progress: out.in_progress,
                    conflicted_files: out.conflicted_files,
                    message: out.message,
                    branch_results: Vec::new(),
                })
            }
            PatchApplyModeDto::Apply => {
                self.git.apply(&p.repo, &text).await?;
                Ok(OperationOutcomeDto {
                    operation: None,
                    in_progress: false,
                    conflicted_files: Vec::new(),
                    message: format!(
                        "Parche aplicado al árbol de trabajo ({} archivo(s)).",
                        parsed.files.len()
                    ),
                    branch_results: Vec::new(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arka_contract::*;

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakePatches;
    use crate::version_control::application::ports::OperationOutcome;

    const MAIL: &str = "From 1111111111111111111111111111111111111111 Mon Sep 17 00:00:00 2001\nFrom: Ana <ana@x.com>\nDate: Tue, 1 Dec 2026 10:00:00 +0100\nSubject: [PATCH] feat: x\n\n---\ndiff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a\n+b\n";
    const DIFF: &str =
        "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a\n+b\n";

    fn log() -> String {
        "\x1eaaaa\x1fAna\x1fana@x\x1f2026-12-01T10:00:00+01:00\x1ffeat: Exportar parches\n\n1\t0\ta.txt\n".into()
    }

    fn export(single: bool, name: Option<&str>) -> VcExportPatches {
        VcExportPatches {
            repo: "/r".into(),
            range: PatchRangeDto::Commit { rev: "aaaa".into() },
            out_dir: "/tmp/out".into(),
            single_file: single,
            file_name: name.map(str::to_string),
        }
    }

    #[test]
    fn f_36_la_vista_previa_de_exportacion_lista_los_commits() {
        let git = Arc::new(FakePatches {
            log: log(),
            ..Default::default()
        });
        let commits = run(
            &PatchExportPreviewQueryHandler::new(git.clone()),
            VcPatchExportPreview {
                repo: "/r".into(),
                range: PatchRangeDto::Range {
                    from: "main".into(),
                    to: "feature/x".into(),
                },
            },
        )
        .unwrap();
        assert_eq!(commits[0].subject, "feat: Exportar parches");
        assert_eq!(git.calls()[0], "log:--max-count=500 main..feature/x");
    }

    #[test]
    fn f_36_exporta_un_parche_unico_con_nombre_deducido() {
        let git = Arc::new(FakePatches {
            log: log(),
            ..Default::default()
        });
        let out = run(&ExportPatchesHandler::new(git.clone()), export(true, None)).unwrap();
        let expected = Path::new("/tmp/out")
            .join("feat-exportar-parches.patch")
            .to_string_lossy()
            .into_owned();
        assert_eq!(out.files, vec![expected.clone()]);
        assert_eq!(out.commits, 1);
        assert_eq!(git.calls()[1], format!("single:-1 aaaa:{expected}"));
    }

    #[test]
    fn f_36_exporta_una_serie_numerada() {
        let git = Arc::new(FakePatches {
            log: log(),
            ..Default::default()
        });
        let out = run(
            &ExportPatchesHandler::new(git.clone()),
            export(false, Some("ignorado")),
        )
        .unwrap();
        assert_eq!(out.files, vec!["/tmp/out/0001-x.patch"]);
        assert_eq!(git.calls()[1], "series:-1 aaaa:/tmp/out");
    }

    #[test]
    fn f_36_no_exporta_rangos_vacios_ni_a_carpetas_relativas() {
        let git = Arc::new(FakePatches::default());
        let err = run(&ExportPatchesHandler::new(git.clone()), export(true, None)).unwrap_err();
        assert_eq!(err.code, "patch.empty-range");
        let mut bad = export(true, None);
        bad.out_dir = "relativa".into();
        let err = run(&ExportPatchesHandler::new(git.clone()), bad).unwrap_err();
        assert_eq!(err.code, "patch.invalid-dir");
        let mut bad = export(true, Some("../fuera"));
        bad.out_dir = "/tmp/out".into();
        let git = Arc::new(FakePatches {
            log: log(),
            ..Default::default()
        });
        let err = run(&ExportPatchesHandler::new(git.clone()), bad).unwrap_err();
        assert_eq!(err.code, "patch.invalid-name");
        assert!(!git.calls().iter().any(|c| c.starts_with("single")));
    }

    #[test]
    fn f_36_previsualiza_archivos_y_conflictos_sin_aplicar() {
        let git = Arc::new(FakePatches {
            files: HashMap::from([
                ("/p/0001.patch".to_string(), MAIL.to_string()),
                ("/p/0002.patch".to_string(), MAIL.trim_end().to_string()),
            ]),
            check: Some(
                "error: patch failed: a.txt:1\nerror: a.txt: patch does not apply\n".into(),
            ),
            ..Default::default()
        });
        let dto = run(
            &PreviewPatchQueryHandler::new(git.clone()),
            VcPreviewPatch {
                repo: "/r".into(),
                source: PatchSourceDto::Files {
                    paths: vec!["/p/0001.patch".into(), "/p/0002.patch".into()],
                },
            },
        )
        .unwrap();
        assert!(dto.is_mailbox);
        assert_eq!(dto.commits.len(), 2);
        assert_eq!(dto.commits[0].author_name, "Ana");
        assert!(!dto.applies);
        assert_eq!(dto.conflicting_files, vec!["a.txt"]);
        assert!(dto.check_message.unwrap().contains("patch failed"));
        assert!(!git.calls().iter().any(|c| c == "am" || c == "apply"));
    }

    #[test]
    fn f_36_el_portapapeles_se_valida_antes_de_aplicar() {
        let git = Arc::new(FakePatches::default());
        let preview = |content: &str| {
            run(
                &PreviewPatchQueryHandler::new(git.clone()),
                VcPreviewPatch {
                    repo: "/r".into(),
                    source: PatchSourceDto::Text {
                        content: content.into(),
                    },
                },
            )
        };
        assert_eq!(preview("hola").unwrap_err().code, "patch.not-a-patch");
        let ok = preview(DIFF).unwrap();
        assert!(ok.applies && !ok.is_mailbox);
        assert!(ok.conflicting_files.is_empty());
    }

    #[test]
    fn f_36_rechaza_archivos_que_no_son_parches() {
        let git = Arc::new(FakePatches::default());
        for paths in [vec![], vec!["/etc/passwd".to_string()]] {
            let err = run(
                &PreviewPatchQueryHandler::new(git.clone()),
                VcPreviewPatch {
                    repo: "/r".into(),
                    source: PatchSourceDto::Files { paths },
                },
            )
            .unwrap_err();
            assert!(
                ["patch.no-files", "patch.invalid-file"].contains(&err.code.as_str()),
                "{}",
                err.code
            );
        }
        assert!(git.calls().is_empty());
    }

    fn apply(content: &str, mode: PatchApplyModeDto) -> VcApplyPatch {
        VcApplyPatch {
            repo: "/r".into(),
            source: PatchSourceDto::Text {
                content: content.into(),
            },
            mode,
        }
    }

    #[test]
    fn f_36_am_devuelve_el_estado_en_curso_si_hay_conflictos() {
        let git = Arc::new(FakePatches {
            am: OperationOutcome {
                operation: Some(RepoOperation::Am),
                in_progress: true,
                conflicted_files: vec!["a.txt".into()],
                message: "Conflicto".into(),
            },
            ..Default::default()
        });
        let out = run(
            &ApplyPatchHandler::new(git.clone()),
            apply(MAIL, PatchApplyModeDto::Am),
        )
        .unwrap();
        assert!(out.in_progress);
        assert_eq!(out.operation, Some(RepoOperation::Am));
        assert_eq!(out.conflicted_files, vec!["a.txt"]);
    }

    #[test]
    fn f_36_un_diff_sin_cabeceras_solo_se_aplica_al_arbol_de_trabajo() {
        let git = Arc::new(FakePatches::default());
        let err = run(
            &ApplyPatchHandler::new(git.clone()),
            apply(DIFF, PatchApplyModeDto::Am),
        )
        .unwrap_err();
        assert_eq!(err.code, "patch.not-a-mailbox");
        let out = run(
            &ApplyPatchHandler::new(git.clone()),
            apply(DIFF, PatchApplyModeDto::Apply),
        )
        .unwrap();
        assert!(!out.in_progress);
        assert_eq!(git.calls(), vec!["apply"]);
    }
}
