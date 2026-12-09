//! F-41: análisis de mejoras de código con IA y aplicación de diffs sugeridos (un handler por mensaje).
//!
//! Reutiliza la resolución de rangos de F-33, el proveedor de IA de F-12 (`Completion`) y la memoria
//! del repositorio de F-21/F-22 como contexto opcional.

use std::sync::Arc;

use arka_contract::{
    AnalyzeImprovements, ApplySuggestedPatch, ChatRole, CheckSuggestedPatch, ImprovementTargetDto,
    ImprovementsPlanDto, ImprovementsReportDto, PlanImprovements, SuggestedPatchCheckDto,
};
use async_trait::async_trait;

use super::handlers::{explain_unknown, resolve_range};
use super::ports::{ReviewGitReader, SuggestedPatchGateway};
use crate::assistant::application::Completion;
use crate::assistant::application::chat_memory_attachment;
use crate::assistant::application::ports::{Prompt, PromptMessage, RepoTextSource};
use crate::assistant::domain::estimate_tokens;
use crate::memory::application::ports::ContextFacade;
use crate::memory::domain::redaction::SecretsPolicy;
use crate::review::domain::{
    BudgetedDiff, MAX_CONTEXT_CHARS, MAX_IMPROVEMENTS_DIFF_CHARS, ReviewTarget,
    ai_metadata_signals, budget_diff, clip_context, improvements_system_prompt,
    improvements_user_prompt, merge_estimates, parse_improvements, validate_patch,
};
use crate::shared::{AppResult, Ctx, DomainError, Handler, fail};
use crate::version_control::application::ports::RefCompareGateway;

/// Tokens de respuesta del análisis.
const AI_MAX_TOKENS: u32 = 6000;
/// Archivos de convenciones que se adjuntan si existen (el primero que haya).
const CONVENTION_FILES: [&str; 3] = ["CLAUDE.md", "AGENTS.md", "CONTRIBUTING.md"];
const CONVENTIONS_MAX_CHARS: usize = 4_000;

/// Lo que se enviaría: diff presupuestado, contexto, mensajes de commit y head.
struct Prepared {
    diff: BudgetedDiff,
    context: String,
    memory: bool,
    messages: Vec<String>,
    head_hash: String,
}

/// Dependencias comunes de la estimación y el análisis.
#[derive(Clone)]
pub struct ImprovementsService {
    completion: Completion,
    compare: Arc<dyn RefCompareGateway>,
    git: Arc<dyn ReviewGitReader>,
    source: Option<Arc<dyn RepoTextSource>>,
    memory: Option<Arc<dyn ContextFacade>>,
}

impl ImprovementsService {
    pub fn new(
        completion: Completion,
        compare: Arc<dyn RefCompareGateway>,
        git: Arc<dyn ReviewGitReader>,
    ) -> Self {
        Self {
            completion,
            compare,
            git,
            source: None,
            memory: None,
        }
    }

    /// F-41.2: convenciones del repositorio (CLAUDE.md, AGENTS.md o CONTRIBUTING.md).
    pub fn with_source(mut self, source: Arc<dyn RepoTextSource>) -> Self {
        self.source = Some(source);
        self
    }

    /// F-41.2: memoria indexada (repo map y extractos) como contexto.
    pub fn with_memory(mut self, memory: Arc<dyn ContextFacade>) -> Self {
        self.memory = Some(memory);
        self
    }

    async fn conventions(&self, repo: &str) -> Option<String> {
        let source = self.source.as_ref()?;
        for path in CONVENTION_FILES {
            if let Ok(text) = source.file_content(repo, path).await
                && !text.trim().is_empty()
            {
                let clean = SecretsPolicy::default().scrub(&text).text;
                return Some(format!(
                    "### {path}\n\n{}",
                    clip_context(&clean, CONVENTIONS_MAX_CHARS)
                ));
            }
        }
        None
    }

