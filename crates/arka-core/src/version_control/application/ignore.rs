//! F-27: ignorar archivos y carpetas desde Cambios (un handler por mensaje).

use std::sync::Arc;

use arka_contract::{
    IgnoreKindDto, IgnorePath, IgnorePreviewDto, IgnoreRuleDto, IgnoreTargetDto, RulePreviewDto,
    RulesFileDto, SaveRulesFile, TrackedIgnoredDto, UntrackPaths, VcIgnorePreview, VcRulesFile,
    VcRulesPreview, VcTrackedIgnored,
};
use async_trait::async_trait;

use super::ports::IgnoreGateway;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::ignore::validate_relative;
use crate::version_control::domain::{
    IgnoreKind, RULES_PREVIEW_MAX_MATCHES, RULES_PREVIEW_MAX_PATTERNS, TRACKED_IGNORED_MAX,
    append_rule, folder_rule, has_rule, ignore_pattern, rule_patterns, rules_dir, scoped_exclude,
    validate_rules_file,
};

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

/// Archivo destino, regla y contenido actual según el destino elegido.
///
/// `FolderGitignore` (F-27.2) usa el `.gitignore` de la carpeta y una regla relativa a ella.
async fn target_rules(
    ignore: &dyn IgnoreGateway,
    repo: &str,
    path: &str,
    kind: IgnoreKind,
    target: IgnoreTargetDto,
) -> AppResult<(String, String, String)> {
    match target {
        IgnoreTargetDto::FolderGitignore => {
            let (file, pattern) = folder_rule(path, kind)?;
            let content = ignore.read_file(repo, &file).await?.unwrap_or_default();
            Ok((file, pattern, content))
        }
        _ => {
            let pattern = ignore_pattern(path, kind)?;
            let content = ignore.read_rules(repo, target).await?;
            Ok((ignore.rules_file(repo, target).await?, pattern, content))
        }
    }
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
        let (file, pattern, content) =
            target_rules(self.ignore.as_ref(), &p.repo, &p.path, kind, p.target).await?;
        let affected = affected_path(&p.path, kind)?;
        let ignored_by = self
            .ignore
            .check_ignore(&p.repo, &p.path)
            .await?
            .filter(|m| m.ignores())
            .map(|m| IgnoreRuleDto {
                file: m.source,
                line: m.line,
                pattern: m.pattern,
            });
        Ok(IgnorePreviewDto {
            already_present: has_rule(&content, &pattern),
            file,
            tracked: self.ignore.is_tracked(&p.repo, &affected).await?,
            pattern,
            affected,
            ignored_by,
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
        let (file, pattern, content) =
            target_rules(self.ignore.as_ref(), &p.repo, &p.path, kind, p.target).await?;
        let affected = affected_path(&p.path, kind)?;
        if let Some(next) = append_rule(&content, &pattern) {
            match p.target {
                IgnoreTargetDto::FolderGitignore => {
                    self.ignore.write_file(&p.repo, &file, &next).await?
                }
                target => self.ignore.write_rules(&p.repo, target, &next).await?,
            }
        }
        if p.untrack && self.ignore.is_tracked(&p.repo, &affected).await? {
            self.ignore.untrack(&p.repo, &affected).await?;
        }
        Ok(())
    }
}

/// F-27.3: lee un `.gitignore` / `.gitattributes` para el editor.
pub struct RulesFileQueryHandler {
    ignore: Arc<dyn IgnoreGateway>,
}

impl RulesFileQueryHandler {
    pub fn new(ignore: Arc<dyn IgnoreGateway>) -> Self {
        Self { ignore }
    }
}

#[async_trait]
impl Handler<VcRulesFile> for RulesFileQueryHandler {
    async fn handle(&self, q: VcRulesFile, _ctx: &Ctx) -> AppResult<RulesFileDto> {
        let (file, _) = validate_rules_file(&q.file)?;
        let content = self.ignore.read_file(&q.repo, &file).await?;
        Ok(RulesFileDto {
            file,
            exists: content.is_some(),
            content: content.unwrap_or_default(),
        })
    }
}

/// F-27.3: guarda exactamente el texto del editor (comentarios y líneas en blanco incluidos).
pub struct SaveRulesFileHandler {
    ignore: Arc<dyn IgnoreGateway>,
}

impl SaveRulesFileHandler {
    pub fn new(ignore: Arc<dyn IgnoreGateway>) -> Self {
        Self { ignore }
    }
}

#[async_trait]
impl Handler<SaveRulesFile> for SaveRulesFileHandler {
    async fn handle(&self, c: SaveRulesFile, _ctx: &Ctx) -> AppResult<()> {
        let (file, _) = validate_rules_file(&c.file)?;
        self.ignore.write_file(&c.repo, &file, &c.content).await
    }
}

/// F-27.3: qué archivos casan con cada patrón del texto (sin guardarlo).
pub struct RulesPreviewQueryHandler {
    ignore: Arc<dyn IgnoreGateway>,
}

impl RulesPreviewQueryHandler {
    pub fn new(ignore: Arc<dyn IgnoreGateway>) -> Self {
        Self { ignore }
    }
}

#[async_trait]
impl Handler<VcRulesPreview> for RulesPreviewQueryHandler {
    async fn handle(&self, q: VcRulesPreview, _ctx: &Ctx) -> AppResult<Vec<RulePreviewDto>> {
        let (file, kind) = validate_rules_file(&q.file)?;
        let dir = rules_dir(&file);
        let mut out = Vec::new();
        for rule in rule_patterns(&q.content, kind)
            .into_iter()
            .take(RULES_PREVIEW_MAX_PATTERNS)
        {
            let exclude = scoped_exclude(dir, &rule.pattern);
            let mut matches = self
                .ignore
                .matching_files(&q.repo, dir, &exclude, RULES_PREVIEW_MAX_MATCHES + 1)
                .await?;
            let more = matches.len() > RULES_PREVIEW_MAX_MATCHES;
            matches.truncate(RULES_PREVIEW_MAX_MATCHES);
            out.push(RulePreviewDto {
                line: rule.line,
                pattern: rule.pattern,
                negated: rule.negated,
                matches,
                more,
            });
        }
        Ok(out)
    }
}

/// F-27.4: archivos con seguimiento que las reglas actuales ignoran.
pub struct TrackedIgnoredQueryHandler {
    ignore: Arc<dyn IgnoreGateway>,
}

impl TrackedIgnoredQueryHandler {
    pub fn new(ignore: Arc<dyn IgnoreGateway>) -> Self {
        Self { ignore }
    }
}

#[async_trait]
impl Handler<VcTrackedIgnored> for TrackedIgnoredQueryHandler {
    async fn handle(&self, q: VcTrackedIgnored, _ctx: &Ctx) -> AppResult<TrackedIgnoredDto> {
        let mut paths = self
            .ignore
            .tracked_ignored(&q.repo, TRACKED_IGNORED_MAX + 1)
            .await?;
        let more = paths.len() > TRACKED_IGNORED_MAX;
        paths.truncate(TRACKED_IGNORED_MAX);
        Ok(TrackedIgnoredDto { paths, more })
    }
}

/// F-27.4: deja de seguir las rutas elegidas (`git rm --cached`), sin borrarlas del disco.
pub struct UntrackPathsHandler {
    ignore: Arc<dyn IgnoreGateway>,
}

impl UntrackPathsHandler {
    pub fn new(ignore: Arc<dyn IgnoreGateway>) -> Self {
        Self { ignore }
    }
}

#[async_trait]
impl Handler<UntrackPaths> for UntrackPathsHandler {
    async fn handle(&self, c: UntrackPaths, _ctx: &Ctx) -> AppResult<()> {
        if c.paths.is_empty() {
            return fail(
                "ignore.nothing-to-untrack",
                "No hay rutas que dejar de seguir",
            );
        }
        let paths = c
            .paths
            .iter()
            .map(|p| validate_relative(p).map(|p| p.trim_end_matches('/').to_string()))
            .collect::<AppResult<Vec<_>>>()?;
        self.ignore.untrack_paths(&c.repo, &paths).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeIgnore;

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
    #[test]
    fn f_27_2_escribe_en_el_gitignore_de_la_carpeta() {
        let fake = Arc::new(FakeIgnore::default());
        fake.files
            .lock()
            .unwrap()
            .insert("web/.gitignore".into(), "# web\n".into());
        let p = run(
            &IgnorePreviewQueryHandler::new(fake.clone()),
            preview(
                "web/debug.log",
                IgnoreKindDto::File,
                IgnoreTargetDto::FolderGitignore,
            ),
        )
        .unwrap();
        assert_eq!(p.file, "web/.gitignore");
        assert_eq!(p.pattern, "/debug.log");
        assert!(!p.already_present);
        run(
            &IgnorePathHandler::new(fake.clone()),
            add(
                "web/debug.log",
                IgnoreKindDto::File,
                IgnoreTargetDto::FolderGitignore,
                false,
            ),
        )
        .unwrap();
        assert_eq!(
            fake.files.lock().unwrap()["web/.gitignore"],
            "# web\n/debug.log\n"
        );
        assert!(fake.gitignore.lock().unwrap().is_empty());
        // Si el .gitignore de la carpeta no existe, se crea.
        run(
            &IgnorePathHandler::new(fake.clone()),
            add(
                "api/tmp/",
                IgnoreKindDto::File,
                IgnoreTargetDto::FolderGitignore,
                false,
            ),
        )
        .unwrap();
        assert_eq!(fake.files.lock().unwrap()["api/.gitignore"], "/tmp/\n");
    }

    #[test]
    fn f_27_2_avisa_si_ya_esta_ignorado_y_por_que_regla() {
        let fake = Arc::new(FakeIgnore::default());
        let rule = |p: &str| crate::version_control::domain::IgnoreMatch {
            source: "web/.gitignore".into(),
            line: 4,
            pattern: p.into(),
        };
        fake.ignored
            .lock()
            .unwrap()
            .insert("web/a.log".into(), rule("*.log"));
        fake.ignored
            .lock()
            .unwrap()
            .insert("web/keep.log".into(), rule("!keep.log"));
        let h = IgnorePreviewQueryHandler::new(fake);
        let p = run(
            &h,
            preview("web/a.log", IgnoreKindDto::File, IgnoreTargetDto::Gitignore),
        )
        .unwrap();
        assert_eq!(
            p.ignored_by,
            Some(IgnoreRuleDto {
                file: "web/.gitignore".into(),
                line: 4,
                pattern: "*.log".into(),
            })
        );
        // Una regla de negación no lo ignora.
        let p = run(
            &h,
            preview(
                "web/keep.log",
                IgnoreKindDto::File,
                IgnoreTargetDto::Gitignore,
            ),
        )
        .unwrap();
        assert_eq!(p.ignored_by, None);
    }

    #[test]
    fn f_27_3_lee_y_guarda_el_texto_exacto() {
        let fake = Arc::new(FakeIgnore::default());
        let read = RulesFileQueryHandler::new(fake.clone());
        let missing = run(
            &read,
            VcRulesFile {
                repo: "/r".into(),
                file: ".gitattributes".into(),
            },
        )
        .unwrap();
        assert!(!missing.exists);
        assert_eq!(missing.content, "");
        let text = "# comentario\n\n*.psd filter=lfs\n\n";
        run(
            &SaveRulesFileHandler::new(fake.clone()),
            SaveRulesFile {
                repo: "/r".into(),
                file: "./.gitattributes".into(),
                content: text.into(),
            },
        )
        .unwrap();
        let saved = run(
            &read,
            VcRulesFile {
                repo: "/r".into(),
                file: ".gitattributes".into(),
            },
        )
        .unwrap();
        assert!(saved.exists);
        assert_eq!(saved.content, text);
        let e = run(
            &SaveRulesFileHandler::new(fake.clone()),
            SaveRulesFile {
                repo: "/r".into(),
                file: "src/main.rs".into(),
                content: String::new(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "ignore.invalid-rules-file");
    }

    #[test]
    fn f_27_3_previsualiza_los_archivos_de_cada_patron() {
        let fake = Arc::new(FakeIgnore::default());
        fake.matches.lock().unwrap().insert(
            "/web/dist/".into(),
            (0..25).map(|i| format!("web/dist/{i}.js")).collect(),
        );
        fake.matches
            .lock()
            .unwrap()
            .insert("*.log".into(), vec!["web/a.log".into()]);
        let got = run(
            &RulesPreviewQueryHandler::new(fake.clone()),
            VcRulesPreview {
                repo: "/r".into(),
                file: "web/.gitignore".into(),
                content: "# web\n/dist/\n*.log\n!keep.log\n".into(),
            },
        )
        .unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].line, 2);
        assert_eq!(got[0].matches.len(), 20);
        assert!(got[0].more);
        assert_eq!(got[1].matches, vec!["web/a.log".to_string()]);
        assert!(!got[1].more);
        assert!(got[2].negated);
        assert_eq!(
            fake.calls(),
            vec![
                "match web:/web/dist/",
                "match web:*.log",
                "match web:keep.log"
            ]
        );
    }

    #[test]
    fn f_27_4_lista_y_deja_de_seguir_los_ignorados_con_seguimiento() {
        let fake = Arc::new(FakeIgnore {
            tracked_ignored: vec!["dist/app.js".into(), "debug.log".into()],
            ..Default::default()
        });
        let got = run(
            &TrackedIgnoredQueryHandler::new(fake.clone()),
            VcTrackedIgnored { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(got.paths, vec!["dist/app.js", "debug.log"]);
        assert!(!got.more);
        let h = UntrackPathsHandler::new(fake.clone());
        run(
            &h,
            UntrackPaths {
                repo: "/r".into(),
                paths: vec!["dist/".into(), "debug.log".into()],
            },
        )
        .unwrap();
        assert_eq!(fake.calls(), vec!["untrack dist debug.log"]);
        for bad in [vec![], vec!["../x".to_string()], vec!["-rf".to_string()]] {
            assert!(
                run(
                    &h,
                    UntrackPaths {
                        repo: "/r".into(),
                        paths: bad,
                    },
                )
                .is_err()
            );
        }
        assert_eq!(fake.calls().len(), 1);
    }
}
