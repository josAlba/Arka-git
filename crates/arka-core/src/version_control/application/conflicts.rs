//! Casos de uso de conflictos (F-07): consulta de bloques, guardado y «marcar resuelto».

use std::sync::Arc;

use arka_contract::{
    ConflictBlockDto, ConflictChoiceDto, ConflictChoiceKindDto, ConflictFileDto,
    ConflictSegmentDto, ConflictSegmentKindDto, ConflictSessionDto, ConflictSessionFileDto,
    MarkConflictResolved, OperationStepDto, SaveConflictResolution, VcConflictFile,
    VcConflictResultDiff, VcConflictSession,
};
use async_trait::async_trait;

use super::handlers::safe_diff_path;
use super::ports::{ConflictGateway, IntegrationGateway};
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    BlockResolution, ConflictChoice, ConflictFile, ConflictMarkerKind, can_skip, diff_fingerprint,
    sides_swapped,
};

impl ConflictFile {
    /// Proyecta el archivo de dominio al DTO que consume la UI.
    pub fn to_dto(&self, path: &str, raw: &str) -> ConflictFileDto {
        let blocks = self
            .blocks()
            .into_iter()
            .map(|b| ConflictBlockDto {
                index: b.index() as u32,
                start_line: b.start_line(),
                end_line: b.end_line(),
                ours: b.ours().to_string(),
                theirs: b.theirs().to_string(),
                base: b.base().map(str::to_string),
                ours_label: b.ours_label().to_string(),
                theirs_label: b.theirs_label().to_string(),
                base_label: b.base_label().map(str::to_string),
                raw: b.raw().to_string(),
            })
            .collect();
        let segments = self
            .segments()
            .iter()
            .map(|s| match s {
                crate::version_control::domain::ConflictSegment::Text(text) => ConflictSegmentDto {
                    kind: ConflictSegmentKindDto::Text,
                    text: Some(text.clone()),
                    block: None,
                },
                crate::version_control::domain::ConflictSegment::Block(block) => {
                    ConflictSegmentDto {
                        kind: ConflictSegmentKindDto::Conflict,
                        text: None,
                        block: Some(block.index() as u32),
                    }
                }
            })
            .collect();
        ConflictFileDto {
            path: path.to_string(),
            diff3: self.is_diff3(),
            has_markers: self.has_markers(),
            fingerprint: diff_fingerprint(raw),
            blocks,
            segments,
        }
    }
}

fn marker_name(kind: ConflictMarkerKind) -> &'static str {
    match kind {
        ConflictMarkerKind::Ours => "<<<<<<<",
        ConflictMarkerKind::Base => "|||||||",
        ConflictMarkerKind::Separator => "=======",
        ConflictMarkerKind::Theirs => ">>>>>>>",
    }
}

