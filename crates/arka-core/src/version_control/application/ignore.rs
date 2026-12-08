//! F-27: ignorar archivos y carpetas desde Cambios (un handler por mensaje).

use std::sync::Arc;

use arka_contract::{IgnoreKindDto, IgnorePath, IgnorePreviewDto, VcIgnorePreview};
use async_trait::async_trait;

use super::ports::IgnoreGateway;
use crate::shared::{AppResult, Ctx, Handler};
use crate::version_control::domain::ignore::validate_relative;
use crate::version_control::domain::{IgnoreKind, append_rule, has_rule, ignore_pattern};

fn kind_of(dto: IgnoreKindDto) -> IgnoreKind {
    match dto {
        IgnoreKindDto::File => IgnoreKind::File,
        IgnoreKindDto::Extension => IgnoreKind::Extension,
        IgnoreKindDto::Folder => IgnoreKind::Folder,
    }
}

/// Ruta a la que afecta la regla, para comprobar y quitar el seguimiento.
///
/// Con `*.ext` no hay una única ruta: solo se mira el propio archivo.
fn affected_path(path: &str, kind: IgnoreKind) -> AppResult<String> {
    let path = validate_relative(path)?;
    let clean = path.trim_end_matches('/');
    Ok(match kind {
        IgnoreKind::Folder if !path.ends_with('/') => clean
            .rsplit_once('/')
            .map(|(dir, _)| dir.to_string())
            .unwrap_or_else(|| clean.to_string()),
        _ => clean.to_string(),
    })
}

/// F-27: vista previa de la regla, el archivo destino y si la ruta ya está bajo seguimiento.
pub struct IgnorePreviewQueryHandler {
    ignore: Arc<dyn IgnoreGateway>,
}

impl IgnorePreviewQueryHandler {
    pub fn new(ignore: Arc<dyn IgnoreGateway>) -> Self {
        Self { ignore }
    }
}

#[async_trait]
impl Handler<VcIgnorePreview> for IgnorePreviewQueryHandler {
    async fn handle(&self, p: VcIgnorePreview, _ctx: &Ctx) -> AppResult<IgnorePreviewDto> {
        let kind = kind_of(p.kind);
        let pattern = ignore_pattern(&p.path, kind)?;
        let affected = affected_path(&p.path, kind)?;
        let content = self.ignore.read_rules(&p.repo, p.target).await?;
        Ok(IgnorePreviewDto {
            already_present: has_rule(&content, &pattern),
            file: self.ignore.rules_file(&p.repo, p.target).await?,
            tracked: self.ignore.is_tracked(&p.repo, &affected).await?,
            pattern,
            affected,
        })
    }
}

/// F-27: añade la regla sin duplicarla y, si se pide, deja de seguir la ruta.
pub struct IgnorePathHandler {
    ignore: Arc<dyn IgnoreGateway>,
}

impl IgnorePathHandler {
    pub fn new(ignore: Arc<dyn IgnoreGateway>) -> Self {
        Self { ignore }
    }
}

