//! F-38.1: archivar una rama, tag o commit (`git archive`). Un handler por mensaje.

use std::sync::Arc;

use arka_contract::{ArchiveRef, ArchiveResultDto};
use async_trait::async_trait;

use super::ports::{ArchiveGateway, progress_of};
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::plan_archive;

/// F-38.1: exporta el árbol de la ref (nunca `.git`) y devuelve la ruta y el tamaño.
pub struct ArchiveRefHandler {
    archive: Arc<dyn ArchiveGateway>,
}

impl ArchiveRefHandler {
    pub fn new(archive: Arc<dyn ArchiveGateway>) -> Self {
        Self { archive }
    }
}

#[async_trait]
impl Handler<ArchiveRef> for ArchiveRefHandler {
    async fn handle(&self, cmd: ArchiveRef, ctx: &Ctx) -> AppResult<ArchiveResultDto> {
        let plan = plan_archive(&cmd)?;
        let commit = self.archive.resolve(&cmd.repo, &plan.reference).await?;
        if !plan.overwrite && self.archive.exists(&plan.output).await {
            return fail(
                "archive.exists",
                format!(
                    "Ya existe {}; elige otro nombre o sobrescríbelo",
                    plan.output
                ),
            );
        }
        let size_bytes = self
            .archive
            .archive(&cmd.repo, &plan, &commit, progress_of(ctx))
            .await?;
        Ok(ArchiveResultDto {
            path: plan.output,
            size_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arka_contract::ArchiveFormatDto;

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeArchive;

    fn dir() -> String {
        if cfg!(windows) { "C:\\out" } else { "/out" }.into()
    }

    fn cmd(reference: &str) -> ArchiveRef {
        ArchiveRef {
            repo: "/r".into(),
            reference: reference.into(),
            format: ArchiveFormatDto::TarGz,
            prefix: "app".into(),
            directory: dir(),
            file_name: "app-main".into(),
            excludes: vec!["target/".into()],
            overwrite: false,
        }
    }

    fn fake() -> FakeArchive {
        FakeArchive {
            refs: HashMap::from([("main".to_string(), "a".repeat(40))]),
            size: 2048,
            ..Default::default()
        }
    }

    #[test]
    fn f_38_1_archiva_el_commit_resuelto_y_devuelve_ruta_y_tamano() {
        let git = Arc::new(fake());
        let out = run(&ArchiveRefHandler::new(git.clone()), cmd("main")).unwrap();
        assert_eq!(out.size_bytes, 2048);
        assert!(out.path.ends_with("app-main.tar.gz"), "{}", out.path);
        let calls = git.calls.lock().unwrap();
        let (plan, commit) = &calls[0];
        assert_eq!(commit, &"a".repeat(40));
        assert_eq!(plan.prefix, "app/");
        assert_eq!(plan.excludes, vec!["target"]);
    }

    #[test]
    fn f_38_1_una_ref_desconocida_no_archiva() {
        let git = Arc::new(fake());
        let e = run(&ArchiveRefHandler::new(git.clone()), cmd("nope")).unwrap_err();
        assert_eq!(e.code, "archive.unknown-ref");
        assert!(git.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn f_38_1_no_pisa_un_archivo_existente_sin_permiso() {
        let path = std::path::Path::new(&dir())
            .join("app-main.tar.gz")
            .to_string_lossy()
            .into_owned();
        let git = Arc::new(FakeArchive {
            existing: vec![path],
            ..fake()
        });
        let e = run(&ArchiveRefHandler::new(git.clone()), cmd("main")).unwrap_err();
        assert_eq!(e.code, "archive.exists");
        let mut overwrite = cmd("main");
        overwrite.overwrite = true;
        assert!(run(&ArchiveRefHandler::new(git.clone()), overwrite).is_ok());
    }

    #[test]
    fn f_38_1_valida_antes_de_tocar_git() {
        let git = Arc::new(fake());
        let mut bad = cmd("main");
        bad.prefix = "../fuera".into();
        let e = run(&ArchiveRefHandler::new(git.clone()), bad).unwrap_err();
        assert_eq!(e.code, "archive.invalid-prefix");
        assert!(git.calls.lock().unwrap().is_empty());
    }
}