fn markers_message(markers: &[ConflictMarkerKind]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for marker in markers {
        let name = marker_name(*marker);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    format!(
        "El archivo aún contiene marcadores de conflicto ({}). Resuelve todos los bloques antes de marcarlo.",
        names.join(", ")
    )
}

fn domain_choice(choice: &ConflictChoiceDto, block: u32) -> AppResult<ConflictChoice> {
    Ok(match choice.kind {
        ConflictChoiceKindDto::Ours => ConflictChoice::Ours,
        ConflictChoiceKindDto::Theirs => ConflictChoice::Theirs,
        ConflictChoiceKindDto::BothOursFirst => ConflictChoice::BothOursFirst,
        ConflictChoiceKindDto::BothTheirsFirst => ConflictChoice::BothTheirsFirst,
        ConflictChoiceKindDto::Custom => match choice.content.clone() {
            Some(text) if !text.is_empty() => ConflictChoice::Custom(text),
            Some(_) => ConflictChoice::Custom(String::new()),
            None => {
                return fail(
                    "conflict.invalid-choice",
                    format!("Falta el texto personalizado del bloque {block}"),
                );
            }
        },
    })
}

/// F-07.2/F-07.3: bloques del archivo y su contenido de contexto.
pub struct ConflictFileQueryHandler {
    conflicts: Arc<dyn ConflictGateway>,
}

impl ConflictFileQueryHandler {
    pub fn new(conflicts: Arc<dyn ConflictGateway>) -> Self {
        Self { conflicts }
    }
}

#[async_trait]
impl Handler<VcConflictFile> for ConflictFileQueryHandler {
    async fn handle(&self, p: VcConflictFile, _ctx: &Ctx) -> AppResult<ConflictFileDto> {
        safe_diff_path(&p.path)?;
        let raw = self.conflicts.read(&p.repo, &p.path).await?;
        Ok(ConflictFile::parse(&raw).to_dto(&p.path, &raw))
    }
}

/// F-07.2/F-07.3: guarda el resultado; nunca se escribe desde la UI sin pasar por aquí.
pub struct SaveConflictResolutionHandler {
    conflicts: Arc<dyn ConflictGateway>,
}

impl SaveConflictResolutionHandler {
    pub fn new(conflicts: Arc<dyn ConflictGateway>) -> Self {
        Self { conflicts }
    }
}

#[async_trait]
impl Handler<SaveConflictResolution> for SaveConflictResolutionHandler {
    async fn handle(&self, p: SaveConflictResolution, _ctx: &Ctx) -> AppResult<()> {
        safe_diff_path(&p.path)?;
        if p.full_content.is_some() && !p.resolutions.is_empty() {
            return fail(
                "conflict.invalid-save",
                "Envía bloques resueltos o un contenido completo, no ambos.",
            );
        }
        if p.full_content.is_none() && p.resolutions.is_empty() {
            return fail(
                "conflict.empty-save",
                "No hay ninguna resolución que guardar.",
            );
        }
        let raw = self.conflicts.read(&p.repo, &p.path).await?;
        if diff_fingerprint(&raw) != p.fingerprint {
            return fail(
                "conflict.changed",
                "El archivo ha cambiado desde que se cargó. Recárgalo antes de guardar.",
            );
        }
        let content = match p.full_content {
            Some(content) => {
                let parsed = ConflictFile::parse(&content);
                if parsed.has_markers() {
                    return fail(
                        "conflict.markers",
                        markers_message(&parsed.remaining_markers()),
                    );
                }
                content
            }
            None => {
                let parsed = ConflictFile::parse(&raw);
                let mut resolutions = Vec::with_capacity(p.resolutions.len());
                for resolution in &p.resolutions {
                    let index = resolution.block as usize;
                    let Some(block) = parsed.block(index) else {
                        return fail(
                            "conflict.unknown-block",
                            format!("El bloque {} no existe en el archivo.", resolution.block),
                        );
                    };
                    if resolutions
                        .iter()
                        .any(|r: &BlockResolution| r.index == index)
                    {
                        return fail(
                            "conflict.duplicate-block",
                            format!("El bloque {} aparece más de una vez.", resolution.block),
                        );
                    }
                    resolutions.push(BlockResolution::new(
                        index,
                        domain_choice(&resolution.choice, resolution.block)?,
                    ));
                    debug_assert!(block.index() == index);
                }
                parsed.render(&resolutions)
            }
        };
        self.conflicts.write(&p.repo, &p.path, &content).await
    }
}

/// F-07.5: `git add` solo si ya no queda ningún marcador.
pub struct MarkConflictResolvedHandler {
    conflicts: Arc<dyn ConflictGateway>,
}

impl MarkConflictResolvedHandler {
    pub fn new(conflicts: Arc<dyn ConflictGateway>) -> Self {
        Self { conflicts }
    }
}

#[async_trait]
impl Handler<MarkConflictResolved> for MarkConflictResolvedHandler {
    async fn handle(&self, p: MarkConflictResolved, _ctx: &Ctx) -> AppResult<()> {
        safe_diff_path(&p.path)?;
        let raw = self.conflicts.read(&p.repo, &p.path).await?;
        let parsed = ConflictFile::parse(&raw);
        let markers = parsed.remaining_markers();
        if !markers.is_empty() {
            return fail("conflict.markers", markers_message(&markers));
        }
        self.conflicts.stage(&p.repo, &p.path).await
    }
}

/// F-07.6: resumen del Conflict Wizard (operación, lados, paso y archivos pendientes).
pub struct ConflictSessionQueryHandler {
    integration: Arc<dyn IntegrationGateway>,
    conflicts: Arc<dyn ConflictGateway>,
}

impl ConflictSessionQueryHandler {
    pub fn new(
        integration: Arc<dyn IntegrationGateway>,
        conflicts: Arc<dyn ConflictGateway>,
    ) -> Self {
        Self {
            integration,
            conflicts,
        }
    }
}

#[async_trait]
impl Handler<VcConflictSession> for ConflictSessionQueryHandler {
    async fn handle(&self, p: VcConflictSession, _ctx: &Ctx) -> AppResult<ConflictSessionDto> {
        let context = self.integration.operation_context(&p.repo).await?;
        let mut files = Vec::with_capacity(context.conflicted_files.len());
        for path in &context.conflicted_files {
            // Un conflicto de borrado no deja archivo: se lista sin bloques y sin bloquear.
            let (blocks, has_markers) = match self.conflicts.read(&p.repo, path).await {
                Ok(raw) => {
                    let parsed = ConflictFile::parse(&raw);
                    (parsed.block_count() as u32, parsed.has_markers())
                }
                Err(_) => (0, false),
            };
            files.push(ConflictSessionFileDto {
                path: path.clone(),
                blocks,
                has_markers,
            });
        }
        Ok(ConflictSessionDto {
            operation: context.operation,
            branch: context.branch,
            ours: context.ours,
            theirs: context.theirs,
            commit_summary: context.commit_summary,
            step: context.step.map(|s| OperationStepDto {
                current: s.current(),
                total: s.total(),
            }),
            sides_swapped: sides_swapped(context.operation),
            can_skip: can_skip(context.operation),
            files,
        })
    }
}

/// F-07.6: diff de `HEAD` al resultado para revisarlo antes de marcarlo resuelto.
pub struct ConflictResultDiffQueryHandler {
    conflicts: Arc<dyn ConflictGateway>,
}

impl ConflictResultDiffQueryHandler {
    pub fn new(conflicts: Arc<dyn ConflictGateway>) -> Self {
        Self { conflicts }
    }
}

#[async_trait]
impl Handler<VcConflictResultDiff> for ConflictResultDiffQueryHandler {
    async fn handle(&self, p: VcConflictResultDiff, _ctx: &Ctx) -> AppResult<String> {
        safe_diff_path(&p.path)?;
        self.conflicts.result_diff(&p.repo, &p.path).await
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::ConflictBlockResolutionDto;
    use futures::executor::block_on;

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeConflicts;

    const CONFLICT: &str = "a\n<<<<<<< HEAD\nuno\n=======\ndos\n>>>>>>> feature\nb\n";

    fn handler() -> (Arc<FakeConflicts>, ConflictFileQueryHandler) {
        let fake = Arc::new(FakeConflicts::default());
        *fake.files.lock().unwrap() = [("a.txt".to_string(), CONFLICT.to_string())].into();
        (fake.clone(), ConflictFileQueryHandler::new(fake))
    }

    fn choice(kind: ConflictChoiceKindDto) -> ConflictChoiceDto {
        ConflictChoiceDto {
            kind,
            content: None,
        }
    }

    #[test]
    fn f_07_2_la_query_proyecta_bloques_segmentos_y_huella() {
        let (_, h) = handler();
        let dto = run(
            &h,
            VcConflictFile {
                repo: "/r".into(),
                path: "a.txt".into(),
            },
        )
        .unwrap();
        assert_eq!(dto.fingerprint, diff_fingerprint(CONFLICT));
        assert!(dto.has_markers && !dto.diff3);
        assert_eq!(dto.blocks.len(), 1);
        assert_eq!(dto.blocks[0].ours, "uno\n");
        assert_eq!(dto.blocks[0].theirs, "dos\n");
        assert_eq!(dto.segments.len(), 3);
        assert_eq!(dto.segments[1].kind, ConflictSegmentKindDto::Conflict);
        assert_eq!(dto.segments[1].block, Some(0));
    }

    #[test]
    fn f_07_2_guardar_resuelve_solo_los_bloques_enviados() {
        let (fake, _) = handler();
        let save = SaveConflictResolutionHandler::new(fake.clone());
        run(
            &save,
            SaveConflictResolution {
                repo: "/r".into(),
                path: "a.txt".into(),
                fingerprint: diff_fingerprint(CONFLICT),
                resolutions: vec![ConflictBlockResolutionDto {
                    block: 0,
                    choice: choice(ConflictChoiceKindDto::Ours),
                }],
                full_content: None,
            },
        )
        .unwrap();
        assert_eq!(
            *fake.files.lock().unwrap().get("a.txt").unwrap(),
            "a\nuno\nb\n"
        );
    }

    #[test]
    fn f_07_2_ambos_y_personalizado_se_resuelven_en_el_backend() {
        let raw = "x\n<<<<<<< HEAD\n1\n=======\n2\n>>>>>>> t\ny\n";
        let fake = Arc::new(FakeConflicts::default());
        *fake.files.lock().unwrap() = [("a".to_string(), raw.to_string())].into();
        let save = SaveConflictResolutionHandler::new(fake.clone());
        let text = "personal\n".to_string();
        run(
            &save,
            SaveConflictResolution {
                repo: "/r".into(),
                path: "a".into(),
                fingerprint: diff_fingerprint(raw),
                resolutions: vec![ConflictBlockResolutionDto {
                    block: 0,
                    choice: ConflictChoiceDto {
                        kind: ConflictChoiceKindDto::Custom,
                        content: Some(text),
                    },
                }],
                full_content: None,
            },
        )
        .unwrap();
        assert_eq!(
            *fake.files.lock().unwrap().get("a").unwrap(),
            "x\npersonal\ny\n"
        );
    }

    #[test]
    fn f_07_2_no_guarda_un_archivo_obsoleto_ni_bloques_inexistentes() {
        let (fake, _) = handler();
        let save = SaveConflictResolutionHandler::new(fake.clone());
        let stale = SaveConflictResolution {
            repo: "/r".into(),
            path: "a.txt".into(),
            fingerprint: "0000000000000000".into(),
            resolutions: vec![ConflictBlockResolutionDto {
                block: 0,
                choice: choice(ConflictChoiceKindDto::Ours),
            }],
            full_content: None,
        };
        assert_eq!(run(&save, stale).unwrap_err().code, "conflict.changed");
        let bad = SaveConflictResolution {
            repo: "/r".into(),
            path: "a.txt".into(),
            fingerprint: diff_fingerprint(CONFLICT),
            resolutions: vec![ConflictBlockResolutionDto {
                block: 9,
                choice: choice(ConflictChoiceKindDto::Ours),
            }],
            full_content: None,
        };
        assert_eq!(run(&save, bad).unwrap_err().code, "conflict.unknown-block");
        assert_eq!(*fake.files.lock().unwrap().get("a.txt").unwrap(), CONFLICT);
    }

    #[test]
    fn f_07_2_rechaza_guardados_vacios_mezclados_y_texto_ausente() {
        let (fake, _) = handler();
        let save = SaveConflictResolutionHandler::new(fake);
        let base = SaveConflictResolution {
            repo: "/r".into(),
            path: "a.txt".into(),
            fingerprint: diff_fingerprint(CONFLICT),
            resolutions: vec![],
            full_content: None,
        };
        assert_eq!(
            run(&save, base.clone()).unwrap_err().code,
            "conflict.empty-save"
        );
        let mixed = SaveConflictResolution {
            resolutions: vec![ConflictBlockResolutionDto {
                block: 0,
                choice: choice(ConflictChoiceKindDto::Theirs),
            }],
            full_content: Some("x".into()),
            ..base.clone()
        };
        assert_eq!(run(&save, mixed).unwrap_err().code, "conflict.invalid-save");
        let no_text = SaveConflictResolution {
            resolutions: vec![ConflictBlockResolutionDto {
                block: 0,
                choice: ConflictChoiceDto {
                    kind: ConflictChoiceKindDto::Custom,
                    content: None,
                },
            }],
            ..base
        };
        assert_eq!(
            run(&save, no_text).unwrap_err().code,
            "conflict.invalid-choice"
        );
    }

    #[test]
    fn f_07_3_el_contenido_completo_de_ia_se_valida_antes_de_escribir() {
        let (fake, _) = handler();
        let save = SaveConflictResolutionHandler::new(fake.clone());
        let final_text = "a\nresuelto\nb\n".to_string();
        run(
            &save,
            SaveConflictResolution {
                repo: "/r".into(),
                path: "a.txt".into(),
                fingerprint: diff_fingerprint(CONFLICT),
                resolutions: vec![],
                full_content: Some(final_text.clone()),
            },
        )
        .unwrap();
        assert_eq!(
            *fake.files.lock().unwrap().get("a.txt").unwrap(),
            final_text
        );
        let (fake, _) = handler();
        let save = SaveConflictResolutionHandler::new(fake);
        let e = run(
            &save,
            SaveConflictResolution {
                repo: "/r".into(),
                path: "a.txt".into(),
                fingerprint: diff_fingerprint(CONFLICT),
                resolutions: vec![],
                full_content: Some(CONFLICT.into()),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "conflict.markers");
    }

    #[test]
    fn f_07_5_marcar_resuelto_se_niega_si_quedan_marcadores() {
        let (fake, _) = handler();
        let h = MarkConflictResolvedHandler::new(fake.clone());
        let e = block_on(h.handle(
            MarkConflictResolved {
                repo: "/r".into(),
                path: "a.txt".into(),
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "conflict.markers");
        assert!(e.message.contains("<<<<<<<"));
        assert!(fake.staged.lock().unwrap().is_empty());

        *fake.files.lock().unwrap() =
            [("a.txt".to_string(), "a\nresuelto\nb\n".to_string())].into();
        run(
            &h,
            MarkConflictResolved {
                repo: "/r".into(),
                path: "a.txt".into(),
            },
        )
        .unwrap();
        assert_eq!(*fake.staged.lock().unwrap(), ["a.txt"]);
    }

    #[test]
    fn f_07_rechaza_rutas_peligrosas() {
        let (_, h) = handler();
        let e = run(
            &h,
            VcConflictFile {
                repo: "/r".into(),
                path: "../fuera".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "vc.path-outside-repo");
    }

    // ─────────────── F-07.6 Conflict Wizard ───────────────

    use crate::version_control::application::fakes::FakeIntegration;
    use crate::version_control::application::ports::OperationContext;
    use crate::version_control::domain::OperationStep;
    use arka_contract::{RepoOperation, VcConflictResultDiff, VcConflictSession};

    fn session(
        context: OperationContext,
        files: &[(&str, &str)],
    ) -> AppResult<arka_contract::ConflictSessionDto> {
        let conflicts = Arc::new(FakeConflicts::default());
        *conflicts.files.lock().unwrap() = files
            .iter()
            .map(|(p, c)| (p.to_string(), c.to_string()))
            .collect();
        let integration = Arc::new(FakeIntegration::default());
        *integration.context.lock().unwrap() = context;
        run(
            &ConflictSessionQueryHandler::new(integration, conflicts),
            VcConflictSession { repo: "/r".into() },
        )
    }

    #[test]
    fn f_07_6_el_resumen_de_un_merge_cuenta_archivos_y_bloques() {
        let two =
            "<<<<<<< HEAD\n1\n=======\n2\n>>>>>>> f\nx\n<<<<<<< HEAD\n3\n=======\n4\n>>>>>>> f\n";
        let dto = session(
            OperationContext {
                operation: Some(RepoOperation::Merge),
                branch: Some("main".into()),
                ours: Some("main".into()),
                theirs: Some("feature".into()),
                conflicted_files: vec!["a.txt".into(), "b.txt".into()],
                ..Default::default()
            },
            &[("a.txt", CONFLICT), ("b.txt", two)],
        )
        .unwrap();
        assert_eq!(dto.operation, Some(RepoOperation::Merge));
        assert_eq!(dto.ours.as_deref(), Some("main"));
        assert_eq!(dto.theirs.as_deref(), Some("feature"));
        assert!(!dto.sides_swapped && !dto.can_skip);
        assert_eq!(dto.step, None);
        let files: Vec<(&str, u32, bool)> = dto
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.blocks, f.has_markers))
            .collect();
        assert_eq!(files, [("a.txt", 1, true), ("b.txt", 2, true)]);
    }

    #[test]
    fn f_07_6_un_rebase_indica_el_commit_y_que_los_lados_se_invierten() {
        let dto = session(
            OperationContext {
                operation: Some(RepoOperation::Rebase),
                branch: Some("feature".into()),
                commit_summary: Some("feat: tercero".into()),
                step: OperationStep::new(3, 7),
                conflicted_files: vec!["a.txt".into()],
                ..Default::default()
            },
            &[("a.txt", CONFLICT)],
        )
        .unwrap();
        let step = dto.step.unwrap();
        assert_eq!((step.current, step.total), (3, 7));
        assert!(dto.sides_swapped && dto.can_skip);
        assert_eq!(dto.branch.as_deref(), Some("feature"));
        assert_eq!(dto.commit_summary.as_deref(), Some("feat: tercero"));
    }

    #[test]
    fn f_07_6_un_archivo_ya_editado_sin_marcadores_queda_listo_para_marcar() {
        let dto = session(
            OperationContext {
                operation: Some(RepoOperation::Merge),
                conflicted_files: vec!["a.txt".into(), "borrado.txt".into()],
                ..Default::default()
            },
            &[("a.txt", "a\nresuelto\n")],
        )
        .unwrap();
        assert_eq!(dto.files[0].blocks, 0);
        assert!(!dto.files[0].has_markers);
        // Un conflicto de borrado no tiene archivo que leer: no bloquea el resumen.
        assert_eq!(dto.files[1].path, "borrado.txt");
        assert!(!dto.files[1].has_markers);
    }

    #[test]
    fn f_07_6_sin_operacion_tambien_se_guian_los_conflictos_de_un_stash_pop() {
        let dto = session(
            OperationContext {
                conflicted_files: vec!["a.txt".into()],
                ..Default::default()
            },
            &[("a.txt", CONFLICT)],
        )
        .unwrap();
        assert_eq!(dto.operation, None);
        assert!(!dto.can_skip);
        assert_eq!(dto.files.len(), 1);
    }

    #[test]
    fn f_07_6_la_revision_muestra_el_diff_de_head_al_resultado() {
        let fake = Arc::new(FakeConflicts::default());
        let raw = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-uno\n+dos\n";
        fake.result_diffs
            .lock()
            .unwrap()
            .insert("a.txt".into(), raw.into());
        let h = ConflictResultDiffQueryHandler::new(fake);
        let dto = run(
            &h,
            VcConflictResultDiff {
                repo: "/r".into(),
                path: "a.txt".into(),
            },
        )
        .unwrap();
        assert_eq!(dto, raw);
        let e = run(
            &h,
            VcConflictResultDiff {
                repo: "/r".into(),
                path: "../fuera".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "vc.path-outside-repo");
    }
}