#[async_trait]
impl Handler<IgnorePath> for IgnorePathHandler {
    async fn handle(&self, p: IgnorePath, _ctx: &Ctx) -> AppResult<()> {
        let kind = kind_of(p.kind);
        let pattern = ignore_pattern(&p.path, kind)?;
        let affected = affected_path(&p.path, kind)?;
        let content = self.ignore.read_rules(&p.repo, p.target).await?;
        if let Some(next) = append_rule(&content, &pattern) {
            self.ignore.write_rules(&p.repo, p.target, &next).await?;
        }
        if p.untrack && self.ignore.is_tracked(&p.repo, &affected).await? {
            self.ignore.untrack(&p.repo, &affected).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeIgnore;
    use arka_contract::IgnoreTargetDto;

    fn preview(path: &str, kind: IgnoreKindDto, target: IgnoreTargetDto) -> VcIgnorePreview {
        VcIgnorePreview {
            repo: "/r".into(),
            path: path.into(),
            kind,
            target,
        }
    }

    fn add(path: &str, kind: IgnoreKindDto, target: IgnoreTargetDto, untrack: bool) -> IgnorePath {
        IgnorePath {
            repo: "/r".into(),
            path: path.into(),
            kind,
            target,
            untrack,
        }
    }

    #[test]
    fn f_27_la_vista_previa_muestra_regla_y_archivo() {
        let fake = Arc::new(FakeIgnore::default());
        *fake.gitignore.lock().unwrap() = "*.log\n".into();
        let h = IgnorePreviewQueryHandler::new(fake.clone());
        let p = run(
            &h,
            preview(
                "logs/a.log",
                IgnoreKindDto::Extension,
                IgnoreTargetDto::Gitignore,
            ),
        )
        .unwrap();
        assert_eq!(p.pattern, "*.log");
        assert_eq!(p.file, ".gitignore");
        assert!(p.already_present);
        assert!(!p.tracked);

        let p = run(
            &h,
            preview("tmp/x.txt", IgnoreKindDto::Folder, IgnoreTargetDto::Exclude),
        )
        .unwrap();
        assert_eq!(p.pattern, "/tmp/");
        assert_eq!(p.affected, "tmp");
        assert_eq!(p.file, ".git/info/exclude");
        assert!(!p.already_present);
    }

    #[test]
    fn f_27_la_vista_previa_detecta_rutas_con_seguimiento() {
        let fake = Arc::new(FakeIgnore {
            tracked: vec!["config/local.toml".into()],
            ..Default::default()
        });
        let h = IgnorePreviewQueryHandler::new(fake);
        let file = run(
            &h,
            preview(
                "config/local.toml",
                IgnoreKindDto::File,
                IgnoreTargetDto::Gitignore,
            ),
        )
        .unwrap();
        assert!(file.tracked);
        let folder = run(
            &h,
            preview(
                "config/local.toml",
                IgnoreKindDto::Folder,
                IgnoreTargetDto::Gitignore,
            ),
        )
        .unwrap();
        assert!(folder.tracked);
    }

    #[test]
    fn f_27_anade_la_regla_una_sola_vez() {
        let fake = Arc::new(FakeIgnore::default());
        *fake.exclude.lock().unwrap() = "# local".into();
        let h = IgnorePathHandler::new(fake.clone());
        for _ in 0..2 {
            run(
                &h,
                add(
                    "build/",
                    IgnoreKindDto::File,
                    IgnoreTargetDto::Exclude,
                    false,
                ),
            )
            .unwrap();
        }
        assert_eq!(*fake.exclude.lock().unwrap(), "# local\n/build/\n");
        assert!(fake.gitignore.lock().unwrap().is_empty());
        assert_eq!(fake.calls(), vec!["write Exclude"]);
    }

    #[test]
    fn f_27_deja_de_seguir_solo_si_se_pide_y_esta_en_seguimiento() {
        let fake = Arc::new(FakeIgnore {
            tracked: vec!["secrets.env".into()],
            ..Default::default()
        });
        let h = IgnorePathHandler::new(fake.clone());
        run(
            &h,
            add(
                "secrets.env",
                IgnoreKindDto::File,
                IgnoreTargetDto::Gitignore,
                false,
            ),
        )
        .unwrap();
        assert!(!fake.calls().iter().any(|c| c.starts_with("untrack")));
        run(
            &h,
            add(
                "secrets.env",
                IgnoreKindDto::File,
                IgnoreTargetDto::Gitignore,
                true,
            ),
        )
        .unwrap();
        assert!(fake.calls().contains(&"untrack secrets.env".to_string()));
        // Sin seguimiento no se llama a `git rm --cached`.
        run(
            &h,
            add(
                "otro.env",
                IgnoreKindDto::File,
                IgnoreTargetDto::Gitignore,
                true,
            ),
        )
        .unwrap();
        assert!(!fake.calls().contains(&"untrack otro.env".to_string()));
    }

    #[test]
    fn f_27_rechaza_rutas_no_validas_sin_escribir() {
        let fake = Arc::new(FakeIgnore::default());
        let e = run(
            &IgnorePathHandler::new(fake.clone()),
            add(
                "../fuera",
                IgnoreKindDto::File,
                IgnoreTargetDto::Gitignore,
                true,
            ),
        )
        .unwrap_err();
        assert_eq!(e.code, "ignore.invalid-path");
        assert!(fake.calls().is_empty());
    }
}