    async fn context(&self, repo: &str, files: &[String]) -> (String, bool) {
        let mut sections = Vec::new();
        if let Some(c) = self.conventions(repo).await {
            sections.push(c);
        }
        let mut memory = false;
        if let Some(facade) = &self.memory {
            let task = format!(
                "conventions, consumers and tests of {}",
                files
                    .iter()
                    .take(12)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if let Some(a) = chat_memory_attachment(facade.as_ref(), None, repo, &task).await {
                memory = true;
                sections.push(SecretsPolicy::default().scrub(&a.content).text);
            }
        }
        (
            clip_context(&sections.join("\n\n"), MAX_CONTEXT_CHARS),
            memory,
        )
    }

    async fn prepare(&self, repo: &str, target: &ImprovementTargetDto) -> AppResult<Prepared> {
        let compare = self.compare.as_ref();
        let (raw, messages, head_hash) = match target {
            ImprovementTargetDto::Commit { hash } => {
                let head = compare
                    .resolve(repo, hash)
                    .await
                    .map_err(|e| explain_unknown(e, hash))?;
                let diff = self.git.commit_diff(repo, &head).await?;
                let messages = self.git.commit_messages(repo, None, &head).await?;
                (diff, messages, head)
            }
            ImprovementTargetDto::Range(dto) => {
                let target = ReviewTarget::parse(dto)?;
                let range = resolve_range(compare, repo, &target).await?;
                if range.identical() {
                    (String::new(), Vec::new(), range.head_hash)
                } else {
                    let from = range.from().to_string();
                    let diff = self.git.full_diff(repo, &from, &range.head_hash).await?;
                    let messages = self
                        .git
                        .commit_messages(repo, Some(&from), &range.head_hash)
                        .await?;
                    (diff, messages, range.head_hash)
                }
            }
        };
        let diff = budget_diff(&raw, MAX_IMPROVEMENTS_DIFF_CHARS);
        let (context, memory) = if diff.files.is_empty() {
            (String::new(), false)
        } else {
            self.context(repo, &diff.files).await
        };
        Ok(Prepared {
            diff,
            context,
            memory,
            messages,
            head_hash,
        })
    }

    async fn prompt(&self, prepared: &Prepared, detect_ai: bool) -> AppResult<Prompt> {
        Ok(Prompt {
            system: improvements_system_prompt(self.completion.language().await?, detect_ai),
            messages: vec![PromptMessage {
                role: ChatRole::User,
                content: improvements_user_prompt(&prepared.context, &prepared.diff),
            }],
            max_tokens: AI_MAX_TOKENS,
        })
    }
}

// ─────────────── review.improvements.plan ───────────────

/// F-41.2: archivos, líneas, tokens aproximados, proveedor y modelo antes de llamar al modelo.
pub struct PlanImprovementsHandler {
    service: ImprovementsService,
}

impl PlanImprovementsHandler {
    pub fn new(service: ImprovementsService) -> Self {
        Self { service }
    }
}

#[async_trait]
impl Handler<PlanImprovements> for PlanImprovementsHandler {
    async fn handle(&self, p: PlanImprovements, _ctx: &Ctx) -> AppResult<ImprovementsPlanDto> {
        // Sin proveedor no se lee nada del repositorio.
        let (provider, model) = self.service.completion.describe().await?;
        let prepared = self.service.prepare(&p.repo, &p.target).await?;
        let prompt = self.service.prompt(&prepared, true).await?;
        let chars = prompt.system.chars().count()
            + prompt
                .messages
                .iter()
                .map(|m| m.content.chars().count())
                .sum::<usize>();
        let empty = prepared.diff.files.is_empty();
        Ok(ImprovementsPlanDto {
            files: prepared.diff.files,
            lines: prepared.diff.lines,
            chars: if empty { 0 } else { chars as u32 },
            tokens: if empty { 0 } else { estimate_tokens(chars) },
            provider,
            model,
            omitted: prepared.diff.omitted,
            truncated: prepared.diff.truncated,
            memory: prepared.memory,
        })
    }
}

// ─────────────── review.improvements.analyze ───────────────

/// F-41.3/F-41.5: hallazgos y, si se pide, estimación de código probablemente generado por IA.
pub struct AnalyzeImprovementsHandler {
    service: ImprovementsService,
}

impl AnalyzeImprovementsHandler {
    pub fn new(service: ImprovementsService) -> Self {
        Self { service }
    }
}

fn cancelled() -> DomainError {
    DomainError::new("ai.cancelled", "Análisis cancelado")
}

#[async_trait]
impl Handler<AnalyzeImprovements> for AnalyzeImprovementsHandler {
    async fn handle(&self, p: AnalyzeImprovements, ctx: &Ctx) -> AppResult<ImprovementsReportDto> {
        self.service.completion.ensure_configured().await?;
        let prepared = self.service.prepare(&p.repo, &p.target).await?;
        let mut report = ImprovementsReportDto {
            analyzed: prepared.diff.files.clone(),
            omitted: prepared.diff.omitted.clone(),
            truncated: prepared.diff.truncated.clone(),
            head_hash: prepared.head_hash.clone(),
            ai_detection: p.detect_ai,
            ..Default::default()
        };
        if prepared.diff.files.is_empty() {
            return Ok(report);
        }
        if ctx.is_cancelled() {
            return Err(cancelled());
        }
        let prompt = self.service.prompt(&prepared, p.detect_ai).await?;
        let raw = self.service.completion.run(prompt, ctx).await?;
        if ctx.is_cancelled() {
            return Err(cancelled());
        }
        let parsed = parse_improvements(&raw, &prepared.diff.files);
        report.findings = parsed.findings;
        if p.detect_ai {
            report.ai_estimates = merge_estimates(
                &prepared.diff.files,
                &ai_metadata_signals(&prepared.messages),
                parsed.estimates,
            );
        }
        Ok(report)
    }
}

// ─────────────── review.patch.check / review.patch.apply ───────────────

/// F-41.4: `git apply --check` del diff sugerido (no toca nada).
pub struct CheckSuggestedPatchHandler {
    patches: Arc<dyn SuggestedPatchGateway>,
}

impl CheckSuggestedPatchHandler {
    pub fn new(patches: Arc<dyn SuggestedPatchGateway>) -> Self {
        Self { patches }
    }
}

#[async_trait]
impl Handler<CheckSuggestedPatch> for CheckSuggestedPatchHandler {
    async fn handle(
        &self,
        p: CheckSuggestedPatch,
        _ctx: &Ctx,
    ) -> AppResult<SuggestedPatchCheckDto> {
        let files = validate_patch(&p.patch)?;
        let problem = self.patches.check(&p.repo, &p.patch).await?;
        Ok(SuggestedPatchCheckDto {
            ok: problem.is_none(),
            files,
            message: problem,
        })
    }
}

/// F-41.4: aplica el diff sugerido al working tree tras volver a comprobarlo (sin commit).
pub struct ApplySuggestedPatchHandler {
    patches: Arc<dyn SuggestedPatchGateway>,
}

impl ApplySuggestedPatchHandler {
    pub fn new(patches: Arc<dyn SuggestedPatchGateway>) -> Self {
        Self { patches }
    }
}

#[async_trait]
impl Handler<ApplySuggestedPatch> for ApplySuggestedPatchHandler {
    async fn handle(&self, p: ApplySuggestedPatch, _ctx: &Ctx) -> AppResult<()> {
        validate_patch(&p.patch)?;
        if let Some(reason) = self.patches.check(&p.repo, &p.patch).await? {
            return fail(
                "review.patch-conflict",
                format!("El diff sugerido ya no se puede aplicar: {reason}"),
            );
        }
        self.patches.apply(&p.repo, &p.patch).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arka_contract::{
        AiLikelihoodDto, AiProviderKind, AiSignalSourceDto, ConfidenceDto, ContextBundleDto,
        ContextFragmentDto, ImprovementSeverityDto, ReviewTargetDto,
    };

    use super::*;
    use crate::assistant::application::AiProviderRegistry;
    use crate::assistant::application::fakes::{FakeAi, FakeSource, MemorySecrets};
    use crate::assistant::application::ports::{SecretStore, secret_key};
    use crate::assistant::domain::AiSettingsState;
    use crate::memory::application::fakes::FakeFacade;
    use crate::review::application::fakes::{FakePatches, FakeReviewGit};
    use crate::shared::InMemoryDocumentStore;
    use crate::shared::testing::{run, run_with};
    use crate::version_control::application::fakes::FakeCompare;

    const MB: &str = "1111111111111111111111111111111111111111";

    fn hash(c: char) -> String {
        c.to_string().repeat(40)
    }

    fn diff_of(paths: &[&str]) -> String {
        paths
            .iter()
            .map(|p| {
                format!(
                    "diff --git a/{p} b/{p}\n--- a/{p}\n+++ b/{p}\n@@ -1,1 +1,2 @@\n ctx\n+nuevo\n"
                )
            })
            .collect()
    }

    struct Setup {
        ai: Arc<FakeAi>,
        git: Arc<FakeReviewGit>,
        compare: Arc<FakeCompare>,
        service: ImprovementsService,
    }

    fn setup(ai: FakeAi, configured: bool, git: FakeReviewGit) -> Setup {
        let ai = Arc::new(ai);
        let store = Arc::new(InMemoryDocumentStore::new(AiSettingsState {
            active_provider: configured.then_some(AiProviderKind::Openrouter),
            ..Default::default()
        }));
        let secrets = Arc::new(MemorySecrets::default());
        futures::executor::block_on(secrets.set(&secret_key(AiProviderKind::Openrouter), "sk-x"))
            .unwrap();
        let registry = Arc::new(AiProviderRegistry::new(vec![ai.clone()]));
        let compare = Arc::new(FakeCompare {
            refs: HashMap::from([
                ("origin/main".to_string(), hash('b')),
                ("origin/x".to_string(), hash('c')),
                ("abc1234".to_string(), hash('d')),
            ]),
            merge_base: format!("{MB}\n"),
            ..Default::default()
        });
        let git = Arc::new(git);
        let service = ImprovementsService::new(
            Completion::new(store, secrets, registry),
            compare.clone(),
            git.clone(),
        );
        Setup {
            ai,
            git,
            compare,
            service,
        }
    }

    fn commit_git(paths: &[&str], messages: &[&str]) -> FakeReviewGit {
        FakeReviewGit {
            commit: diff_of(paths),
            full: diff_of(paths),
            messages: messages.iter().map(|m| m.to_string()).collect(),
            ..Default::default()
        }
    }

    fn commit_target() -> ImprovementTargetDto {
        ImprovementTargetDto::Commit {
            hash: "abc1234".into(),
        }
    }

    fn range_target() -> ImprovementTargetDto {
        ImprovementTargetDto::Range(ReviewTargetDto {
            base: "origin/main".into(),
            head: "origin/x".into(),
            pr: Some(7),
        })
    }

    fn analyze(
        s: &Setup,
        target: ImprovementTargetDto,
        detect_ai: bool,
    ) -> AppResult<ImprovementsReportDto> {
        run(
            &AnalyzeImprovementsHandler::new(s.service.clone()),
            AnalyzeImprovements {
                repo: "/r".into(),
                target,
                detect_ai,
            },
        )
    }

    const VALID: &str = r#"{"findings":[{"category":"errors","severity":"important","path":"src/a.rs","startLine":2,"message":"Falta manejar el error","basis":"evidence","suggestedDiff":"@@ -1,2 +1,2 @@\n ctx\n-nuevo\n+nuevo?\n"}],"aiLikelihood":[{"path":"src/a.rs","likelihood":"high","signals":["Comentarios redundantes"]}]}"#;

    #[test]
    fn f_41_3_analiza_un_commit_con_json_valido() {
        let s = setup(
            FakeAi::new(Ok(VALID.into())),
            true,
            commit_git(&["src/a.rs", ".env"], &["feat: algo"]),
        );
        let r = analyze(&s, commit_target(), true).unwrap();
        assert_eq!(r.head_hash, hash('d'));
        assert_eq!(r.analyzed, vec!["src/a.rs"]);
        assert_eq!(r.omitted, vec![".env"]);
        assert_eq!(r.findings.len(), 1);
        assert_eq!(r.findings[0].severity, ImprovementSeverityDto::Important);
        assert!(
            r.findings[0]
                .suggested_diff
                .as_deref()
                .unwrap()
                .starts_with("--- a/src/a.rs")
        );
        // Sin metadatos: el juicio del modelo se queda en «media».
        assert_eq!(r.ai_estimates.len(), 1);
        assert_eq!(r.ai_estimates[0].likelihood, AiLikelihoodDto::Medium);
        let (req, key) = &s.ai.requests()[0];
        assert_eq!(key, "sk-x");
        assert!(req.system.contains("aiLikelihood"));
        assert!(req.messages[0].content.contains("R2 + nuevo"));
        assert!(!req.messages[0].content.contains("a/.env"));
        assert!(s.git.calls().contains(&format!("commit:{}", hash('d'))));
        assert!(s.git.calls().contains(&format!("messages:..{}", hash('d'))));
    }

    #[test]
    fn f_41_3_tolera_json_con_vallas_y_descarta_basura_o_parciales() {
        let fenced = format!("Claro:\n```json\n{VALID}\n```");
        let s = setup(
            FakeAi::new(Ok(fenced)),
            true,
            commit_git(&["src/a.rs"], &[]),
        );
        assert_eq!(
            analyze(&s, commit_target(), false).unwrap().findings.len(),
            1
        );
        let s = setup(
            FakeAi::new(Ok("No sé qué decir {".into())),
            true,
            commit_git(&["src/a.rs"], &[]),
        );
        let r = analyze(&s, commit_target(), true).unwrap();
        assert!(r.findings.is_empty() && r.ai_estimates.is_empty());
        let partial = &VALID[..VALID.len() / 2];
        let s = setup(
            FakeAi::new(Ok(partial.into())),
            true,
            commit_git(&["src/a.rs"], &[]),
        );
        assert!(
            analyze(&s, commit_target(), false)
                .unwrap()
                .findings
                .is_empty()
        );
    }

    #[test]
    fn f_41_5_un_trailer_de_ia_marca_los_archivos_con_confianza_alta() {
        let s = setup(
            FakeAi::new(Ok(r#"{"findings":[]}"#.into())),
            true,
            commit_git(
                &["src/a.rs", "src/b.rs"],
                &["feat: x\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"],
            ),
        );
        let r = analyze(&s, range_target(), true).unwrap();
        assert!(r.findings.is_empty());
        assert_eq!(r.ai_estimates.len(), 2);
        assert!(
            r.ai_estimates
                .iter()
                .all(|e| e.likelihood == AiLikelihoodDto::High
                    && e.source == AiSignalSourceDto::Metadata)
        );
        assert!(s.git.calls().contains(&format!("full:{MB}..{}", hash('c'))));
        assert!(
            s.git
                .calls()
                .contains(&format!("messages:{MB}..{}", hash('c')))
        );
        // Con la detección desactivada no se calcula ni se pide.
        let r = analyze(&s, range_target(), false).unwrap();
        assert!(r.ai_estimates.is_empty() && !r.ai_detection);
        assert!(!s.ai.requests()[1].0.system.contains("aiLikelihood"));
    }

    #[test]
    fn f_41_6_sin_proveedor_no_lee_el_repositorio() {
        let s = setup(
            FakeAi::new(Ok(VALID.into())),
            false,
            commit_git(&["src/a.rs"], &[]),
        );
        assert_eq!(
            analyze(&s, commit_target(), true).unwrap_err().code,
            "ai.not-configured"
        );
        let plan = run(
            &PlanImprovementsHandler::new(s.service.clone()),
            PlanImprovements {
                repo: "/r".into(),
                target: commit_target(),
            },
        );
        assert_eq!(plan.unwrap_err().code, "ai.not-configured");
        assert!(s.git.calls().is_empty() && s.compare.calls().is_empty());
    }

    #[test]
    fn f_41_6_solo_secretos_no_llama_al_modelo_y_cancelar_corta() {
        let s = setup(
            FakeAi::new(Ok(VALID.into())),
            true,
            commit_git(&[".env", "id_rsa.pem"], &[]),
        );
        let r = analyze(&s, commit_target(), true).unwrap();
        assert!(r.analyzed.is_empty() && r.findings.is_empty());
        assert_eq!(r.omitted.len(), 2);
        assert!(s.ai.requests().is_empty());
        let s = setup(
            FakeAi::new(Ok(VALID.into())),
            true,
            commit_git(&["src/a.rs"], &[]),
        );
        let ctx = Ctx::default();
        ctx.cancel();
        let err = run_with(
            &AnalyzeImprovementsHandler::new(s.service.clone()),
            AnalyzeImprovements {
                repo: "/r".into(),
                target: commit_target(),
                detect_ai: true,
            },
            &ctx,
        )
        .unwrap_err();
        assert_eq!(err.code, "ai.cancelled");
        assert!(s.ai.requests().is_empty());
    }

    #[test]
    fn f_41_2_estima_archivos_lineas_tokens_proveedor_y_modelo_sin_llamar() {
        let facade = Arc::new(FakeFacade {
            repo_map: None,
            context: Some(ContextBundleDto {
                indexed_rev: Some("r1".into()),
                fragments: vec![ContextFragmentDto {
                    symbol_id: "f:parse".into(),
                    name: "parse".into(),
                    kind: "function".into(),
                    path: "src/parse.rs".into(),
                    start_line: 1,
                    end_line: 2,
                    excerpt: "pub fn parse() {}".into(),
                    citation: "src/parse.rs:1-2@r1".into(),
                    confidence: ConfidenceDto::Extracted,
                    token_estimate: 5,
                    untrusted: true,
                }],
                ..Default::default()
            }),
        });
        let mut s = setup(
            FakeAi::new(Ok(VALID.into())),
            true,
            commit_git(&["src/a.rs", "Cargo.lock"], &[]),
        );
        let source = Arc::new(FakeSource::default());
        s.service = s
            .service
            .clone()
            .with_source(source.clone())
            .with_memory(facade);
        let plan = run(
            &PlanImprovementsHandler::new(s.service.clone()),
            PlanImprovements {
                repo: "/r".into(),
                target: range_target(),
            },
        )
        .unwrap();
        assert_eq!(plan.files, vec!["src/a.rs"]);
        assert_eq!(plan.omitted, vec!["Cargo.lock"]);
        assert_eq!(plan.lines, 1);
        assert!(plan.memory);
        assert_eq!(plan.provider, "OpenRouter");
        assert!(!plan.model.is_empty());
        assert!(plan.tokens > 0 && u64::from(plan.chars).div_ceil(4) == plan.tokens);
        assert!(s.ai.requests().is_empty());
        assert!(
            source
                .calls
                .lock()
                .unwrap()
                .contains(&"file:/r:CLAUDE.md".to_string())
        );
        // El análisis envía el contexto de memoria y convenciones.
        analyze(&s, range_target(), false).unwrap();
        let content = &s.ai.requests()[0].0.messages[0].content;
        assert!(content.contains("Repository context") && content.contains("src/parse.rs:1-2@r1"));
        assert!(content.contains("### CLAUDE.md"));
    }

    #[test]
    fn f_41_1_una_ref_que_no_existe_explica_que_hay_que_traerla() {
        let s = setup(
            FakeAi::new(Ok(VALID.into())),
            true,
            commit_git(&["src/a.rs"], &[]),
        );
        let err = analyze(
            &s,
            ImprovementTargetDto::Commit { hash: "zzz".into() },
            true,
        )
        .unwrap_err();
        assert_eq!(err.code, "review.unknown-ref");
    }

    fn patch() -> String {
        "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-a\n+b\n".into()
    }

    #[test]
    fn f_41_4_comprobar_no_aplica_y_aplicar_vuelve_a_comprobar() {
        let patches = Arc::new(FakePatches::default());
        let check = run(
            &CheckSuggestedPatchHandler::new(patches.clone()),
            CheckSuggestedPatch {
                repo: "/r".into(),
                patch: patch(),
            },
        )
        .unwrap();
        assert_eq!(check.files, vec!["src/a.rs"]);
        assert!(check.ok);
        assert_eq!(patches.calls(), vec!["check"]);
        run(
            &ApplySuggestedPatchHandler::new(patches.clone()),
            ApplySuggestedPatch {
                repo: "/r".into(),
                patch: patch(),
            },
        )
        .unwrap();
        assert_eq!(patches.calls(), vec!["check", "check", "apply"]);
    }

    #[test]
    fn f_41_4_un_diff_que_no_encaja_no_se_aplica() {
        let patches = Arc::new(FakePatches {
            reject: Some("patch does not apply".into()),
            ..Default::default()
        });
        let check = run(
            &CheckSuggestedPatchHandler::new(patches.clone()),
            CheckSuggestedPatch {
                repo: "/r".into(),
                patch: patch(),
            },
        )
        .unwrap();
        assert!(!check.ok);
        assert_eq!(check.message.as_deref(), Some("patch does not apply"));
        let err = run(
            &ApplySuggestedPatchHandler::new(patches.clone()),
            ApplySuggestedPatch {
                repo: "/r".into(),
                patch: patch(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "review.patch-conflict");
        assert!(!patches.calls().contains(&"apply".to_string()));
        let err = run(
            &ApplySuggestedPatchHandler::new(patches.clone()),
            ApplySuggestedPatch {
                repo: "/r".into(),
                patch: "--- a/../x\n+++ b/../x\n@@ -1 +1 @@\n-a\n+b\n".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "review.invalid-patch");
    }
}
