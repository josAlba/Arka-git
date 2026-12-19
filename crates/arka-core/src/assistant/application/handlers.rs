//! Casos de uso de `assistant` (F-12).

use std::sync::Arc;

use arka_contract::{
    AgentModeDto, AgentProgressDto, AgentRun, AgentRunDto, AgentStepDto, AgentStepStatusDto,
    AiModelDto, AiProviderInfoDto, AiProviderKind, AiSettings, AiSettingsDto, Chat,
    ChatAttachmentDto, ChatAttachmentKind, ChatAttachmentPreviewDto, ChatContextPreview,
    ChatConversationDto, ChatConversationSummaryDto, ChatHistoryArchive, ChatHistoryDelete,
    ChatHistoryGet, ChatHistoryList, ChatHistoryRename, ChatHistorySave, ChatIntentDto,
    ChatPreviewDto, ChatPrompts, ChatPromptsDto, ChatReplyDto, ChatRole, CommitSuggestionDto,
    ConfidenceDto, ConfigureProvider, ConflictConfidenceDto, ConflictFileSuggestionDto,
    ConflictSuggestionDto, ContextIntentDto, ContextScopeDto, DeleteChatPrompt, ExplainCommit,
    GenerateCommitMessage, GeneratePullRequest, LatencyDto, ListModels, MemoryRepoMap,
    PullRequestSuggestionDto, RemoveProviderKey, RenderChatPrompt, ResolveAllConflicts,
    SaveChatPrompt, SuggestConflictResolution, TestConnection, UpdateAiPreferences,
};
use async_trait::async_trait;
use chrono::SecondsFormat;

use super::ports::{
    ChatIdGenerator, CommitContext, ConflictContext, ConflictContextSource, RepoTextSource,
    SecretStore, secret_key,
};
use crate::assistant::domain::{
    AgentAction, AiProviderConfig, AiSettingsState, Attachment, ChatHistoryState, CommitPrompt,
    ConflictPrompt, MEMORY_ATTACHMENT_LABEL, PromptBuilder, PromptLibrary, PromptMessage,
    PromptMessages, SavedConversation, SavedPrompt, agent_final_text, attachment_block,
    estimate_tokens, extract_findings, normalize_title, parse_agent_action,
    parse_commit_suggestion, parse_conflict_suggestion, parse_pull_request, provider_info,
    providers, render_template, validate_prompt,
};
use crate::memory::application::ports::{ContextFacade, InsightModel};
use crate::memory::application::{
    ContextRequest, render_bundle_for_chat, render_readme, render_repo_overview,
};
use crate::shared::ai::{
    AiCompletionPort, CompletionRequest, Prompt, ReasoningEffort, SecretsPolicy,
};
use crate::shared::{
    AppResult, Clock, Ctx, DocumentStore, DocumentStoreExt, DomainError, Handler, fail,
};
use crate::version_control::application::handlers::safe_diff_path;

/// Preferencias del asistente (sin claves).
pub type AiSettingsStore = dyn DocumentStore<AiSettingsState>;
/// Biblioteca de prompts (JSON local).
pub type ChatPromptStore = dyn DocumentStore<PromptLibrary>;
/// Historial de conversaciones (JSON local, sin claves).
pub type ChatHistoryStore = dyn DocumentStore<ChatHistoryState>;

/// Reloj monotónico en milisegundos (inyectado para medir latencias de forma determinista en tests).
pub type MonotonicMs = Arc<dyn Fn() -> u64 + Send + Sync>;

/// Proveedores disponibles indexados por tipo (añadir uno no modifica los existentes, constitución V-O).
pub struct AiProviderRegistry {
    providers: Vec<Arc<dyn AiCompletionPort>>,
}

impl AiProviderRegistry {
    pub fn new(providers: Vec<Arc<dyn AiCompletionPort>>) -> Self {
        Self { providers }
    }

    pub fn get(&self, kind: AiProviderKind) -> Option<Arc<dyn AiCompletionPort>> {
        self.providers.iter().find(|p| p.kind() == kind).cloned()
    }
}

async fn stored_key(secrets: &dyn SecretStore, kind: AiProviderKind) -> AppResult<Option<String>> {
    Ok(secrets
        .get(&secret_key(kind))
        .await?
        .filter(|k| !k.is_empty()))
}

struct ActiveProvider {
    port: Arc<dyn AiCompletionPort>,
    key: String,
    model: String,
}

/// Proveedor (activo o pedido) + modelo + clave, o `ai.not-configured` para que la UI abra el wizard (F-12.1).
async fn active_provider(
    store: &AiSettingsStore,
    secrets: &dyn SecretStore,
    registry: &AiProviderRegistry,
    kind: Option<AiProviderKind>,
) -> AppResult<ActiveProvider> {
    let settings = store.load().await?;
    let Some(kind) = kind.or(settings.active_provider) else {
        return fail(
            "ai.not-configured",
            "Configura un proveedor de IA para usar esta función",
        );
    };
    let info = provider_info(kind);
    match (registry.get(kind), stored_key(secrets, kind).await?) {
        (Some(port), Some(key)) => {
            let model = settings
                .models
                .get(&kind)
                .cloned()
                .unwrap_or_else(|| info.default_model.to_string());
            Ok(ActiveProvider { port, key, model })
        }
        _ => fail(
            "ai.not-configured",
            format!("Falta la clave API de {}", info.label),
        ),
    }
}

/// Dependencias comunes de los casos de uso que llaman al modelo activo.
#[derive(Clone)]
pub struct Completion {
    store: Arc<AiSettingsStore>,
    secrets: Arc<dyn SecretStore>,
    registry: Arc<AiProviderRegistry>,
}

impl Completion {
    pub fn new(
        store: Arc<AiSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        registry: Arc<AiProviderRegistry>,
    ) -> Self {
        Self {
            store,
            secrets,
            registry,
        }
    }

    pub async fn run(&self, prompt: Prompt, ctx: &Ctx) -> AppResult<String> {
        self.run_with_effort(prompt, ReasoningEffort::Auto, ctx)
            .await
    }

    /// Como `run`, fijando cuánto puede razonar el modelo.
    pub async fn run_with_effort(
        &self,
        prompt: Prompt,
        effort: ReasoningEffort,
        ctx: &Ctx,
    ) -> AppResult<String> {
        let active = self.active().await?;
        let req = CompletionRequest {
            model: active.model,
            system: prompt.system,
            messages: prompt.messages,
            max_tokens: prompt.max_tokens,
            effort,
        };
        active.port.complete(req, &active.key, ctx).await
    }

    /// #222: como `run`, devolviendo también el modelo que respondió (el informado por el proveedor o,
    /// si no lo dice, el configurado).
    pub async fn run_reporting(&self, prompt: Prompt, ctx: &Ctx) -> AppResult<ChatReplyDto> {
        let active = self.active().await?;
        let configured = active.model.clone();
        let req = CompletionRequest {
            model: active.model,
            system: prompt.system,
            messages: prompt.messages,
            max_tokens: prompt.max_tokens,
            effort: Default::default(),
        };
        let done = active
            .port
            .complete_reporting(req, &active.key, ctx)
            .await?;
        Ok(ChatReplyDto {
            findings: Vec::new(),
            text: done.text,
            model: done
                .model
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(configured),
        })
    }

    async fn active(&self) -> AppResult<ActiveProvider> {
        active_provider(
            self.store.as_ref(),
            self.secrets.as_ref(),
            &self.registry,
            None,
        )
        .await
    }

    /// Comprueba proveedor + clave sin llamar al modelo (para no leer archivos si no hay IA).
    pub async fn ensure_configured(&self) -> AppResult<()> {
        self.active().await.map(drop)
    }

    /// F-41.2: proveedor y modelo activos (nunca la clave), para estimar el coste antes de llamar.
    pub async fn describe(&self) -> AppResult<(String, String)> {
        let active = self.active().await?;
        Ok((
            provider_info(active.port.kind()).label.to_string(),
            active.model,
        ))
    }

    /// F-33.6: idioma en el que deben responder los modelos.
    pub async fn language(&self) -> AppResult<arka_contract::Language> {
        Ok(self.store.load().await?.language)
    }
}

/// El proveedor de IA activo (F-12) redacta las notas de commits de memoria (F-21.33).
#[async_trait]
impl InsightModel for Completion {
    async fn describe(&self) -> Option<(String, String)> {
        Completion::describe(self).await.ok()
    }
    async fn language(&self) -> arka_contract::Language {
        Completion::language(self)
            .await
            .unwrap_or(arka_contract::Language::Es)
    }
    async fn complete(&self, prompt: Prompt, ctx: &Ctx) -> AppResult<(String, String)> {
        let reply = self.run_reporting(prompt, &ctx.silent()).await?;
        Ok((reply.text, reply.model))
    }
}

// ─────────────── Queries ───────────────

/// F-12.1: estado de los proveedores (si tienen clave, nunca la clave).
pub struct AiSettingsQueryHandler {
    store: Arc<AiSettingsStore>,
    secrets: Arc<dyn SecretStore>,
}

impl AiSettingsQueryHandler {
    pub fn new(store: Arc<AiSettingsStore>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { store, secrets }
    }
}

#[async_trait]
impl Handler<AiSettings> for AiSettingsQueryHandler {
    async fn handle(&self, _p: AiSettings, _ctx: &Ctx) -> AppResult<AiSettingsDto> {
        let s = self.store.load().await?;
        let mut list = Vec::new();
        for info in providers() {
            list.push(AiProviderInfoDto {
                kind: info.kind,
                label: info.label.into(),
                recommended: info.recommended,
                default_model: info.default_model.into(),
                key_url: info.key_url.into(),
                key_prefix: info.key_prefix.into(),
                description: info.description.into(),
                // Sin llavero disponible (p. ej. Linux sin Secret Service) se muestra «sin configurar»
                // en vez de dejar la pantalla vacía; al guardar se explica el motivo.
                configured: matches!(
                    stored_key(self.secrets.as_ref(), info.kind).await,
                    Ok(Some(_))
                ),
                model: s.models.get(&info.kind).cloned(),
            });
        }
        Ok(AiSettingsDto {
            active_provider: s.active_provider,
            providers: list,
            language: s.language,
            conventional_commits: s.conventional_commits,
        })
    }
}

/// F-12.1: modelos del proveedor (sin clave, solo el modelo por defecto).
pub struct ListModelsHandler {
    secrets: Arc<dyn SecretStore>,
    registry: Arc<AiProviderRegistry>,
}

impl ListModelsHandler {
    pub fn new(secrets: Arc<dyn SecretStore>, registry: Arc<AiProviderRegistry>) -> Self {
        Self { secrets, registry }
    }
}

#[async_trait]
impl Handler<ListModels> for ListModelsHandler {
    async fn handle(&self, p: ListModels, _ctx: &Ctx) -> AppResult<Vec<AiModelDto>> {
        let Some(port) = self.registry.get(p.kind) else {
            return fail("ai.unknown-provider", "Proveedor no disponible");
        };
        match stored_key(self.secrets.as_ref(), p.kind).await? {
            Some(key) => port.list_models(&key).await,
            None => {
                let model = provider_info(p.kind).default_model.to_string();
                Ok(vec![AiModelDto {
                    id: model.clone(),
                    name: model,
                    context_length: None,
                }])
            }
        }
    }
}

/// F-12.2, F-12.6: título y descripción del commit a partir del diff staged, en streaming.
pub struct GenerateCommitMessageHandler {
    completion: Completion,
    source: Arc<dyn RepoTextSource>,
}

impl GenerateCommitMessageHandler {
    pub fn new(
        store: Arc<AiSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        registry: Arc<AiProviderRegistry>,
        source: Arc<dyn RepoTextSource>,
    ) -> Self {
        Self {
            completion: Completion {
                store,
                secrets,
                registry,
            },
            source,
        }
    }
}

#[async_trait]
impl Handler<GenerateCommitMessage> for GenerateCommitMessageHandler {
    async fn handle(&self, p: GenerateCommitMessage, ctx: &Ctx) -> AppResult<CommitSuggestionDto> {
        let diff = self.source.staged_diff(&p.repo).await?;
        if diff.trim().is_empty() {
            return fail(
                "ai.nothing-staged",
                "Añade cambios a staged para generar el mensaje",
            );
        }
        let settings = self.completion.store.load().await?;
        let prompt = PromptBuilder::commit_message(
            &diff,
            settings.language,
            settings.conventional_commits,
            None,
        );
        let text = self.completion.run(prompt, ctx).await?;
        let (summary, body) = parse_commit_suggestion(&text);
        if summary.is_empty() {
            return fail(
                "ai.empty-response",
                "La IA no devolvió un mensaje. Prueba de nuevo u otro modelo.",
            );
        }
        Ok(CommitSuggestionDto { summary, body })
    }
}

/// F-12.3: explica un commit en lenguaje llano, en streaming y sin modificar nada.
pub struct ExplainCommitHandler {
    completion: Completion,
    source: Arc<dyn RepoTextSource>,
}

impl ExplainCommitHandler {
    pub fn new(
        store: Arc<AiSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        registry: Arc<AiProviderRegistry>,
        source: Arc<dyn RepoTextSource>,
    ) -> Self {
        Self {
            completion: Completion {
                store,
                secrets,
                registry,
            },
            source,
        }
    }
}

#[async_trait]
impl Handler<ExplainCommit> for ExplainCommitHandler {
    async fn handle(&self, p: ExplainCommit, ctx: &Ctx) -> AppResult<String> {
        self.completion.ensure_configured().await?;
        let info: CommitContext = self.source.commit_context(&p.repo, &p.hash).await?;
        let diff = self.source.commit_patch(&p.repo, &p.hash).await?;
        let settings = self.completion.store.load().await?;
        let prompt = PromptBuilder::explain_commit(
            CommitPrompt {
                hash: &p.hash,
                summary: &info.summary,
                body: &info.body,
                author: &info.author,
                date: &info.date,
                files: &info.files,
                diff: &diff,
            },
            settings.language,
        );
        let text = self.completion.run(prompt, ctx).await?;
        if text.trim().is_empty() {
            return fail(
                "ai.empty-response",
                "La IA no devolvió una explicación. Prueba de nuevo u otro modelo.",
            );
        }
        Ok(text.trim().to_string())
    }
}

/// F-12.4: propone título y descripción de PR desde los commits de `base..head`.
pub struct GeneratePullRequestHandler {
    completion: Completion,
    source: Arc<dyn RepoTextSource>,
}

impl GeneratePullRequestHandler {
    pub fn new(
        store: Arc<AiSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        registry: Arc<AiProviderRegistry>,
        source: Arc<dyn RepoTextSource>,
    ) -> Self {
        Self {
            completion: Completion {
                store,
                secrets,
                registry,
            },
            source,
        }
    }
}

#[async_trait]
impl Handler<GeneratePullRequest> for GeneratePullRequestHandler {
    async fn handle(
        &self,
        p: GeneratePullRequest,
        ctx: &Ctx,
    ) -> AppResult<PullRequestSuggestionDto> {
        self.completion.ensure_configured().await?;
        let (base, head) = (p.base.trim(), p.head.trim());
        if base.is_empty() || head.is_empty() {
            return fail(
                "ai.branch-required",
                "Elige la rama base y la rama propuesta",
            );
        }
        if base == head {
            return fail(
                "ai.same-branches",
                "La rama base y la propuesta deben ser distintas",
            );
        }
        let commits = self.source.commits_between(&p.repo, base, head).await?;
        if commits.is_empty() {
            return fail(
                "ai.no-commits",
                format!("La rama {head} no tiene commits respecto a {base}"),
            );
        }
        let diff = self.source.branch_diff(&p.repo, base, head).await?;
        let settings = self.completion.store.load().await?;
        let prompt = PromptBuilder::pull_request(
            base,
            head,
            &commits,
            &diff,
            settings.language,
            settings.conventional_commits,
            None,
        );
        let text = self.completion.run(prompt, ctx).await?;
        let (title, body) = parse_pull_request(&text);
        if title.is_empty() {
            return fail(
                "ai.empty-response",
                "La IA no devolvió un título. Prueba de nuevo u otro modelo.",
            );
        }
        Ok(PullRequestSuggestionDto { title, body })
    }
}

/// Resuelve los chips de contexto en texto real del repositorio (F-12.7).
#[derive(Clone)]
struct ChatContextResolver {
    source: Arc<dyn RepoTextSource>,
}

impl ChatContextResolver {
    fn new(source: Arc<dyn RepoTextSource>) -> Self {
        Self { source }
    }

    async fn resolve(&self, repo: &str, a: &ChatAttachmentDto) -> AppResult<Attachment> {
        let reference = a.reference.as_deref();
        let (label, content) = match a.kind {
            ChatAttachmentKind::Staged => (
                "Cambios en staged".to_string(),
                self.source.staged_diff(repo).await?,
            ),
            ChatAttachmentKind::Unstaged => (
                "Cambios sin preparar".to_string(),
                self.source.unstaged_diff(repo).await?,
            ),
            ChatAttachmentKind::Commit => {
                let hash = reference.filter(|r| !r.trim().is_empty()).unwrap_or("HEAD");
                (
                    format!("Commit {}", hash.chars().take(7).collect::<String>()),
                    self.source.commit_patch(repo, hash).await?,
                )
            }
            ChatAttachmentKind::Branch => {
                let range = reference
                    .filter(|r| !r.trim().is_empty())
                    .unwrap_or("HEAD...HEAD");
                let (base, head) = range
                    .split_once("...")
                    .or_else(|| range.split_once(".."))
                    .unwrap_or((range, "HEAD"));
                let (base, head) = (base.trim(), head.trim());
                (
                    format!("Rama {base}...{head}"),
                    self.source.branch_diff(repo, base, head).await?,
                )
            }
            ChatAttachmentKind::File => {
                let path = reference.unwrap_or_default();
                let body = self.source.file_content(repo, path).await?;
                (format!("Archivo {path}"), body)
            }
            ChatAttachmentKind::PullRequest => {
                let number = reference.and_then(|r| r.trim().parse::<u32>().ok());
                let label = number.map_or_else(
                    || "Pull request actual".to_string(),
                    |n| format!("Pull request #{n}"),
                );
                // Sin `gh`/sesión el chat sigue funcionando: se explica en el contexto.
                let content = match self.source.pull_request_text(repo, number).await {
                    Ok(text) => text,
                    Err(e) if e.code.starts_with("gh.") => {
                        format!("No se pudo cargar la pull request: {}", e.message)
                    }
                    Err(e) => return Err(e),
                };
                (label, content)
            }
            ChatAttachmentKind::Memory => {
                return fail(
                    "ai.memory-automatic",
                    "El contexto de memoria se añade automáticamente; no es un adjunto manual",
                );
            }
            ChatAttachmentKind::Conflicts => {
                let files = self.source.conflicted_files(repo).await?;
                let content = if files.is_empty() {
                    "No hay conflictos abiertos.".to_string()
                } else {
                    let mut blocks = Vec::new();
                    for path in files {
                        let body = self.source.file_content(repo, &path).await?;
                        blocks.push(format!("### {path}\n\n{body}"));
                    }
                    blocks.join("\n\n")
                };
                ("Conflictos abiertos".to_string(), content)
            }
        };
        Ok(Attachment { label, content })
    }

    async fn resolve_all(
        &self,
        repo: &str,
        attachments: &[ChatAttachmentDto],
    ) -> AppResult<Vec<Attachment>> {
        let mut resolved = Vec::new();
        for a in attachments {
            resolved.push(self.resolve(repo, a).await?);
        }
        Ok(resolved)
    }
}

fn repo_name(repo: Option<&str>) -> Option<&str> {
    repo.and_then(|r| r.rsplit(['/', '\\']).next())
}

/// Límites del contexto automático de cambios pendientes (F-12.7).
const PENDING_DIFF_MAX_CHARS: usize = 40_000;
const PENDING_DIFF_MAX_LINES: usize = 1_500;
const PENDING_UNTRACKED_FILES: usize = 5;
const PENDING_UNTRACKED_MAX_CHARS: usize = 6_000;

/// Límites del `git status` adjunto: un directorio sin ignorar no debe inundar cada turno.
const PENDING_STATUS_MAX_LINES: usize = 300;
const PENDING_STATUS_MAX_CHARS: usize = 12_000;

/// Palabras o frases clave de F-12.7. Un `*` final permite prefijo en esa palabra
/// (`cambio*` → «cambios»); sin él, la palabra debe coincidir entera (`diff` ≠ «difference»).
const PENDING_CHANGES_KEYWORDS: &[&str] = &[
    "cambio*",
    "pendiente*",
    "sin commit*",
    "commitear",
    "modificad*",
    "stage*",
    "staging",
    "diff",
    "diffs",
    "git status",
    "working tree",
    "árbol de trabajo",
    "change",
    "changes",
    "changed",
    "uncommitted",
    "pending",
    "modified",
    "mensaje* de commit",
    "commit message*",
];

/// F-12.7: ¿la pregunta trata sobre el estado de trabajo (cambios sin commitear)?
///
/// Se compara por palabra (o prefijo de palabra), nunca por subcadena: «exchange», «changelog»
/// o «intercambio» no deben adjuntar el estado de trabajo.
fn asks_about_pending_changes(question: &str) -> bool {
    let text = question.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    PENDING_CHANGES_KEYWORDS
        .iter()
        .any(|k| phrase_matches(&words, k))
}

/// ¿Aparece la frase como secuencia de palabras? Un `*` en una palabra admite prefijo.
fn phrase_matches(words: &[&str], phrase: &str) -> bool {
    let pattern: Vec<&str> = phrase.split(' ').collect();
    words.windows(pattern.len()).any(|window| {
        window
            .iter()
            .zip(&pattern)
            .all(|(word, p)| match p.strip_suffix('*') {
                Some(prefix) => word.starts_with(prefix),
                None => word == p,
            })
    })
}

/// Rutas `a/…` y `b/…` de una cabecera `diff --git` (con o sin comillas).
fn diff_header_paths(header: &str) -> Vec<String> {
    let rest = header.trim_start_matches("diff --git ").trim();
    let unquote = |p: &str| {
        let p = p.trim().trim_matches('"');
        p.strip_prefix("a/")
            .or_else(|| p.strip_prefix("b/"))
            .unwrap_or(p)
            .to_string()
    };
    let split = rest
        .find(" \"b/")
        .or_else(|| rest.find(" b/"))
        .map(|i| (&rest[..i], &rest[i + 1..]));
    match split {
        Some((a, b)) => vec![unquote(a), unquote(b)],
        None => vec![unquote(rest)],
    }
}

/// Quita de un diff unificado los bloques (`diff --git a/… b/…`) de rutas que la política de
/// secretos deniega. Devuelve el diff restante y las rutas excluidas (para avisar, nunca en silencio).
fn filter_denied_diff(diff: &str, policy: &SecretsPolicy) -> (String, Vec<String>) {
    let mut kept = String::with_capacity(diff.len());
    let mut denied: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in diff.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            let paths = diff_header_paths(line);
            skipping = paths.iter().any(|p| policy.is_denied_path(p))
                // Conservador: si la cabecera es ambigua, se evalúa también entera.
                || policy.is_denied_path(line.trim_start_matches("diff --git ").trim());
            if skipping {
                let shown = paths.last().cloned().unwrap_or_default();
                if !denied.contains(&shown) {
                    denied.push(shown);
                }
            }
        }
        if !skipping {
            kept.push_str(line);
        }
    }
    (kept, denied)
}

/// F-12.7: estado de trabajo real (status + diffs + archivos nuevos), leído en vivo de git.
///
/// No depende de la memoria: el índice puede estar desactualizado (`stale`/`dirty`).
async fn pending_changes_attachment(
    source: &dyn RepoTextSource,
    repo: &str,
    policy: &SecretsPolicy,
) -> AppResult<Attachment> {
    let status = source.working_tree_status(repo).await?;
    let entries: Vec<&str> = status
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with("##"))
        .collect();
    if entries.is_empty() {
        return Ok(Attachment {
            label: "Cambios pendientes · ninguno".into(),
            content: format!(
                "git status:\n{}\n\nEl árbol de trabajo está limpio: no hay cambios pendientes de commit.",
                status.trim()
            ),
        });
    }
    let staged = source.staged_diff(repo).await?;
    let unstaged = source.unstaged_diff(repo).await?;
    // Se adjuntan sin que el usuario los elija: nunca se leen rutas sensibles y se redacta el resto.
    let (status_text, _) = clip_text(
        status.trim(),
        PENDING_STATUS_MAX_LINES,
        PENDING_STATUS_MAX_CHARS,
    );
    let mut sections = vec![format!("git status --short --branch:\n{status_text}")];
    let mut denied: Vec<String> = Vec::new();
    for (title, diff) in [
        ("Cambios preparados (git diff --cached)", staged),
        ("Cambios sin preparar (git diff)", unstaged),
    ] {
        let (diff, excluded) = filter_denied_diff(&diff, policy);
        for path in excluded {
            if !denied.contains(&path) {
                denied.push(path);
            }
        }
        if !diff.trim().is_empty() {
            let diff = policy.scrub(&diff).text;
            let (diff, _) = clip_text(&diff, PENDING_DIFF_MAX_LINES, PENDING_DIFF_MAX_CHARS);
            sections.push(format!("{title}:\n```diff\n{diff}\n```"));
        }
    }
    let untracked: Vec<&str> = entries
        .iter()
        .filter_map(|l| l.strip_prefix("?? "))
        .map(|p| p.trim().trim_matches('"'))
        .collect();
    // `--untracked-files=normal`: los directorios nuevos salen como `dir/` y no se leen.
    let (new_dirs, untracked): (Vec<&str>, Vec<&str>) =
        untracked.into_iter().partition(|p| p.ends_with('/'));
    let (denied_new, untracked): (Vec<&str>, Vec<&str>) = untracked
        .into_iter()
        .partition(|p| policy.is_denied_path(p));
    for path in denied_new {
        if !denied.iter().any(|d| d == path) {
            denied.push(path.to_string());
        }
    }
    if !denied.is_empty() {
        sections.push(format!(
            "(contenido excluido por la política de secretos: {})",
            denied.join(", ")
        ));
    }
    if !new_dirs.is_empty() {
        let shown: Vec<&str> = new_dirs.iter().take(20).copied().collect();
        sections.push(format!(
            "(directorio(s) nuevo(s) sin seguimiento, contenido no incluido: {}{})",
            shown.join(", "),
            if new_dirs.len() > shown.len() {
                ", …"
            } else {
                ""
            }
        ));
    }
    for path in untracked.iter().take(PENDING_UNTRACKED_FILES) {
        if let Ok(body) = source.file_content(repo, path).await {
            let body = policy.scrub(&body).text;
            let (body, _) = clip_text(&body, 200, PENDING_UNTRACKED_MAX_CHARS);
            sections.push(format!(
                "Archivo nuevo sin seguimiento {path}:\n```\n{body}\n```"
            ));
        }
    }
    if untracked.len() > PENDING_UNTRACKED_FILES {
        sections.push(format!(
            "(+{} archivo(s) nuevo(s) más sin incluir)",
            untracked.len() - PENDING_UNTRACKED_FILES
        ));
    }
    Ok(Attachment {
        label: format!("Cambios pendientes · {} archivo(s)", entries.len()),
        content: sections.join("\n\n"),
    })
}

/// F-12.7: añade los cambios pendientes si la pregunta los pide y no hay ya un chip de diff.
async fn auto_pending_changes(
    source: &dyn RepoTextSource,
    repo: &str,
    question: &str,
    attachments: &[ChatAttachmentDto],
    policy: &SecretsPolicy,
) -> AppResult<Option<Attachment>> {
    let has_diff_chip = attachments.iter().any(|a| {
        matches!(
            a.kind,
            ChatAttachmentKind::Staged | ChatAttachmentKind::Unstaged
        )
    });
    if has_diff_chip || !asks_about_pending_changes(question) {
        return Ok(None);
    }
    pending_changes_attachment(source, repo, policy)
        .await
        .map(Some)
}

/// Presupuesto acotado del contexto automático de memoria por mensaje de chat.
const CHAT_MEMORY_BUDGET_BYTES: u64 = 12_000;

/// #130: intención aproximada para el compilador de contexto del chat interno.
fn chat_memory_intent(task: &str) -> ContextIntentDto {
    let text = task.to_ascii_lowercase();
    if ["revisa", "review", "revisión", "audita"]
        .iter()
        .any(|k| text.contains(k))
    {
        ContextIntentDto::Review
    } else if ["error", "falla", "fallo", "bug", "diagn", "rompe", "roto"]
        .iter()
        .any(|k| text.contains(k))
    {
        ContextIntentDto::Diagnose
    } else if ["por qué", "porque", "explica", "decisi", "motivo"]
        .iter()
        .any(|k| text.contains(k))
    {
        ContextIntentDto::Explain
    } else {
        ContextIntentDto::Implement
    }
}

/// Presupuesto del repo map que acompaña a cada mensaje (módulos, símbolos centrales, entradas).
const CHAT_REPO_MAP_BUDGET_BYTES: u64 = 5_000;
/// Máximo del README adjunto; si se recorta, el texto lo indica.
const CHAT_README_MAX_BYTES: usize = 3_000;
const README_CANDIDATES: [&str; 3] = ["README.md", "readme.md", "README"];

/// #130/#221: recupera la memoria del repo para el chat interno: mapa del repositorio, README y los
/// extractos que encajan con la pregunta.
///
/// Es el mismo `MemoryService` que usa MCP, pero llamado en proceso: no requiere servidor,
/// token ni configuración MCP. Si no hay índice, falla o está vacío, el chat sigue sin él.
/// Antes solo se adjuntaban los extractos de la búsqueda: una pregunta general («¿de qué va el
/// proyecto?») no coincide con ningún símbolo y el modelo recibía un contexto vacío.
pub(crate) async fn chat_memory_attachment(
    memory: &dyn ContextFacade,
    source: Option<&dyn RepoTextSource>,
    repo: &str,
    task: &str,
) -> Option<Attachment> {
    let task = if task.trim().is_empty() {
        "resumen del repositorio"
    } else {
        task.trim()
    };
    let bundle = memory
        .get_context(ContextRequest {
            repo: repo.to_string(),
            task: task.to_string(),
            intent: chat_memory_intent(task),
            scope: ContextScopeDto::Repo,
            budget_bytes: CHAT_MEMORY_BUDGET_BYTES,
            client: None,
            symbol: None,
        })
        .await
        .ok();
    let map = memory
        .repo_map(&MemoryRepoMap {
            repo: repo.to_string(),
            budget_bytes: CHAT_REPO_MAP_BUDGET_BYTES,
            cursor: None,
            client: None,
        })
        .await
        .ok()
        .filter(|m| m.indexed_rev.is_some());
    let indexed = map.is_some()
        || bundle
            .as_ref()
            .is_some_and(|b| b.indexed_rev.is_some() || !b.fragments.is_empty());
    if !indexed {
        return None;
    }
    let mut sections = Vec::new();
    if let Some(map) = &map {
        sections.push(render_repo_overview(map));
    }
    if let Some(source) = source {
        for path in README_CANDIDATES {
            if let Ok(text) = source.file_content(repo, path).await
                && !text.trim().is_empty()
            {
                sections.push(render_readme(path, &text, CHAT_README_MAX_BYTES));
                break;
            }
        }
    }
    let fragments = bundle.as_ref().map_or(0, |b| b.fragments.len());
    if let Some(bundle) = &bundle {
        sections.push(render_bundle_for_chat(bundle, task));
    }
    Some(Attachment {
        label: format!("{MEMORY_ATTACHMENT_LABEL} · mapa, README y {fragments} extracto(s)"),
        content: sections.join("\n"),
    })
}

/// F-12.7: chat sobre el repo con contexto adjunto, en streaming.
pub struct ChatHandler {
    completion: Completion,
    context: ChatContextResolver,
    source: Arc<dyn RepoTextSource>,
    memory: Option<Arc<dyn ContextFacade>>,
    policy: SecretsPolicy,
}

impl ChatHandler {
    pub fn new(
        store: Arc<AiSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        registry: Arc<AiProviderRegistry>,
        source: Arc<dyn RepoTextSource>,
    ) -> Self {
        Self {
            completion: Completion {
                store,
                secrets,
                registry,
            },
            context: ChatContextResolver::new(source.clone()),
            source,
            memory: None,
            policy: SecretsPolicy::default(),
        }
    }

    /// #130: conecta el índice de memoria interno; no pasa por MCP.
    pub fn with_memory(mut self, memory: Arc<dyn ContextFacade>) -> Self {
        self.memory = Some(memory);
        self
    }

    /// Política de secretos con el home real: redacta `$HOME` en los cambios pendientes.
    pub fn with_secrets_policy(mut self, policy: SecretsPolicy) -> Self {
        self.policy = policy;
        self
    }
}

#[async_trait]
impl Handler<Chat> for ChatHandler {
    async fn handle(&self, p: Chat, ctx: &Ctx) -> AppResult<ChatReplyDto> {
        if p.messages.last().is_none_or(|m| m.role != ChatRole::User) {
            return fail("ai.invalid-chat", "Escribe un mensaje");
        }
        let question = p
            .messages
            .last()
            .map(|m| m.content.clone())
            .unwrap_or_default();
        // #392: «Explicar con IA» lleva siempre el commit como contexto adjunto.
        let mut requested = p.attachments.clone();
        if let Some(ChatIntentDto::ExplainCommit { hash }) = &p.intent
            && !requested.iter().any(|a| {
                a.kind == ChatAttachmentKind::Commit
                    && a.reference.as_deref() == Some(hash.as_str())
            })
        {
            requested.push(ChatAttachmentDto {
                kind: ChatAttachmentKind::Commit,
                reference: Some(hash.clone()),
            });
        }
        let mut attachments = match &p.repo {
            Some(repo) => self.context.resolve_all(repo, &requested).await?,
            None => Vec::new(),
        };
        if let Some(repo) = p.repo.as_deref()
            && let Some(pending) = auto_pending_changes(
                self.context.source.as_ref(),
                repo,
                &question,
                &requested,
                &self.policy,
            )
            .await?
        {
            attachments.push(pending);
        }
        if let (Some(memory), Some(repo)) = (self.memory.as_deref(), p.repo.as_deref())
            && let Some(memory) =
                chat_memory_attachment(memory, Some(self.source.as_ref()), repo, &question).await
        {
            attachments.push(memory);
        }
        let messages = p
            .messages
            .into_iter()
            .map(|m| PromptMessage {
                role: m.role,
                content: m.content,
            })
            .collect();
        let mut reply = self
            .completion
            .run_reporting(
                PromptBuilder::chat_with_intent(
                    repo_name(p.repo.as_deref()),
                    messages,
                    &attachments,
                    p.intent.as_ref(),
                ),
                ctx,
            )
            .await?;
        // #392: el bloque de hallazgos nunca llega como texto; solo validado y estructurado.
        let (text, findings) = extract_findings(&reply.text);
        reply.text = text;
        reply.findings = findings;
        Ok(reply)
    }
}

// ─────────────── F-22.1/F-22.2 · Agente interno de solo lectura ───────────────

/// Resultado interno de una herramienta.
struct ToolOutput {
    text: String,
    summary: String,
    citations: Vec<String>,
    confidence: ConfidenceDto,
    status: AgentStepStatusDto,
}

/// #225: «sin resultados» cuando la herramienta funciona pero no encuentra nada.
fn found(n: usize) -> AgentStepStatusDto {
    if n == 0 {
        AgentStepStatusDto::Empty
    } else {
        AgentStepStatusDto::Ok
    }
}

/// #224: objetivo legible de una herramienta (lo que se busca, se lee o se consulta).
fn agent_tool_target(name: &str, args: &serde_json::Value) -> Option<String> {
    match name {
        "search" => agent_arg(args, &["query", "q"]),
        "context" => agent_arg(args, &["task", "query"]),
        "read_file" => agent_arg(args, &["path", "file"]),
        "git" => {
            let kind = agent_arg(args, &["kind", "type"]).unwrap_or_else(|| "status".into());
            match agent_arg(args, &["value", "hash", "path"]) {
                Some(value) => Some(format!("{kind} {value}")),
                None => Some(kind),
            }
        }
        "history" => agent_arg(args, &["symbol", "topic", "path"]),
        _ => None,
    }
}

/// #224: el progreso viaja como JSON por el canal del stream.
fn emit_progress(ctx: &Ctx, progress: &AgentProgressDto) {
    if let Ok(json) = serde_json::to_string(progress) {
        ctx.emit(json);
    }
}

fn agent_arg(args: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| args.get(*k).and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn agent_intent(value: Option<String>, task: &str) -> ContextIntentDto {
    match value.as_deref().unwrap_or("") {
        "review" => ContextIntentDto::Review,
        "diagnose" => ContextIntentDto::Diagnose,
        "explain" => ContextIntentDto::Explain,
        "implement" => ContextIntentDto::Implement,
        _ => chat_memory_intent(task),
    }
}

fn clip_text(text: &str, max_lines: usize, max_chars: usize) -> (String, bool) {
    let mut out = String::new();
    let mut truncated = false;
    for (i, line) in text.lines().enumerate() {
        if i >= max_lines || out.len() + line.len() > max_chars {
            truncated = true;
            break;
        }
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line);
    }
    if truncated {
        out.push_str("\n[truncado]");
    }
    (out, truncated)
}

fn citations_in(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let idx = line.find(".rs:")?;
            let start = line[..idx]
                .rfind(|c: char| c.is_whitespace())
                .map(|i| i + 1)
                .unwrap_or(0);
            let tail = &line[start..];
            let end = tail.find([' ', ')', ',', '`']).unwrap_or(tail.len());
            Some(tail[..end].to_string())
        })
        .take(8)
        .collect()
}

fn agent_system(mode: AgentModeDto) -> String {
    let plan_rules = if mode == AgentModeDto::Plan {
        "Cuando termines, `final` debe ser un plan Markdown completo con: \
         # Plan, ## Evidencia revisada, ## Archivos y símbolos, ## Pasos, ## Tests existentes y faltantes, \
         ## Riesgos y decisiones, ## Criterios de aceptación. Cada afirmación relevante debe llevar una cita \
         `ruta:líneas@rev` o marcarse como inferencia. Si falta evidencia, dilo en el plan y no inventes."
    } else {
        "Cuando termines, `final` debe responder la pregunta citando la evidencia encontrada."
    };
    format!(
        "Eres Arka Agent, un agente interno de SOLO LECTURA dentro de un cliente git. \
         Debes investigar antes de responder. No puedes escribir archivos, cambiar ramas, hacer commit/push ni ejecutar comandos.\n\n\
         Herramientas disponibles (responde SOLO con un objeto JSON, sin markdown alrededor):\n\
         - {{\"tool\":\"repo_map\",\"args\":{{}}}}: mapa de módulos y símbolos centrales.\n\
         - {{\"tool\":\"search\",\"args\":{{\"query\":\"texto\"}}}}: busca símbolos con consumidores/tests.\n\
         - {{\"tool\":\"context\",\"args\":{{\"task\":\"...\",\"intent\":\"implement|review|diagnose|explain\"}}}}: bundle citado de memoria.\n\
         - {{\"tool\":\"read_file\",\"args\":{{\"path\":\"src/a.rs\"}}}}: lee un extracto acotado y redactado.\n\
         - {{\"tool\":\"git\",\"args\":{{\"kind\":\"status|recent|staged|unstaged|commit\",\"value\":\"...\"}}}}: estado local de Git. \
           `status` devuelve git status (incluidos archivos nuevos sin seguimiento) más los diffs staged y sin preparar: úsalo primero para revisar cambios pendientes.\n\
         - {{\"tool\":\"history\",\"args\":{{\"kind\":\"symbol|decision\",\"path\":\"...\",\"symbol\":\"...\",\"topic\":\"...\"}}}}.\n\
         Cuando tengas evidencia suficiente responde {{\"final\":\"texto final en el idioma del usuario\"}}.\n\
         No inventes hechos: si una búsqueda no encuentra consumidores o tests, trátalo como hecho negativo.\n\
         {plan_rules}"
    )
}

fn format_repo_map(map: &arka_contract::RepoMapDto) -> String {
    let mut out = format!(
        "repo_map rev={} stale={} truncated={}\n",
        map.indexed_rev.as_deref().unwrap_or("—"),
        map.stale,
        map.truncated
    );
    for m in map.modules.iter().take(20) {
        out.push_str(&format!(
            "- módulo {} ({} símbolos, {} tests, centralidad {})\n",
            m.name, m.symbols, m.tests, m.centrality
        ));
    }
    for s in map.central_symbols.iter().take(30) {
        out.push_str(&format!(
            "- {} {} {}:{} [{}]\n",
            s.kind, s.name, s.path, s.line, s.id
        ));
    }
    for f in &map.negative_facts {
        out.push_str(&format!("- hecho negativo: {f}\n"));
    }
    out
}

fn format_search(result: &arka_contract::MemorySearchDto) -> String {
    let mut out = format!(
        "search total={} stale={} truncated={}\n",
        result.total, result.stale, result.truncated
    );
    for s in &result.results {
        out.push_str(&format!(
            "- {} {} {}:{}-{} [{}] consumidores={} tests={}\n",
            s.kind, s.name, s.path, s.start_line, s.end_line, s.id, s.consumers, s.tests
        ));
    }
    out
}

/// Llamada a herramienta tal como la repite el historial del agente. Se serializa con
/// `serde_json` para que un nombre con comillas o barras no rompa el JSON (#415).
fn tool_call_json(name: &str, args: &serde_json::Value) -> String {
    serde_json::json!({ "tool": name, "args": args }).to_string()
}

async fn run_agent_tool(
    name: &str,
    args: &serde_json::Value,
    repo: &str,
    task: &str,
    memory: &dyn ContextFacade,
    source: &dyn RepoTextSource,
    policy: &SecretsPolicy,
) -> AppResult<ToolOutput> {
    match name {
        "repo_map" => {
            let map = memory
                .repo_map(&MemoryRepoMap {
                    repo: repo.to_string(),
                    budget_bytes: 16_000,
                    cursor: None,
                    client: None,
                })
                .await?;
            let text = format_repo_map(&map);
            Ok(ToolOutput {
                citations: citations_in(&text),
                summary: format!("repo map: {} módulos", map.modules.len()),
                status: found(map.modules.len() + map.central_symbols.len()),
                text,
                confidence: ConfidenceDto::Extracted,
            })
        }
        "search" => {
            let query = agent_arg(args, &["query", "q"]).unwrap_or_else(|| task.to_string());
            let result = memory.search(repo, &query, 20).await?;
            let text = format_search(&result);
            Ok(ToolOutput {
                citations: citations_in(&text),
                summary: format!("búsqueda `{query}`: {} resultados", result.results.len()),
                status: found(result.results.len()),
                text,
                confidence: if result.stale {
                    ConfidenceDto::Inferred
                } else {
                    ConfidenceDto::Extracted
                },
            })
        }
        "context" => {
            let subtask = agent_arg(args, &["task", "query"]).unwrap_or_else(|| task.to_string());
            let intent = agent_intent(agent_arg(args, &["intent"]), &subtask);
            let bundle = memory
                .get_context(ContextRequest {
                    repo: repo.to_string(),
                    task: subtask.clone(),
                    intent,
                    scope: ContextScopeDto::Repo,
                    budget_bytes: 12_000,
                    client: None,
                    symbol: agent_arg(args, &["symbol"]),
                })
                .await?;
            let text = render_bundle_for_chat(&bundle, &subtask);
            let citations = bundle
                .fragments
                .iter()
                .map(|f| f.citation.clone())
                .collect::<Vec<_>>();
            Ok(ToolOutput {
                summary: format!("contexto `{subtask}`: {} extractos", bundle.fragments.len()),
                status: found(bundle.fragments.len()),
                text,
                citations,
                confidence: if bundle.stale {
                    ConfidenceDto::Inferred
                } else {
                    ConfidenceDto::Extracted
                },
            })
        }
        "read_file" => {
            let path = agent_arg(args, &["path", "file"])
                .ok_or_else(|| DomainError::new("agent.invalid-tool", "read_file requiere path"))?;
            if policy.is_denied_path(&path) {
                return fail(
                    "agent.denied-path",
                    "El archivo está excluido por la política de secretos",
                );
            }
            let raw = source.file_content(repo, &path).await?;
            let clean = policy.scrub(&raw).text;
            let (text, truncated) = clip_text(&clean, 240, 16_000);
            let text = format!(
                "read_file {path}{}\n```\n{text}\n```",
                if truncated { " (truncado)" } else { "" }
            );
            Ok(ToolOutput {
                summary: format!(
                    "lectura `{path}`{truncated_marker}",
                    truncated_marker = if truncated { " (truncada)" } else { "" }
                ),
                citations: vec![path.clone()],
                status: AgentStepStatusDto::Ok,
                text,
                confidence: ConfidenceDto::Extracted,
            })
        }
        "git" => {
            let kind = agent_arg(args, &["kind", "type"]).unwrap_or_else(|| "status".into());
            let value = agent_arg(args, &["value", "hash", "path"]).unwrap_or_default();
            let (raw, max_lines, max_chars) = match kind.as_str() {
                "staged" => (source.staged_diff(repo).await?, 300, 18_000),
                "unstaged" => (source.unstaged_diff(repo).await?, 300, 18_000),
                "commit" => (source.commit_patch(repo, &value).await?, 300, 18_000),
                "recent" => (source.recent_commits(repo).await?, 300, 18_000),
                "branch" => (source.branch_diff(repo, "HEAD", &value).await?, 300, 18_000),
                // `status`/`diff`/otros: estado completo, incluidos los archivos sin seguimiento.
                _ => (
                    pending_changes_attachment(source, repo, policy)
                        .await?
                        .content,
                    800,
                    40_000,
                ),
            };
            // Los diffs no pasan rutas sensibles (el estado completo ya viene filtrado).
            let raw = if matches!(kind.as_str(), "staged" | "unstaged" | "commit" | "branch") {
                let (kept, denied) = filter_denied_diff(&raw, policy);
                if denied.is_empty() {
                    kept
                } else {
                    format!(
                        "(contenido excluido por la política de secretos: {})\n{kept}",
                        denied.join(", ")
                    )
                }
            } else {
                raw
            };
            let clean = policy.scrub(&raw).text;
            let (text, truncated) = clip_text(&clean, max_lines, max_chars);
            Ok(ToolOutput {
                summary: format!(
                    "git `{kind}`{truncated_marker}",
                    truncated_marker = if truncated { " (truncado)" } else { "" }
                ),
                citations: Vec::new(),
                status: found(text.trim().len()),
                text: format!("git {kind}\n{text}"),
                confidence: ConfidenceDto::Extracted,
            })
        }
        "history" => {
            let kind = agent_arg(args, &["kind"]).unwrap_or_else(|| "symbol".into());
            if kind == "decision" {
                let topic = agent_arg(args, &["topic"]).unwrap_or_else(|| task.to_string());
                let dto = memory.explain(repo, &topic).await?;
                let text = format!(
                    "{}\nDocumentado: {}\nEvidencia: {:?}",
                    dto.explanation, dto.documented, dto.evidence
                );
                Ok(ToolOutput {
                    summary: format!("decisión `{topic}`"),
                    status: AgentStepStatusDto::Ok,
                    citations: dto.evidence.iter().map(|e| e.reference.clone()).collect(),
                    text,
                    confidence: if dto.documented {
                        ConfidenceDto::Extracted
                    } else {
                        ConfidenceDto::Inferred
                    },
                })
            } else {
                let path = agent_arg(args, &["path"]).unwrap_or_default();
                let symbol = agent_arg(args, &["symbol"]).unwrap_or_default();
                let dto = memory.symbol_evolution(repo, &path, &symbol, 20).await?;
                let text = format!(
                    "evolución de {symbol} en {path}: {} pasos; incierto={}; nota={:?}",
                    dto.steps.len(),
                    dto.uncertain,
                    dto.note
                );
                Ok(ToolOutput {
                    summary: format!("historia de `{symbol}`"),
                    status: found(dto.steps.len()),
                    citations: vec![path.clone()],
                    text,
                    confidence: if dto.uncertain {
                        ConfidenceDto::Ambiguous
                    } else {
                        ConfidenceDto::Extracted
                    },
                })
            }
        }
        other => fail(
            "agent.unknown-tool",
            format!("Herramienta desconocida: {other}"),
        ),
    }
}

/// F-22.1/F-22.2: bucle de investigación en solo lectura.
pub struct AgentRunHandler {
    completion: Completion,
    memory: Arc<dyn ContextFacade>,
    source: Arc<dyn RepoTextSource>,
    policy: SecretsPolicy,
}

impl AgentRunHandler {
    pub fn new(
        completion: Completion,
        memory: Arc<dyn ContextFacade>,
        source: Arc<dyn RepoTextSource>,
    ) -> Self {
        Self {
            completion,
            memory,
            source,
            policy: SecretsPolicy::default(),
        }
    }

    /// Política de secretos con el home real para lo que leen las herramientas.
    pub fn with_secrets_policy(mut self, policy: SecretsPolicy) -> Self {
        self.policy = policy;
        self
    }

    async fn final_without_tools(
        &self,
        mode: AgentModeDto,
        mut messages: PromptMessages,
        ctx: &Ctx,
    ) -> AppResult<String> {
        Arc::make_mut(&mut messages).push(PromptMessage {
            role: ChatRole::User,
            content: "Se agotaron los pasos o el presupuesto. Responde ahora con la evidencia reunida; si no alcanza, dilo explícitamente."
                .into(),
        });
        let prompt = Prompt {
            system: agent_system(mode),
            messages,
            max_tokens: 4096,
        };
        self.completion.run(prompt, ctx).await
    }
}

#[async_trait]
impl Handler<AgentRun> for AgentRunHandler {
    async fn handle(&self, p: AgentRun, ctx: &Ctx) -> AppResult<AgentRunDto> {
        if p.task.trim().is_empty() {
            return fail("agent.empty-task", "Escribe una tarea para el agente");
        }
        self.completion.ensure_configured().await?;
        let status = self.memory.status(&p.repo, ctx).await.ok();
        let mut steps = Vec::new();
        let mut messages: PromptMessages = Arc::new(vec![PromptMessage {
            role: ChatRole::User,
            content: p.task.clone(),
        }]);
        let mut total_bytes = 0u64;
        let mut truncated = false;
        let max_steps = p.max_steps.clamp(1, 16);
        let budget = p.budget_bytes.clamp(4_000, 200_000);
        let mut answer = None;

        // #224: el texto del modelo no se retransmite; solo el progreso de la investigación.
        let model_ctx = ctx.silent();
        for _ in 0..max_steps {
            if ctx.is_cancelled() {
                return fail("agent.cancelled", "Investigación cancelada");
            }
            let index = steps.len() as u32;
            emit_progress(ctx, &AgentProgressDto::Thinking { index });
            let prompt = Prompt {
                system: agent_system(p.mode),
                messages: Arc::clone(&messages),
                max_tokens: 4096,
            };
            let raw = self.completion.run(prompt, &model_ctx).await?;
            let action = parse_agent_action(&raw)
                .unwrap_or_else(|| AgentAction::Final(agent_final_text(&raw)));
            match action {
                AgentAction::Final(text) => {
                    answer = Some(text.trim().to_string());
                    break;
                }
                AgentAction::Tool { name, args } => {
                    let target = agent_tool_target(&name, &args);
                    emit_progress(
                        ctx,
                        &AgentProgressDto::Tool {
                            index,
                            tool: name.clone(),
                            target: target.clone(),
                        },
                    );
                    let output = match run_agent_tool(
                        &name,
                        &args,
                        &p.repo,
                        &p.task,
                        self.memory.as_ref(),
                        self.source.as_ref(),
                        &self.policy,
                    )
                    .await
                    {
                        Ok(output) => output,
                        Err(e) => ToolOutput {
                            text: format!("ERROR de herramienta {}: {}", name, e.message),
                            summary: format!("{name}: error"),
                            citations: Vec::new(),
                            confidence: ConfidenceDto::Ambiguous,
                            status: AgentStepStatusDto::Error,
                        },
                    };
                    total_bytes = total_bytes.saturating_add(output.text.len() as u64);
                    if total_bytes > budget {
                        truncated = true;
                    }
                    let step = AgentStepDto {
                        tool: name.clone(),
                        detail: output.summary.clone(),
                        citations: output.citations.clone(),
                        confidence: output.confidence,
                        status: output.status,
                        target,
                    };
                    emit_progress(
                        ctx,
                        &AgentProgressDto::Done {
                            index,
                            step: step.clone(),
                        },
                    );
                    steps.push(step);
                    let history = Arc::make_mut(&mut messages);
                    history.push(PromptMessage {
                        role: ChatRole::Assistant,
                        content: tool_call_json(&name, &args),
                    });
                    history.push(PromptMessage {
                        role: ChatRole::User,
                        content: format!(
                            "RESULTADO DE {} ({}):\n{}\n\nContinúa. Responde con la siguiente herramienta o con {{\"final\":\"...\"}}.",
                            name, output.summary, output.text
                        ),
                    });
                    if truncated {
                        break;
                    }
                }
            }
        }

        let answer = match answer {
            Some(answer) if !answer.is_empty() => answer,
            _ => {
                emit_progress(ctx, &AgentProgressDto::Answering);
                self.final_without_tools(p.mode, messages, &model_ctx)
                    .await?
            }
        };
        if answer.trim().is_empty() {
            return fail(
                "agent.empty-response",
                "El agente no devolvió una respuesta",
            );
        }
        if p.mode == AgentModeDto::Plan && steps.is_empty() {
            return fail(
                "agent.no-evidence",
                "No hay evidencia suficiente para generar un plan; el agente no pudo revisar el repositorio",
            );
        }
        Ok(AgentRunDto {
            plan_markdown: (p.mode == AgentModeDto::Plan).then(|| answer.clone()),
            answer,
            steps,
            indexed_rev: status.as_ref().and_then(|s| s.indexed_rev.clone()),
            stale: status.as_ref().map(|s| s.stale).unwrap_or(true),
            truncated,
        })
    }
}

/// F-07.3/F-07.4: confianza heurística (el modelo no se autoevalúa).
fn confidence(
    proposal: &str,
    context: &ConflictContext,
    explanation: &str,
) -> ConflictConfidenceDto {
    let proposal = proposal.trim();
    if proposal.is_empty() {
        return ConflictConfidenceDto::Low;
    }
    if proposal == context.ours.trim() || proposal == context.theirs.trim() {
        return ConflictConfidenceDto::High;
    }
    let explanation = explanation.to_lowercase();
    if ["ambig", "duda", "no se puede", "revisa", "manual"]
        .iter()
        .any(|needle| explanation.contains(needle))
    {
        return ConflictConfidenceDto::Low;
    }
    ConflictConfidenceDto::Medium
}

fn conflict_prompt(context: &ConflictContext, whole_file: bool) -> Prompt {
    PromptBuilder::resolve_conflict(ConflictPrompt {
        path: &context.path,
        ours: &context.ours,
        theirs: &context.theirs,
        base: context.base.as_deref(),
        ours_label: &context.ours_label,
        theirs_label: &context.theirs_label,
        commit_messages: &context.commit_messages,
        whole_file,
    })
}

/// F-07.3: propuesta para un bloque o para el archivo completo, en streaming.
pub struct SuggestConflictResolutionHandler {
    completion: Completion,
    source: Arc<dyn ConflictContextSource>,
}

impl SuggestConflictResolutionHandler {
    pub fn new(completion: Completion, source: Arc<dyn ConflictContextSource>) -> Self {
        Self { completion, source }
    }
}

/// F-12.7: vista previa antes de enviar (misma resolución que el chat, sin llamar a la IA).
pub struct ChatContextPreviewHandler {
    context: ChatContextResolver,
    source: Arc<dyn RepoTextSource>,
    memory: Option<Arc<dyn ContextFacade>>,
    policy: SecretsPolicy,
}

impl ChatContextPreviewHandler {
    pub fn new(source: Arc<dyn RepoTextSource>) -> Self {
        Self {
            context: ChatContextResolver::new(source.clone()),
            source,
            memory: None,
            policy: SecretsPolicy::default(),
        }
    }

    /// #130: el preview incluye el mismo contexto automático de memoria que el chat.
    pub fn with_memory(mut self, memory: Arc<dyn ContextFacade>) -> Self {
        self.memory = Some(memory);
        self
    }

    /// Misma política de secretos que el chat (el recuento coincide con lo que se envía).
    pub fn with_secrets_policy(mut self, policy: SecretsPolicy) -> Self {
        self.policy = policy;
        self
    }
}

#[async_trait]
impl Handler<SuggestConflictResolution> for SuggestConflictResolutionHandler {
    async fn handle(
        &self,
        p: SuggestConflictResolution,
        ctx: &Ctx,
    ) -> AppResult<ConflictSuggestionDto> {
        safe_diff_path(&p.path)?;
        self.completion.ensure_configured().await?;
        let context = self.source.context(&p.repo, &p.path, p.block).await?;
        let text = self
            .completion
            .run(conflict_prompt(&context, p.block.is_none()), ctx)
            .await?;
        let (proposal, explanation) = parse_conflict_suggestion(&text);
        if proposal.trim().is_empty() {
            return fail(
                "ai.empty-response",
                "La IA no devolvió una propuesta. Prueba de nuevo u otro modelo.",
            );
        }
        Ok(ConflictSuggestionDto {
            path: p.path,
            block: p.block,
            confidence: confidence(&proposal, &context, &explanation),
            proposal,
            explanation,
            // Nunca se aplica sola: la UI exige aceptación explícita.
            pending_review: true,
        })
    }
}

#[async_trait]
impl Handler<ChatContextPreview> for ChatContextPreviewHandler {
    async fn handle(&self, p: ChatContextPreview, _ctx: &Ctx) -> AppResult<ChatPreviewDto> {
        let mut resolved = match &p.repo {
            Some(repo) => self.context.resolve_all(repo, &p.attachments).await?,
            None => Vec::new(),
        };
        let mut auto_previews = Vec::new();
        if let Some(repo) = p.repo.as_deref()
            && let Some(pending) = auto_pending_changes(
                self.context.source.as_ref(),
                repo,
                &p.text,
                &p.attachments,
                &self.policy,
            )
            .await?
        {
            auto_previews.push((ChatAttachmentKind::Unstaged, pending));
        }
        let mut memory_preview = None;
        if let (Some(memory), Some(repo)) = (self.memory.as_deref(), p.repo.as_deref())
            && let Some(memory) =
                chat_memory_attachment(memory, Some(self.source.as_ref()), repo, &p.text).await
        {
            memory_preview = Some(ChatAttachmentPreviewDto {
                kind: ChatAttachmentKind::Memory,
                reference: None,
                label: memory.label.clone(),
                characters: attachment_block(&memory).chars().count() as u64,
            });
            resolved.push(memory);
        }
        let mut previews: Vec<ChatAttachmentPreviewDto> = p
            .attachments
            .iter()
            .zip(&resolved)
            .map(|(dto, attachment)| ChatAttachmentPreviewDto {
                kind: dto.kind,
                reference: dto.reference.clone(),
                label: attachment.label.clone(),
                characters: attachment_block(attachment).chars().count() as u64,
            })
            .collect();
        for (kind, pending) in auto_previews {
            previews.push(ChatAttachmentPreviewDto {
                kind,
                reference: None,
                label: pending.label.clone(),
                characters: attachment_block(&pending).chars().count() as u64,
            });
            resolved.push(pending);
        }
        if let Some(memory) = memory_preview {
            previews.push(memory);
        }
        let prompt = PromptBuilder::chat(
            repo_name(p.repo.as_deref()),
            vec![PromptMessage {
                role: ChatRole::User,
                content: p.text,
            }],
            &resolved,
        );
        let chars = prompt.system.chars().count()
            + prompt
                .messages
                .iter()
                .map(|m| m.content.chars().count())
                .sum::<usize>();
        Ok(ChatPreviewDto {
            characters: chars as u64,
            estimated_tokens: estimate_tokens(chars),
            attachments: previews,
        })
    }
}

/// F-07.4: recorre los archivos en conflicto y deja una propuesta pendiente por archivo.
pub struct ResolveAllConflictsHandler {
    completion: Completion,
    source: Arc<dyn ConflictContextSource>,
}

impl ResolveAllConflictsHandler {
    pub fn new(completion: Completion, source: Arc<dyn ConflictContextSource>) -> Self {
        Self { completion, source }
    }

    async fn file_suggestion(
        &self,
        repo: &str,
        path: &str,
        ctx: &Ctx,
    ) -> AppResult<ConflictFileSuggestionDto> {
        let context = self.source.context(repo, path, None).await?;
        let text = self
            .completion
            .run(conflict_prompt(&context, true), ctx)
            .await?;
        let (proposal, explanation) = parse_conflict_suggestion(&text);
        if proposal.trim().is_empty() {
            return fail(
                "ai.empty-response",
                "La IA no devolvió una propuesta. Prueba de nuevo u otro modelo.",
            );
        }
        let confidence = confidence(&proposal, &context, &explanation);
        Ok(ConflictFileSuggestionDto {
            path: path.to_string(),
            confidence: Some(confidence),
            suggestion: Some(ConflictSuggestionDto {
                path: path.to_string(),
                block: None,
                proposal,
                explanation,
                confidence,
                pending_review: true,
            }),
            error: None,
        })
    }
}

/// F-12.8: sustituye `{{diff}}`, `{{branch}}` y `{{commits}}` con el estado actual.
pub struct RenderChatPromptHandler {
    source: Arc<dyn RepoTextSource>,
}

impl RenderChatPromptHandler {
    pub fn new(source: Arc<dyn RepoTextSource>) -> Self {
        Self { source }
    }
}

#[async_trait]
impl Handler<ResolveAllConflicts> for ResolveAllConflictsHandler {
    async fn handle(
        &self,
        p: ResolveAllConflicts,
        ctx: &Ctx,
    ) -> AppResult<Vec<ConflictFileSuggestionDto>> {
        self.completion.ensure_configured().await?;
        let files = self.source.conflicted_files(&p.repo).await?;
        let mut out = Vec::with_capacity(files.len());
        for path in files {
            // Auditoría #414: cancelar detiene el recorrido; no se reporta como fallo por fichero.
            if ctx.is_cancelled() {
                return fail("ai.cancelled", "Resolución de conflictos cancelada");
            }
            match self.file_suggestion(&p.repo, &path, ctx).await {
                Ok(item) => out.push(item),
                Err(e) if matches!(e.code.as_str(), "ai.not-configured" | "ai.cancelled") => {
                    return Err(e);
                }
                Err(e) => out.push(ConflictFileSuggestionDto {
                    path,
                    confidence: Some(ConflictConfidenceDto::Low),
                    suggestion: None,
                    error: Some(e.message),
                }),
            }
        }
        Ok(out)
    }
}

#[async_trait]
impl Handler<RenderChatPrompt> for RenderChatPromptHandler {
    async fn handle(&self, p: RenderChatPrompt, _ctx: &Ctx) -> AppResult<String> {
        let branch = self.source.current_branch(&p.repo).await?;
        let mut diff = self.source.staged_diff(&p.repo).await?;
        if diff.trim().is_empty() {
            diff = self.source.unstaged_diff(&p.repo).await?;
        }
        let commits = self.source.recent_commits(&p.repo).await?;
        Ok(render_template(
            &p.body,
            &[
                ("diff", diff.trim()),
                ("branch", branch.trim()),
                ("commits", commits.trim()),
            ],
        ))
    }
}

/// F-12.8: biblioteca de prompts guardados.
pub struct ChatPromptsQueryHandler {
    store: Arc<ChatPromptStore>,
}

impl ChatPromptsQueryHandler {
    pub fn new(store: Arc<ChatPromptStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ChatPrompts> for ChatPromptsQueryHandler {
    async fn handle(&self, _p: ChatPrompts, _ctx: &Ctx) -> AppResult<ChatPromptsDto> {
        Ok(ChatPromptsDto {
            prompts: self.store.load().await?.dtos(),
        })
    }
}

pub struct SaveChatPromptHandler {
    store: Arc<ChatPromptStore>,
    ids: Arc<dyn ChatIdGenerator>,
}

impl SaveChatPromptHandler {
    pub fn new(store: Arc<ChatPromptStore>, ids: Arc<dyn ChatIdGenerator>) -> Self {
        Self { store, ids }
    }
}

#[async_trait]
impl Handler<SaveChatPrompt> for SaveChatPromptHandler {
    async fn handle(&self, p: SaveChatPrompt, _ctx: &Ctx) -> AppResult<String> {
        if let Err((code, message)) = validate_prompt(&p.name, &p.body) {
            return fail(code, message);
        }
        let saved = self
            .store
            .modify(|library| {
                let id = match p.id.filter(|id| !id.trim().is_empty()) {
                    Some(id) => {
                        if library.find(&id).is_none() {
                            return fail("prompt.not-found", "Ese prompt ya no existe");
                        }
                        id
                    }
                    None => self.ids.next_id(),
                };
                Ok(library.upsert(SavedPrompt {
                    id,
                    name: p.name.trim().to_string(),
                    body: p.body,
                }))
            })
            .await?;
        Ok(saved.id)
    }
}

pub struct DeleteChatPromptHandler {
    store: Arc<ChatPromptStore>,
}

impl DeleteChatPromptHandler {
    pub fn new(store: Arc<ChatPromptStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<DeleteChatPrompt> for DeleteChatPromptHandler {
    async fn handle(&self, p: DeleteChatPrompt, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|library| {
                if !library.delete(&p.id) {
                    return fail("prompt.not-found", "Ese prompt ya no existe");
                }
                Ok(())
            })
            .await
    }
}

/// F-12.10: conversaciones guardadas del repositorio actual.
pub struct ChatHistoryListHandler {
    store: Arc<ChatHistoryStore>,
}

impl ChatHistoryListHandler {
    pub fn new(store: Arc<ChatHistoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ChatHistoryList> for ChatHistoryListHandler {
    async fn handle(
        &self,
        p: ChatHistoryList,
        _ctx: &Ctx,
    ) -> AppResult<Vec<ChatConversationSummaryDto>> {
        Ok(self.store.load().await?.list(&p.repo))
    }
}

pub struct ChatHistoryGetHandler {
    store: Arc<ChatHistoryStore>,
}

impl ChatHistoryGetHandler {
    pub fn new(store: Arc<ChatHistoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ChatHistoryGet> for ChatHistoryGetHandler {
    async fn handle(
        &self,
        p: ChatHistoryGet,
        _ctx: &Ctx,
    ) -> AppResult<Option<ChatConversationDto>> {
        Ok(self
            .store
            .load()
            .await?
            .find(&p.repo, &p.id)
            .map(ChatConversationDto::from))
    }
}

pub struct SaveChatHistoryHandler {
    store: Arc<ChatHistoryStore>,
    ids: Arc<dyn ChatIdGenerator>,
    clock: Arc<dyn Clock>,
}

impl SaveChatHistoryHandler {
    pub fn new(
        store: Arc<ChatHistoryStore>,
        ids: Arc<dyn ChatIdGenerator>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { store, ids, clock }
    }
}

#[async_trait]
impl Handler<ChatHistorySave> for SaveChatHistoryHandler {
    async fn handle(&self, p: ChatHistorySave, _ctx: &Ctx) -> AppResult<ChatConversationDto> {
        if p.repo.trim().is_empty() {
            return fail(
                "chat.repo-required",
                "Abre un repositorio para guardar el chat",
            );
        }
        if p.messages.is_empty() {
            return fail("chat.empty", "La conversación está vacía");
        }
        let now = self
            .clock
            .now()
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        let saved = self
            .store
            .modify(|state| {
                let existing =
                    p.id.as_deref()
                        .and_then(|id| state.find(&p.repo, id).cloned());
                if p.id.is_some() && existing.is_none() {
                    return fail("chat.not-found", "Esa conversación ya no existe");
                }
                let id = existing
                    .as_ref()
                    .map_or_else(|| self.ids.next_id(), |c| c.id.clone());
                let archived = existing.as_ref().is_some_and(|c| c.archived);
                let conversation = SavedConversation {
                    id,
                    repo: p.repo,
                    title: normalize_title(p.title.as_deref(), &p.messages),
                    created_at: existing.map_or_else(|| now.clone(), |c| c.created_at),
                    updated_at: now,
                    messages: p.messages,
                    attachments: p.attachments,
                    archived,
                };
                Ok(state.upsert(conversation))
            })
            .await?;
        Ok(ChatConversationDto::from(&saved))
    }
}

pub struct DeleteChatHistoryHandler {
    store: Arc<ChatHistoryStore>,
}

impl DeleteChatHistoryHandler {
    pub fn new(store: Arc<ChatHistoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ChatHistoryDelete> for DeleteChatHistoryHandler {
    async fn handle(&self, p: ChatHistoryDelete, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|state| {
                if !state.delete(&p.repo, &p.id) {
                    return fail("chat.not-found", "Esa conversación ya no existe");
                }
                Ok(())
            })
            .await
    }
}

/// #392: renombra una conversación guardada.
pub struct RenameChatHistoryHandler {
    store: Arc<ChatHistoryStore>,
}

impl RenameChatHistoryHandler {
    pub fn new(store: Arc<ChatHistoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ChatHistoryRename> for RenameChatHistoryHandler {
    async fn handle(&self, p: ChatHistoryRename, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|state| match state.rename(&p.repo, &p.id, &p.title) {
                Ok(true) => Ok(()),
                Ok(false) => fail("chat.not-found", "Esa conversación ya no existe"),
                Err((code, message)) => fail(code, message),
            })
            .await
    }
}

/// #392: archiva o desarchiva una conversación guardada.
pub struct ArchiveChatHistoryHandler {
    store: Arc<ChatHistoryStore>,
}

impl ArchiveChatHistoryHandler {
    pub fn new(store: Arc<ChatHistoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ChatHistoryArchive> for ArchiveChatHistoryHandler {
    async fn handle(&self, p: ChatHistoryArchive, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|state| {
                if !state.set_archived(&p.repo, &p.id, p.archived) {
                    return fail("chat.not-found", "Esa conversación ya no existe");
                }
                Ok(())
            })
            .await
    }
}

// ─────────────── Commands ───────────────

/// F-12.1: guardar proveedor y modelo; la clave va al `SecretStore`, nunca al documento de ajustes.
pub struct ConfigureProviderHandler {
    store: Arc<AiSettingsStore>,
    secrets: Arc<dyn SecretStore>,
}

impl ConfigureProviderHandler {
    pub fn new(store: Arc<AiSettingsStore>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { store, secrets }
    }
}

#[async_trait]
impl Handler<ConfigureProvider> for ConfigureProviderHandler {
    async fn handle(&self, p: ConfigureProvider, _ctx: &Ctx) -> AppResult<()> {
        let cfg = AiProviderConfig::new(p.kind, &p.model, None)?;
        let key_required = || fail("ai.key-required", "Introduce la clave API");
        match p.api_key.as_deref().map(str::trim) {
            Some("") => return key_required(),
            Some(key) => self.secrets.set(&secret_key(p.kind), key).await?,
            None if stored_key(self.secrets.as_ref(), p.kind).await?.is_none() => {
                return key_required();
            }
            None => {}
        }
        self.store
            .modify(|s| {
                s.models.insert(p.kind, cfg.model);
                if p.activate || s.active_provider.is_none() {
                    s.active_provider = Some(p.kind);
                }
                Ok(())
            })
            .await
    }
}

/// F-12.1: quitar la clave de un proveedor; si era el activo, se activa otro con clave (o ninguno).
pub struct RemoveProviderKeyHandler {
    store: Arc<AiSettingsStore>,
    secrets: Arc<dyn SecretStore>,
}

impl RemoveProviderKeyHandler {
    pub fn new(store: Arc<AiSettingsStore>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { store, secrets }
    }
}

#[async_trait]
impl Handler<RemoveProviderKey> for RemoveProviderKeyHandler {
    async fn handle(&self, p: RemoveProviderKey, _ctx: &Ctx) -> AppResult<()> {
        self.secrets.delete(&secret_key(p.kind)).await?;
        if self.store.load().await?.active_provider != Some(p.kind) {
            return Ok(());
        }
        // Consultar el llavero es E/S: se resuelve el relevo fuera del lock.
        let mut next = None;
        for info in providers().filter(|i| i.kind != p.kind) {
            if stored_key(self.secrets.as_ref(), info.kind)
                .await?
                .is_some()
            {
                next = Some(info.kind);
                break;
            }
        }
        self.store
            .modify(|s| {
                if s.active_provider == Some(p.kind) {
                    s.active_provider = next;
                }
                Ok(())
            })
            .await
    }
}

/// F-12.2: idioma y Conventional Commits para los mensajes generados.
pub struct UpdateAiPreferencesHandler {
    store: Arc<AiSettingsStore>,
}

impl UpdateAiPreferencesHandler {
    pub fn new(store: Arc<AiSettingsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<UpdateAiPreferences> for UpdateAiPreferencesHandler {
    async fn handle(&self, p: UpdateAiPreferences, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|s| {
                s.language = p.language;
                s.conventional_commits = p.conventional_commits;
                Ok(())
            })
            .await
    }
}

/// Errores del puerto que, en el ping, prueban que la conexión funciona: el modelo respondió pero sin texto
/// visible (agotó el límite razonando o solo devolvió razonamiento).
const CONNECTED_WITHOUT_TEXT: [&str; 2] = ["ai.truncated", "ai.reasoning-only"];

/// F-12.1: probar la conexión con un "ping" mínimo y medir la latencia.
pub struct TestConnectionHandler {
    store: Arc<AiSettingsStore>,
    secrets: Arc<dyn SecretStore>,
    registry: Arc<AiProviderRegistry>,
    now: MonotonicMs,
}

impl TestConnectionHandler {
    pub fn new(
        store: Arc<AiSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        registry: Arc<AiProviderRegistry>,
        now: MonotonicMs,
    ) -> Self {
        Self {
            store,
            secrets,
            registry,
            now,
        }
    }
}

#[async_trait]
impl Handler<TestConnection> for TestConnectionHandler {
    async fn handle(&self, p: TestConnection, _ctx: &Ctx) -> AppResult<LatencyDto> {
        let active = active_provider(
            self.store.as_ref(),
            self.secrets.as_ref(),
            &self.registry,
            Some(p.kind),
        )
        .await?;
        let req = CompletionRequest {
            model: active.model,
            system: "Reply with the single word: pong".into(),
            messages: vec![PromptMessage {
                role: ChatRole::User,
                content: "ping".into(),
            }]
            .into(),
            max_tokens: 16,
            effort: Default::default(),
        };
        let start = (self.now)();
        match active
            .port
            .complete(req, &active.key, &Ctx::default())
            .await
        {
            // Los modelos razonadores (p. ej. `openrouter/free`) gastan el ping mínimo razonando: el proveedor
            // aceptó la clave y el modelo y generó tokens, así que la conexión es correcta.
            Ok(_) => {}
            Err(e) if CONNECTED_WITHOUT_TEXT.contains(&e.code.as_str()) => {}
            Err(e) => return Err(e),
        }
        Ok(LatencyDto {
            latency_ms: (self.now)().saturating_sub(start),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use arka_contract::*;
    use async_trait::async_trait;
    use futures::executor::block_on;

    use super::*;
    use crate::assistant::application::fakes::{
        FakeAi, FakeConflicts, FakeSource, MemorySecrets, SeqChatIds, UnavailableSecrets,
    };
    use crate::assistant::domain::{BUILTIN_REVIEW_DIFF, ChatHistoryState, PromptLibrary};
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::shared::{
        AppResult, Ctx, DocumentStore, DomainError, FixedClock, InMemoryDocumentStore,
    };

    const KEY: &str = "sk-or-v1-xxxxxxxxxxxx";

    /// #415 (auditoría, hallazgo 11): el JSON de la llamada escapa el nombre de la herramienta.
    #[test]
    fn audit_415_la_llamada_a_herramienta_es_json_valido_con_comillas() {
        let args = serde_json::json!({ "query": "a \"b\"" });
        let raw = tool_call_json("se\"arch\\", &args);
        let back: serde_json::Value = serde_json::from_str(&raw).expect("JSON válido");
        assert_eq!(back["tool"], "se\"arch\\");
        assert_eq!(back["args"], args);
    }

    #[test]
    fn f_22_1_parsea_herramientas_y_final_y_acota_lecturas() {
        match parse_agent_action(r#"{"tool":"search","args":{"query":"rama"}}"#) {
            Some(AgentAction::Tool { name, args }) => {
                assert_eq!(name, "search");
                assert_eq!(args["query"], "rama");
            }
            _ => panic!("esperaba herramienta"),
        }
        match parse_agent_action("```json\n{\"final\":\"listo\"}\n```") {
            Some(AgentAction::Final(text)) => assert_eq!(text, "listo"),
            _ => panic!("esperaba final"),
        }
        assert!(parse_agent_action("no es json").is_none());
        let (text, cut) = clip_text("a\nb\nc", 2, 100);
        assert!(cut);
        assert!(text.ends_with("[truncado]"));
        assert!(agent_system(AgentModeDto::Plan).contains("Criterios de aceptación"));
        assert_eq!(
            agent_intent(Some("review".into()), "x"),
            ContextIntentDto::Review
        );
        assert_eq!(agent_intent(None, "hay un bug"), ContextIntentDto::Diagnose);
    }

    fn agent_handler(s: &Setup) -> AgentRunHandler {
        use crate::memory::application::fakes::FakeFacade;
        AgentRunHandler::new(
            Completion::new(s.store.clone(), s.secrets.clone(), s.registry.clone()),
            Arc::new(FakeFacade {
                context: None,
                repo_map: None,
            }),
            s.source.clone(),
        )
    }

    fn agent_task(task: &str) -> AgentRun {
        AgentRun {
            repo: "/r".into(),
            task: task.into(),
            mode: AgentModeDto::Investigate,
            max_steps: 8,
            budget_bytes: 24_000,
        }
    }

    struct SharingAi {
        replies: std::sync::Mutex<std::collections::VecDeque<String>>,
        ptrs: std::sync::Mutex<Vec<usize>>,
        strongs: std::sync::Mutex<Vec<usize>>,
        lens: std::sync::Mutex<Vec<usize>>,
    }

    #[async_trait]
    impl AiCompletionPort for SharingAi {
        fn kind(&self) -> AiProviderKind {
            AiProviderKind::Openrouter
        }
        async fn complete(
            &self,
            req: CompletionRequest,
            _api_key: &str,
            _ctx: &Ctx,
        ) -> AppResult<String> {
            self.ptrs
                .lock()
                .unwrap()
                .push(Arc::as_ptr(&req.messages) as usize);
            self.strongs
                .lock()
                .unwrap()
                .push(Arc::strong_count(&req.messages));
            self.lens.lock().unwrap().push(req.messages.len());
            Ok(self
                .replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| r#"{"final":"ok"}"#.into()))
        }
        async fn list_models(&self, _api_key: &str) -> AppResult<Vec<AiModelDto>> {
            Ok(Vec::new())
        }
    }

    /// #420: el bucle del agente comparte el historial (mismo Arc) en cada paso, sin clonarlo.
    #[test]
    fn s1_el_bucle_del_agente_comparte_el_historial_sin_clonarlo() {
        use crate::memory::application::fakes::FakeFacade;
        let ai = Arc::new(SharingAi {
            replies: std::sync::Mutex::new(std::collections::VecDeque::from([
                r#"{"tool":"search","args":{"query":"x"}}"#.to_string(),
            ])),
            ptrs: std::sync::Mutex::default(),
            strongs: std::sync::Mutex::default(),
            lens: std::sync::Mutex::default(),
        });
        let store = Arc::new(InMemoryDocumentStore::new(AiSettingsState {
            active_provider: Some(AiProviderKind::Openrouter),
            ..Default::default()
        }));
        let secrets = Arc::new(MemorySecrets::default());
        block_on(secrets.set(&secret_key(AiProviderKind::Openrouter), KEY)).unwrap();
        let handler = AgentRunHandler::new(
            Completion::new(
                store,
                secrets,
                Arc::new(AiProviderRegistry::new(vec![ai.clone()])),
            ),
            Arc::new(FakeFacade {
                context: None,
                repo_map: None,
            }),
            Arc::new(FakeSource::default()),
        );
        let out = run(&handler, agent_task("x")).unwrap();
        assert_eq!(out.answer, "ok");
        let ptrs = ai.ptrs.lock().unwrap().clone();
        assert_eq!(ptrs.len(), 2, "dos llamadas al modelo");
        assert_eq!(
            ptrs[0], ptrs[1],
            "el historial es el mismo Arc en cada paso"
        );
        let strongs = ai.strongs.lock().unwrap().clone();
        assert!(
            strongs.iter().all(|&n| n >= 2),
            "el bucle y la petición comparten el historial: {strongs:?}"
        );
        assert_eq!(*ai.lens.lock().unwrap(), vec![1, 3]);
    }

    #[test]
    fn i_224_el_agente_emite_su_progreso_paso_a_paso_sin_mezclar_el_texto_del_modelo() {
        let s = setup_with(
            FakeAi::scripted(
                &[
                    r#"{"tool":"search","args":{"query":"favicon"}}"#,
                    r#"{"tool":"read_file","args":{"path":"README.md"}}"#,
                    r#"{"final":"Está en index.html"}"#,
                ],
                Ok("no se usa".into()),
            ),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let (ctx, chunks) = capturing_ctx();
        let out = run_with(&agent_handler(&s), agent_task("¿favicon?"), &ctx).unwrap();
        assert_eq!(out.answer, "Está en index.html");

        let progress: Vec<AgentProgressDto> = chunks
            .lock()
            .unwrap()
            .iter()
            .map(|c| serde_json::from_str(c).expect("cada fragmento es progreso JSON"))
            .collect();
        assert_eq!(
            progress[..2],
            [
                AgentProgressDto::Thinking { index: 0 },
                AgentProgressDto::Tool {
                    index: 0,
                    tool: "search".into(),
                    target: Some("favicon".into()),
                },
            ]
        );
        assert!(matches!(
            &progress[2],
            AgentProgressDto::Done { index: 0, step } if step.status == AgentStepStatusDto::Empty
        ));
        assert_eq!(
            progress[4],
            AgentProgressDto::Tool {
                index: 1,
                tool: "read_file".into(),
                target: Some("README.md".into()),
            }
        );
        assert_eq!(
            progress.last(),
            Some(&AgentProgressDto::Thinking { index: 2 })
        );
        assert_eq!(progress.len(), 7);
    }

    #[test]
    fn i_225_cada_paso_lleva_estado_y_objetivo() {
        let s = setup_with(
            FakeAi::scripted(
                &[
                    r#"{"tool":"search","args":{"query":"favicon"}}"#,
                    r#"{"tool":"read_file","args":{"path":"src/main.rs"}}"#,
                    r#"{"tool":"read_file","args":{"path":".env"}}"#,
                    r#"{"tool":"git","args":{"kind":"recent"}}"#,
                    r#"{"final":"listo"}"#,
                ],
                Ok("no se usa".into()),
            ),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let out = run(&agent_handler(&s), agent_task("x")).unwrap();
        let summary: Vec<(&str, AgentStepStatusDto, Option<&str>)> = out
            .steps
            .iter()
            .map(|st| (st.tool.as_str(), st.status, st.target.as_deref()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("search", AgentStepStatusDto::Empty, Some("favicon")),
                ("read_file", AgentStepStatusDto::Ok, Some("src/main.rs")),
                ("read_file", AgentStepStatusDto::Error, Some(".env")),
                ("git", AgentStepStatusDto::Ok, Some("recent")),
            ]
        );
        assert_eq!(out.steps[1].citations, vec!["src/main.rs".to_string()]);
    }

    #[test]
    fn i_224_si_se_agotan_los_pasos_avisa_de_que_redacta_la_respuesta() {
        let s = setup_with(
            FakeAi::scripted(
                &[r#"{"tool":"repo_map","args":{}}"#],
                Ok("Respuesta final".into()),
            ),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let (ctx, chunks) = capturing_ctx();
        let mut task = agent_task("x");
        task.max_steps = 1;
        let out = run_with(&agent_handler(&s), task, &ctx).unwrap();
        assert_eq!(
            out.steps[0].status,
            AgentStepStatusDto::Error,
            "sin repo map"
        );
        let last: AgentProgressDto =
            serde_json::from_str(chunks.lock().unwrap().last().unwrap()).unwrap();
        assert_eq!(last, AgentProgressDto::Answering);
    }

    #[test]
    fn f_22_1_la_herramienta_git_status_ve_archivos_nuevos_y_diffs() {
        use crate::memory::application::fakes::FakeFacade;
        let source = FakeSource::default();
        let out = block_on(run_agent_tool(
            "git",
            &serde_json::json!({"kind": "status"}),
            "/r",
            "revisa los cambios pendientes",
            &FakeFacade::default(),
            &source,
            &SecretsPolicy::default(),
        ))
        .unwrap();
        assert!(out.text.contains("?? nuevo.ts"));
        assert!(out.text.contains("diff --git a/a.ts"));
        assert!(out.text.contains("contenido"));
        assert!(agent_system(AgentModeDto::Investigate).contains("status|"));
    }

    /// S7 (#414): el bucle del agente aplica la política con el home a lo que leen las herramientas.
    #[test]
    fn s7_el_agente_redacta_el_home_en_la_evidencia_de_las_herramientas() {
        let source = FakeSource {
            staged: "diff --git a/app.ts b/app.ts\n+const p = \"/home/ana/secreto/app.ts\";\n"
                .into(),
            ..FakeSource::default()
        };
        let s = setup_with(
            FakeAi::scripted(
                &[
                    r#"{"tool":"git","args":{"kind":"staged"}}"#,
                    r#"{"final":"listo"}"#,
                ],
                Ok("no se usa".into()),
            ),
            source,
        );
        s.configure("m", Some(KEY), true).unwrap();
        let handler = agent_handler(&s).with_secrets_policy(SecretsPolicy::new("/home/ana"));
        run(&handler, agent_task("revisa")).unwrap();
        let requests = s.ai.requests();
        let content = &requests[1].0.messages[2].content;
        assert!(!content.contains("/home/ana"), "{content}");
        assert!(content.contains("$HOME/secreto/app.ts"), "{content}");
    }

    #[test]
    fn f_130_el_chat_elige_intencion_y_convierte_el_bundle_en_adjunto() {
        use crate::memory::application::fakes::FakeFacade;
        use arka_contract::{ConfidenceDto, ContextBundleDto, ContextFragmentDto};

        assert_eq!(
            chat_memory_intent("revisa el parser"),
            ContextIntentDto::Review
        );
        assert_eq!(
            chat_memory_intent("hay un bug que rompe"),
            ContextIntentDto::Diagnose
        );
        assert_eq!(
            chat_memory_intent("por qué se decidió esto"),
            ContextIntentDto::Explain
        );
        assert_eq!(
            chat_memory_intent("añade el método"),
            ContextIntentDto::Implement
        );

        let facade = FakeFacade {
            repo_map: None,
            context: Some(ContextBundleDto {
                indexed_rev: Some("r1".into()),
                fragments: vec![ContextFragmentDto {
                    symbol_id: "f:parse".into(),
                    name: "parse".into(),
                    kind: "function".into(),
                    path: "src/parse.rs".into(),
                    start_line: 10,
                    end_line: 20,
                    excerpt: "pub fn parse() {}".into(),
                    citation: "src/parse.rs:10-20@r1".into(),
                    confidence: ConfidenceDto::Extracted,
                    token_estimate: 10,
                    untrusted: true,
                }],
                ..Default::default()
            }),
        };
        let attachment = block_on(chat_memory_attachment(
            &facade,
            None,
            "/repo",
            "revisa parse",
        ))
        .expect("adjunto de memoria");
        assert!(attachment.label.contains("Memoria del repositorio"));
        assert!(attachment.content.contains("src/parse.rs:10-20@r1"));
        assert!(attachment.content.contains("DATO NO CONFIABLE"));
    }

    #[test]
    fn f_130_pregunta_general_con_repo_indexado_envia_mapa_readme_y_extractos() {
        use crate::memory::application::fakes::FakeFacade;
        use arka_contract::{ContextBundleDto, RepoMapDto, RepoMapModuleDto, RepoMapSymbolDto};

        // Caso real: «¿de qué va este proyecto?» no coincide con ningún símbolo, así que la búsqueda
        // no devuelve extractos. Aun así el índice existe y el chat debe recibir el mapa del repo.
        let sym = |name: &str, path: &str| RepoMapSymbolDto {
            id: format!("f:{name}"),
            name: name.into(),
            kind: "function".into(),
            path: path.into(),
            line: 3,
            score: 9,
            tests: 1,
        };
        let facade = Arc::new(FakeFacade {
            context: Some(ContextBundleDto {
                indexed_rev: Some("r1".into()),
                ..Default::default()
            }),
            repo_map: Some(RepoMapDto {
                repo: "/r".into(),
                indexed_rev: Some("r1".into()),
                modules: vec![RepoMapModuleDto {
                    name: "arka-core".into(),
                    path: "crates/arka-core".into(),
                    symbols: 120,
                    entry_points: 2,
                    tests: 40,
                    centrality: 7,
                }],
                central_symbols: vec![sym("Bus", "crates/arka-core/src/shared/bus.rs")],
                entry_points: vec![sym("main", "src-tauri/src/main.rs")],
                ..Default::default()
            }),
        });
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let h = ChatHandler::new(
            s.store.clone(),
            s.secrets.clone(),
            s.registry.clone(),
            s.source.clone(),
        )
        .with_memory(facade);
        run(
            &h,
            Chat {
                intent: None,
                repo: Some("/r".into()),
                messages: vec![ChatMessageDto {
                    findings: Vec::new(),
                    role: ChatRole::User,
                    content: "¿De qué trata este proyecto?".into(),
                    model: None,
                    steps: Vec::new(),
                }],
                attachments: vec![],
            },
        )
        .unwrap();
        let req = s.ai.requests()[0].0.clone();
        let user = &req.messages.last().unwrap().content;
        for expected in [
            "Mapa del repositorio",
            "crates/arka-core",
            "Bus",
            "crates/arka-core/src/shared/bus.rs:3",
            "src-tauri/src/main.rs:3",
            "README",
            "contenido",
            "¿De qué trata este proyecto?",
        ] {
            assert!(user.contains(expected), "falta «{expected}» en:\n{user}");
        }
        assert!(
            s.source
                .calls
                .lock()
                .unwrap()
                .iter()
                .any(|c| c == "file:/r:README.md")
        );
        assert!(
            req.system.contains("indexed memory"),
            "el sistema avisa de que tiene el contexto indexado: {}",
            req.system
        );
    }

    #[test]
    fn f_12_1_sin_llavero_del_sistema_los_ajustes_se_muestran_sin_configurar() {
        // Linux sin Secret Service: la pantalla de IA debe cargar (y no fallar entera).
        let store = Arc::new(InMemoryDocumentStore::new(AiSettingsState::default()));
        let h = AiSettingsQueryHandler::new(store, Arc::new(UnavailableSecrets));
        let out = block_on(h.handle(AiSettings, &Ctx::default())).expect("debe cargar sin llavero");
        assert_eq!(out.providers.len(), 3);
        assert!(out.providers.iter().all(|p| !p.configured));
    }

    #[test]
    fn f_12_1_guardar_clave_sin_llavero_explica_el_motivo() {
        let store = Arc::new(InMemoryDocumentStore::new(AiSettingsState::default()));
        let h = ConfigureProviderHandler::new(store, Arc::new(UnavailableSecrets));
        let msg = ConfigureProvider {
            kind: AiProviderKind::Openrouter,
            model: "m".into(),
            api_key: Some(KEY.into()),
            activate: true,
        };
        let err = block_on(h.handle(msg, &Ctx::default())).unwrap_err();
        assert_eq!(err.code, "secrets.unavailable");
    }

    struct Setup {
        store: Arc<InMemoryDocumentStore<AiSettingsState>>,
        secrets: Arc<MemorySecrets>,
        ai: Arc<FakeAi>,
        registry: Arc<AiProviderRegistry>,
        source: Arc<FakeSource>,
        prompts: Arc<InMemoryDocumentStore<PromptLibrary>>,
        history: Arc<InMemoryDocumentStore<ChatHistoryState>>,
        ids: Arc<SeqChatIds>,
        clock: Arc<FixedClock>,
    }

    fn setup_with(ai: FakeAi, source: FakeSource) -> Setup {
        let ai = Arc::new(ai);
        Setup {
            store: Arc::new(InMemoryDocumentStore::new(AiSettingsState::default())),
            secrets: Arc::new(MemorySecrets::default()),
            registry: Arc::new(AiProviderRegistry::new(vec![ai.clone()])),
            ai,
            source: Arc::new(source),
            prompts: Arc::new(InMemoryDocumentStore::new(PromptLibrary::default())),
            history: Arc::new(InMemoryDocumentStore::new(ChatHistoryState::default())),
            ids: Arc::new(SeqChatIds::default()),
            clock: Arc::new(FixedClock::at("2026-12-05T10:00:00Z")),
        }
    }

    fn setup() -> Setup {
        setup_with(FakeAi::default(), FakeSource::default())
    }

    fn configure_msg(model: &str, api_key: Option<&str>, activate: bool) -> ConfigureProvider {
        ConfigureProvider {
            kind: AiProviderKind::Openrouter,
            model: model.into(),
            api_key: api_key.map(str::to_string),
            activate,
        }
    }

    impl Setup {
        fn configure(&self, model: &str, api_key: Option<&str>, activate: bool) -> AppResult<()> {
            run(
                &ConfigureProviderHandler::new(self.store.clone(), self.secrets.clone()),
                configure_msg(model, api_key, activate),
            )
        }
        fn generate(&self, ctx: &Ctx) -> AppResult<CommitSuggestionDto> {
            let h = GenerateCommitMessageHandler::new(
                self.store.clone(),
                self.secrets.clone(),
                self.registry.clone(),
                self.source.clone(),
            );
            run_with(&h, GenerateCommitMessage { repo: "/r".into() }, ctx)
        }
        fn explain(&self, msg: ExplainCommit, ctx: &Ctx) -> AppResult<String> {
            let h = ExplainCommitHandler::new(
                self.store.clone(),
                self.secrets.clone(),
                self.registry.clone(),
                self.source.clone(),
            );
            run_with(&h, msg, ctx)
        }
        fn generate_pull_request(
            &self,
            msg: GeneratePullRequest,
        ) -> AppResult<PullRequestSuggestionDto> {
            let h = GeneratePullRequestHandler::new(
                self.store.clone(),
                self.secrets.clone(),
                self.registry.clone(),
                self.source.clone(),
            );
            run(&h, msg)
        }
        fn chat(&self, msg: Chat) -> AppResult<ChatReplyDto> {
            run(
                &ChatHandler::new(
                    self.store.clone(),
                    self.secrets.clone(),
                    self.registry.clone(),
                    self.source.clone(),
                ),
                msg,
            )
        }
        fn preview(&self, msg: ChatContextPreview) -> AppResult<ChatPreviewDto> {
            run(&ChatContextPreviewHandler::new(self.source.clone()), msg)
        }
        fn render(&self, repo: &str, body: &str) -> AppResult<String> {
            run(
                &RenderChatPromptHandler::new(self.source.clone()),
                RenderChatPrompt {
                    repo: repo.into(),
                    body: body.into(),
                },
            )
        }
        fn prompts(&self) -> ChatPromptsDto {
            run(
                &ChatPromptsQueryHandler::new(self.prompts.clone()),
                ChatPrompts,
            )
            .unwrap()
        }
        fn save_prompt(&self, msg: SaveChatPrompt) -> AppResult<String> {
            run(
                &SaveChatPromptHandler::new(self.prompts.clone(), self.ids.clone()),
                msg,
            )
        }
        fn delete_prompt(&self, id: &str) -> AppResult<()> {
            run(
                &DeleteChatPromptHandler::new(self.prompts.clone()),
                DeleteChatPrompt { id: id.into() },
            )
        }
        fn history(&self, repo: &str) -> Vec<ChatConversationSummaryDto> {
            run(
                &ChatHistoryListHandler::new(self.history.clone()),
                ChatHistoryList { repo: repo.into() },
            )
            .unwrap()
        }
        fn history_get(&self, repo: &str, id: &str) -> Option<ChatConversationDto> {
            run(
                &ChatHistoryGetHandler::new(self.history.clone()),
                ChatHistoryGet {
                    repo: repo.into(),
                    id: id.into(),
                },
            )
            .unwrap()
        }
        fn save_history(&self, msg: ChatHistorySave) -> AppResult<ChatConversationDto> {
            run(
                &SaveChatHistoryHandler::new(
                    self.history.clone(),
                    self.ids.clone(),
                    self.clock.clone(),
                ),
                msg,
            )
        }
        fn delete_history(&self, repo: &str, id: &str) -> AppResult<()> {
            run(
                &DeleteChatHistoryHandler::new(self.history.clone()),
                ChatHistoryDelete {
                    repo: repo.into(),
                    id: id.into(),
                },
            )
        }
        fn rename_history(&self, repo: &str, id: &str, title: &str) -> AppResult<()> {
            run(
                &RenameChatHistoryHandler::new(self.history.clone()),
                ChatHistoryRename {
                    repo: repo.into(),
                    id: id.into(),
                    title: title.into(),
                },
            )
        }
        fn archive_history(&self, repo: &str, id: &str, archived: bool) -> AppResult<()> {
            run(
                &ArchiveChatHistoryHandler::new(self.history.clone()),
                ChatHistoryArchive {
                    repo: repo.into(),
                    id: id.into(),
                    archived,
                },
            )
        }
        fn settings(&self) -> AiSettingsDto {
            run(
                &AiSettingsQueryHandler::new(self.store.clone(), self.secrets.clone()),
                AiSettings,
            )
            .unwrap()
        }
    }

    fn user(content: &str) -> ChatMessageDto {
        ChatMessageDto {
            findings: Vec::new(),
            role: ChatRole::User,
            content: content.into(),
            model: None,
            steps: Vec::new(),
        }
    }

    fn attachment(kind: ChatAttachmentKind, reference: Option<&str>) -> ChatAttachmentDto {
        ChatAttachmentDto {
            kind,
            reference: reference.map(str::to_string),
        }
    }

    #[test]
    fn f_12_1_configurar_guarda_la_clave_en_secret_store_y_activa_el_proveedor() {
        let s = setup();
        s.configure("anthropic/claude-opus-5.5", Some(KEY), true)
            .unwrap();
        assert_eq!(
            s.secrets.value("ai.openrouter.apiKey").as_deref(),
            Some(KEY)
        );
        let dto = s.settings();
        assert_eq!(dto.active_provider, Some(AiProviderKind::Openrouter));
        let or = dto
            .providers
            .iter()
            .find(|p| p.kind == AiProviderKind::Openrouter)
            .unwrap();
        assert!(or.configured && or.recommended);
        assert_eq!(or.model.as_deref(), Some("anthropic/claude-opus-5.5"));
        assert_eq!(
            (or.key_prefix.as_str(), or.default_model.as_str()),
            ("sk-or-", "anthropic/claude-opus-5.5")
        );
        assert!(
            !dto.providers
                .iter()
                .find(|p| p.kind == AiProviderKind::Anthropic)
                .unwrap()
                .configured
        );
        assert_eq!(dto.providers.len(), 3);
        // La clave nunca sale hacia la UI ni al documento de ajustes.
        assert!(!serde_json::to_string(&dto).unwrap().contains("sk-or-v1"));
        assert!(
            !serde_json::to_string(&block_on(s.store.load()).unwrap())
                .unwrap()
                .contains("sk-or-v1")
        );
    }

    #[test]
    fn f_12_1_exige_clave_la_primera_vez_y_la_conserva_despues() {
        let s = setup();
        assert_eq!(
            s.configure("m", None, true).unwrap_err().code,
            "ai.key-required"
        );
        assert_eq!(
            s.configure("m", Some(" "), true).unwrap_err().code,
            "ai.key-required"
        );
        s.configure("m", Some(&format!(" {KEY} ")), true).unwrap();
        assert_eq!(
            s.secrets.value("ai.openrouter.apiKey").as_deref(),
            Some(KEY)
        );
        s.configure("otro", None, false).unwrap();
        assert_eq!(
            s.secrets.value("ai.openrouter.apiKey").as_deref(),
            Some(KEY)
        );
        assert_eq!(s.settings().providers[0].model.as_deref(), Some("otro"));
    }

    #[test]
    fn f_12_1_sin_activar_conserva_el_activo_o_activa_el_primero() {
        let s = setup();
        s.configure("m", Some(KEY), false).unwrap();
        assert_eq!(
            s.settings().active_provider,
            Some(AiProviderKind::Openrouter)
        );
        let anthropic = ConfigureProvider {
            kind: AiProviderKind::Anthropic,
            model: "c".into(),
            api_key: Some("sk-ant-x".into()),
            activate: false,
        };
        run(
            &ConfigureProviderHandler::new(s.store.clone(), s.secrets.clone()),
            anthropic,
        )
        .unwrap();
        assert_eq!(
            s.settings().active_provider,
            Some(AiProviderKind::Openrouter)
        );
    }

    #[test]
    fn f_12_1_modelo_invalido() {
        assert_eq!(
            setup().configure(" ", Some("k"), true).unwrap_err().code,
            "ai.model-required"
        );
    }

    #[test]
    fn f_12_2_sin_proveedor_configurado_devuelve_ai_not_configured() {
        let e = setup().generate(&Ctx::default()).unwrap_err();
        assert_eq!(e.code, "ai.not-configured");
        assert_eq!(
            e.message,
            "Configura un proveedor de IA para usar esta función"
        );
    }

    #[test]
    fn f_12_2_falta_la_clave_del_proveedor_activo() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        block_on(s.secrets.delete("ai.openrouter.apiKey")).unwrap();
        let e = s.generate(&Ctx::default()).unwrap_err();
        assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            ("ai.not-configured", "Falta la clave API de OpenRouter")
        );
    }

    #[test]
    fn f_12_2_f_12_6_genera_titulo_y_descripcion_en_streaming_con_el_modelo_configurado() {
        let s = setup();
        s.configure("x/model", Some(KEY), true).unwrap();
        let (ctx, chunks) = capturing_ctx();
        let r = s.generate(&ctx).unwrap();
        assert_eq!(
            r,
            CommitSuggestionDto {
                summary: "feat(ui): añade botón".into(),
                body: "- Detalle".into()
            }
        );
        assert!(chunks.lock().unwrap().concat().contains("añade"));
        let (req, key) = s.ai.requests()[0].clone();
        assert_eq!(
            (req.model.as_str(), key.as_str(), req.max_tokens),
            ("x/model", KEY, 1024)
        );
        assert!(req.system.contains("español"));
        assert!(req.messages[0].content.contains("a.ts"));
    }

    #[test]
    fn f_12_2_respeta_las_preferencias_de_idioma_y_formato() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let prefs = UpdateAiPreferences {
            language: Language::En,
            conventional_commits: false,
        };
        run(&UpdateAiPreferencesHandler::new(s.store.clone()), prefs).unwrap();
        let st = block_on(s.store.load()).unwrap();
        assert_eq!(
            (st.language, st.conventional_commits),
            (Language::En, false)
        );
        s.generate(&Ctx::default()).unwrap();
        let system = s.ai.requests()[0].0.system.clone();
        assert!(system.contains("English") && !system.contains("Conventional Commits"));
        assert_eq!(s.settings().language, Language::En);
    }

    #[test]
    fn f_12_2_sin_cambios_en_staged_no_llama_a_la_ia() {
        let s = setup_with(
            FakeAi::default(),
            FakeSource {
                staged: " \n".into(),
                ..Default::default()
            },
        );
        s.configure("m", Some(KEY), true).unwrap();
        let e = s.generate(&Ctx::default()).unwrap_err();
        assert_eq!(e.code, "ai.nothing-staged");
        assert!(s.ai.requests().is_empty());
    }

    #[test]
    fn f_12_2_propaga_errores_del_proveedor_y_respuestas_vacias() {
        let s = setup_with(
            FakeAi::new(Err(DomainError::new("ai.invalid-key", "x"))),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        assert_eq!(
            s.generate(&Ctx::default()).unwrap_err().code,
            "ai.invalid-key"
        );
        let s = setup_with(FakeAi::new(Ok("   ".into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        assert_eq!(
            s.generate(&Ctx::default()).unwrap_err().code,
            "ai.empty-response"
        );
    }

    #[test]
    fn f_12_3_explica_un_commit_en_streaming_con_sus_metadatos_e_idioma() {
        let s = setup_with(
            FakeAi::new(Ok("## Resumen\n\nAñade un botón al formulario.".into())),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let (ctx, chunks) = capturing_ctx();
        let out = s
            .explain(
                ExplainCommit {
                    repo: "/r".into(),
                    hash: "abc1234".into(),
                },
                &ctx,
            )
            .unwrap();
        assert_eq!(out, "## Resumen\n\nAñade un botón al formulario.");
        assert!(chunks.lock().unwrap().concat().contains("Resumen"));
        assert_eq!(
            *s.source.calls.lock().unwrap(),
            ["commit-meta:/r:abc1234", "commit:/r:abc1234"]
        );
        let req = s.ai.requests()[0].0.clone();
        assert_eq!(req.max_tokens, 1200);
        assert!(req.system.contains("español") && req.system.contains("never invent"));
        let content = &req.messages[0].content;
        assert!(content.contains("Commit: abc1234"));
        assert!(content.contains("Author: Ana"));
        assert!(content.contains("feat: uno"));
        assert!(content.contains("M a.ts"));
        assert!(content.contains("Diff:\npatch"));
    }

    #[test]
    fn f_12_3_respeta_el_idioma_y_no_lee_el_commit_sin_proveedor() {
        let s = setup();
        let e = s
            .explain(
                ExplainCommit {
                    repo: "/r".into(),
                    hash: "abc1234".into(),
                },
                &Ctx::default(),
            )
            .unwrap_err();
        assert_eq!(e.code, "ai.not-configured");
        assert!(s.source.calls.lock().unwrap().is_empty());

        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let prefs = UpdateAiPreferences {
            language: Language::En,
            conventional_commits: true,
        };
        run(&UpdateAiPreferencesHandler::new(s.store.clone()), prefs).unwrap();
        s.explain(
            ExplainCommit {
                repo: "/r".into(),
                hash: "abc1234".into(),
            },
            &Ctx::default(),
        )
        .unwrap();
        let system = s.ai.requests()[0].0.system.clone();
        assert!(system.contains("English") && !system.contains("español"));
    }

    #[test]
    fn f_12_3_propaga_errores_y_respuestas_vacias_al_explicar() {
        let s = setup_with(
            FakeAi::new(Err(DomainError::new("ai.invalid-key", "x"))),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        assert_eq!(
            s.explain(
                ExplainCommit {
                    repo: "/r".into(),
                    hash: "abc1234".into(),
                },
                &Ctx::default(),
            )
            .unwrap_err()
            .code,
            "ai.invalid-key"
        );
        let s = setup_with(FakeAi::new(Ok("   ".into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        assert_eq!(
            s.explain(
                ExplainCommit {
                    repo: "/r".into(),
                    hash: "abc1234".into(),
                },
                &Ctx::default(),
            )
            .unwrap_err()
            .code,
            "ai.empty-response"
        );
    }

    #[test]
    fn f_12_4_genera_la_pr_con_los_commits_del_rango_en_streaming() {
        let s = setup_with(
            FakeAi::new(Ok(
                "feat(ui): mejora el login\n\n## Qué cambia\n- Añade un botón".into(),
            )),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let (ctx, chunks) = capturing_ctx();
        let out = run_with(
            &GeneratePullRequestHandler::new(
                s.store.clone(),
                s.secrets.clone(),
                s.registry.clone(),
                s.source.clone(),
            ),
            GeneratePullRequest {
                repo: "/r".into(),
                base: "main".into(),
                head: "feature/x".into(),
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(out.title, "feat(ui): mejora el login");
        assert_eq!(out.body, "## Qué cambia\n- Añade un botón");
        assert!(chunks.lock().unwrap().concat().contains("mejora"));
        assert_eq!(
            *s.source.calls.lock().unwrap(),
            ["range:/r:main..feature/x", "branch:/r:main...feature/x"]
        );
        let req = s.ai.requests()[0].0.clone();
        assert_eq!(req.max_tokens, 1800);
        assert!(
            req.system.contains("Conventional Commits")
                && req.system.contains("español")
                && req.system.contains("never invent")
        );
        let content = &req.messages[0].content;
        assert!(content.contains("Commits in main..feature/x"));
        assert!(content.contains("- abc1234 feat: uno"));
        assert!(content.contains("- def5678 fix: dos"));
        assert!(content.contains("Condensed diff"));
    }

    #[test]
    fn f_12_4_respeta_idioma_y_conventional_commits_desactivado() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let prefs = UpdateAiPreferences {
            language: Language::En,
            conventional_commits: false,
        };
        run(&UpdateAiPreferencesHandler::new(s.store.clone()), prefs).unwrap();
        s.generate_pull_request(GeneratePullRequest {
            repo: "/r".into(),
            base: "main".into(),
            head: "feature/x".into(),
        })
        .unwrap();
        let system = s.ai.requests()[0].0.system.clone();
        assert!(system.contains("English"));
        assert!(!system.contains("Conventional Commits"));
        assert!(system.contains("concise imperative title"));
    }

    #[test]
    fn f_12_4_sin_commits_o_sin_proveedor_da_un_error_claro() {
        let s = setup_with(
            FakeAi::default(),
            FakeSource {
                range_commits: vec![],
                ..Default::default()
            },
        );
        s.configure("m", Some(KEY), true).unwrap();
        let e = s
            .generate_pull_request(GeneratePullRequest {
                repo: "/r".into(),
                base: "main".into(),
                head: "feature/x".into(),
            })
            .unwrap_err();
        assert_eq!(e.code, "ai.no-commits");
        assert_eq!(
            e.message,
            "La rama feature/x no tiene commits respecto a main"
        );
        assert!(s.ai.requests().is_empty());
        assert_eq!(
            *s.source.calls.lock().unwrap(),
            ["range:/r:main..feature/x"]
        );

        let s = setup();
        let e = s
            .generate_pull_request(GeneratePullRequest {
                repo: "/r".into(),
                base: "main".into(),
                head: "feature/x".into(),
            })
            .unwrap_err();
        assert_eq!(e.code, "ai.not-configured");
        assert!(s.source.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn f_12_4_valida_ramas_y_respuesta_vacia_sin_llamar_a_la_ia() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let e = s
            .generate_pull_request(GeneratePullRequest {
                repo: "/r".into(),
                base: "main".into(),
                head: "main".into(),
            })
            .unwrap_err();
        assert_eq!(e.code, "ai.same-branches");
        assert!(s.source.calls.lock().unwrap().is_empty());
        assert!(s.ai.requests().is_empty());
        let e = s
            .generate_pull_request(GeneratePullRequest {
                repo: "/r".into(),
                base: " ".into(),
                head: "feature/x".into(),
            })
            .unwrap_err();
        assert_eq!(e.code, "ai.branch-required");

        let s = setup_with(FakeAi::new(Ok("   ".into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        assert_eq!(
            s.generate_pull_request(GeneratePullRequest {
                repo: "/r".into(),
                base: "main".into(),
                head: "feature/x".into(),
            })
            .unwrap_err()
            .code,
            "ai.empty-response"
        );
    }

    #[test]
    fn f_12_7_chat_informa_del_modelo_que_respondio() {
        // #222: `openrouter/free` enruta a un modelo concreto; la respuesta dice cuál.
        let mut ai = FakeAi::new(Ok("hola".into()));
        ai.reported_model = Some("google/gemma-3-27b-it:free".into());
        let s = setup_with(ai, FakeSource::default());
        s.configure("openrouter/free", Some(KEY), true).unwrap();
        let reply = s
            .chat(Chat {
                intent: None,
                repo: Some("/r".into()),
                messages: vec![user("hola")],
                attachments: vec![],
            })
            .unwrap();
        assert_eq!(
            reply,
            ChatReplyDto {
                findings: Vec::new(),
                text: "hola".into(),
                model: "google/gemma-3-27b-it:free".into()
            }
        );
    }

    #[test]
    fn i392_explicar_commit_adjunta_el_commit_y_devuelve_hallazgos_validados() {
        let answer = "Añade la caché.\n\n```arka-findings\n{\"findings\":[{\"kind\":\"risk\",\"title\":\"Sin límite\",\"detail\":\"Crece sin tope.\",\"file\":\"src/c.rs\",\"line\":9}]}\n```";
        let s = setup_with(FakeAi::new(Ok(answer.into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        let reply = s
            .chat(Chat {
                intent: Some(ChatIntentDto::ExplainCommit {
                    hash: "abc1234def".into(),
                }),
                repo: Some("/r/arka".into()),
                messages: vec![user("Explica el commit `abc1234`")],
                attachments: vec![],
            })
            .unwrap();
        assert_eq!(reply.text, "Añade la caché.");
        assert_eq!(reply.findings.len(), 1);
        assert_eq!(reply.findings[0].line, Some(9));
        let req = s.ai.requests()[0].0.clone();
        assert!(req.system.contains("arka-findings"));
        assert!(
            req.messages[0].content.contains("Commit abc1234"),
            "el commit va adjunto aunque la UI no lo mande"
        );
    }

    #[test]
    fn f_12_7_chat_adjunta_contexto_del_repo() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let msg = Chat {
            intent: None,
            repo: Some("/r/arka".into()),
            messages: vec![user("Explica")],
            attachments: vec![attachment(ChatAttachmentKind::Unstaged, None)],
        };
        assert_eq!(
            s.chat(msg).unwrap(),
            ChatReplyDto {
                findings: Vec::new(),
                text: "feat(ui): añade botón\n\n- Detalle".into(),
                model: "m".into()
            },
            "sin modelo informado, el configurado"
        );
        let req = s.ai.requests()[0].0.clone();
        assert!(req.messages[0].content.contains("Cambios sin preparar"));
        assert!(req.system.contains("arka"));
        assert_eq!(req.max_tokens, 8192);
    }

    #[test]
    fn f_12_7_chat_valida_mensajes_y_resuelve_todos_los_tipos_de_adjunto() {
        let s = setup_with(FakeAi::new(Ok("ok".into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        let empty = Chat {
            intent: None,
            repo: None,
            messages: vec![],
            attachments: vec![],
        };
        assert_eq!(s.chat(empty).unwrap_err().code, "ai.invalid-chat");
        let from_assistant = Chat {
            intent: None,
            repo: None,
            messages: vec![ChatMessageDto {
                findings: Vec::new(),
                role: ChatRole::Assistant,
                content: "x".into(),
                model: None,
                steps: Vec::new(),
            }],
            attachments: vec![],
        };
        assert_eq!(s.chat(from_assistant).unwrap_err().code, "ai.invalid-chat");
        let msg = Chat {
            intent: None,
            repo: Some("C:\\repos\\arka".into()),
            messages: vec![user("hola")],
            attachments: vec![
                attachment(ChatAttachmentKind::Staged, None),
                attachment(ChatAttachmentKind::Commit, Some("abcdef1234")),
                attachment(ChatAttachmentKind::File, Some("a.ts")),
            ],
        };
        assert_eq!(s.chat(msg).unwrap().text, "ok");
        assert_eq!(
            *s.source.calls.lock().unwrap(),
            [
                "staged:C:\\repos\\arka",
                "commit:C:\\repos\\arka:abcdef1234",
                "file:C:\\repos\\arka:a.ts"
            ]
        );
        let req = s.ai.requests()[0].0.clone();
        let content = &req.messages[0].content;
        assert!(
            content.contains("### Cambios en staged")
                && content.contains("### Commit abcdef1")
                && content.contains("### Archivo a.ts")
        );
        assert!(req.system.contains("\"arka\""));
    }

    #[test]
    fn f_12_7_preguntar_por_cambios_pendientes_adjunta_estado_y_diffs_en_vivo() {
        let s = setup_with(FakeAi::new(Ok("ok".into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        let msg = Chat {
            intent: None,
            repo: Some("/r/arka".into()),
            messages: vec![user("Revisa los cambios pendientes.")],
            attachments: vec![],
        };
        s.chat(msg).unwrap();
        let calls = s.source.calls.lock().unwrap().clone();
        assert!(calls.contains(&"status:/r/arka".to_string()));
        assert!(calls.contains(&"staged:/r/arka".to_string()));
        assert!(calls.contains(&"unstaged:/r/arka".to_string()));
        assert!(calls.contains(&"file:/r/arka:nuevo.ts".to_string()));
        let req = s.ai.requests()[0].0.clone();
        let content = &req.messages[0].content;
        assert!(content.contains("### Cambios pendientes"));
        assert!(content.contains("?? nuevo.ts"));
        assert!(content.contains("diff --git a/a.ts"));
        assert!(content.contains("diff --git a/b.ts"));
        assert!(content.contains("contenido"));
        assert!(req.system.contains("git status"));
    }

    #[test]
    fn f_12_7_los_cambios_pendientes_no_leen_archivos_nuevos_sensibles() {
        let source = FakeSource {
            status: "## main\n?? .env\n?? certs/server.pem\n?? nuevo.ts".into(),
            ..FakeSource::default()
        };
        let s = setup_with(FakeAi::new(Ok("ok".into())), source);
        s.configure("m", Some(KEY), true).unwrap();
        s.chat(Chat {
            intent: None,
            repo: Some("/r/arka".into()),
            messages: vec![user("Revisa los cambios pendientes.")],
            attachments: vec![],
        })
        .unwrap();
        let calls = s.source.calls.lock().unwrap().clone();
        assert!(calls.contains(&"file:/r/arka:nuevo.ts".to_string()));
        assert!(
            !calls
                .iter()
                .any(|c| c.ends_with(".env") || c.ends_with(".pem"))
        );
        let content = s.ai.requests()[0].0.messages[0].content.clone();
        assert!(content.contains("excluido"), "nunca se omite en silencio");
        assert!(content.contains(".env"));
    }

    const GH_TOKEN: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";

    fn sensitive_source() -> FakeSource {
        FakeSource {
            status: "## main\nA  .env\n M config/credentials.yml\n M app.ts".into(),
            staged: "diff --git a/.env b/.env\nnew file mode 100644\n+DB_PASSWORD=hunter2hunter2\n"
                .into(),
            unstaged: format!(
                "diff --git a/config/credentials.yml b/config/credentials.yml\n+aws: AKIAABCDEFGHIJKLMNOP\n\
                 diff --git a/app.ts b/app.ts\n+const t = \"{GH_TOKEN}\";\n"
            ),
            ..FakeSource::default()
        }
    }

    #[test]
    fn f_12_7_los_diffs_automaticos_excluyen_rutas_sensibles_y_redactan_el_resto() {
        let s = setup_with(FakeAi::new(Ok("ok".into())), sensitive_source());
        s.configure("m", Some(KEY), true).unwrap();
        s.chat(Chat {
            intent: None,
            repo: Some("/r/arka".into()),
            messages: vec![user("Revisa mis cambios")],
            attachments: vec![],
        })
        .unwrap();
        let content = s.ai.requests()[0].0.messages[0].content.clone();
        assert!(!content.contains("hunter2"), "{content}");
        assert!(!content.contains("AKIAABCDEFGHIJKLMNOP"), "{content}");
        assert!(!content.contains("diff --git a/.env"), "{content}");
        assert!(
            !content.contains("diff --git a/config/credentials.yml"),
            "{content}"
        );
        assert!(!content.contains(GH_TOKEN), "{content}");
        assert!(content.contains("diff --git a/app.ts"), "{content}");
        assert!(content.contains("[redacted github token]"), "{content}");
        assert!(
            content.contains("excluido por la política de secretos")
                && content.contains(".env")
                && content.contains("config/credentials.yml"),
            "nunca se omite en silencio: {content}"
        );
    }

    #[test]
    fn audit_8_el_chat_y_su_preview_redactan_el_home_inyectado() {
        let source = FakeSource {
            status: "## main\n M app.ts".into(),
            staged: "diff --git a/app.ts b/app.ts\n+const p = \"/home/ana/secreto/app.ts\";\n"
                .into(),
            ..FakeSource::default()
        };
        let s = setup_with(FakeAi::new(Ok("ok".into())), source);
        s.configure("m", Some(KEY), true).unwrap();
        let policy = SecretsPolicy::new("/home/ana");
        run(
            &ChatHandler::new(
                s.store.clone(),
                s.secrets.clone(),
                s.registry.clone(),
                s.source.clone(),
            )
            .with_secrets_policy(policy.clone()),
            Chat {
                intent: None,
                repo: Some("/r/arka".into()),
                messages: vec![user("Revisa mis cambios")],
                attachments: vec![],
            },
        )
        .unwrap();
        let content = s.ai.requests()[0].0.messages[0].content.clone();
        assert!(!content.contains("/home/ana"), "{content}");
        assert!(content.contains("$HOME/secreto/app.ts"), "{content}");

        let out = block_on(run_agent_tool(
            "git",
            &serde_json::json!({ "kind": "staged" }),
            "/r",
            "revisa",
            &crate::memory::application::fakes::FakeFacade::default(),
            s.source.as_ref(),
            &policy,
        ))
        .unwrap();
        assert!(!out.text.contains("/home/ana"), "{}", out.text);
    }

    #[test]
    fn f_22_1_la_herramienta_git_excluye_diffs_de_rutas_sensibles() {
        use crate::memory::application::fakes::FakeFacade;
        let source = sensitive_source();
        for kind in ["staged", "unstaged", "status"] {
            let out = block_on(run_agent_tool(
                "git",
                &serde_json::json!({ "kind": kind }),
                "/r",
                "revisa",
                &FakeFacade::default(),
                &source,
                &SecretsPolicy::default(),
            ))
            .unwrap();
            assert!(!out.text.contains("hunter2"), "{kind}: {}", out.text);
            assert!(
                !out.text.contains("AKIAABCDEFGHIJKLMNOP"),
                "{kind}: {}",
                out.text
            );
            assert!(!out.text.contains(GH_TOKEN), "{kind}: {}", out.text);
        }
        let out = block_on(run_agent_tool(
            "git",
            &serde_json::json!({ "kind": "unstaged" }),
            "/r",
            "revisa",
            &FakeFacade::default(),
            &source,
            &SecretsPolicy::default(),
        ))
        .unwrap();
        assert!(out.text.contains("diff --git a/app.ts"));
        assert!(out.text.contains("config/credentials.yml") && out.text.contains("excluido"));
    }

    #[test]
    fn filtrar_diff_quita_bloques_denegados_y_conserva_la_cabecera() {
        let policy = SecretsPolicy::default();
        let diff = "commit abc\nAuthor: x\n\ndiff --git a/src/a.rs b/src/a.rs\n+a\n\
                    diff --git a/old.txt b/certs/server.pem\n+k\n\
                    diff --git \"a/.env\" \"b/.env\"\n+s\n";
        let (kept, denied) = filter_denied_diff(diff, &policy);
        assert_eq!(
            kept,
            "commit abc\nAuthor: x\n\ndiff --git a/src/a.rs b/src/a.rs\n+a\n"
        );
        assert_eq!(
            denied,
            vec!["certs/server.pem".to_string(), ".env".to_string()]
        );
        let (same, none) = filter_denied_diff("sin diffs", &policy);
        assert_eq!((same.as_str(), none.len()), ("sin diffs", 0));
    }

    #[test]
    fn f_12_7_el_status_automatico_se_recorta_y_avisa() {
        let mut status = String::from("## main\n");
        for i in 0..5_000 {
            status.push_str(&format!("?? vendor/pkg{i}/\n"));
        }
        let source = FakeSource {
            status,
            ..FakeSource::default()
        };
        let att = block_on(pending_changes_attachment(
            &source,
            "/r",
            &SecretsPolicy::default(),
        ))
        .unwrap();
        assert!(att.content.len() < 30_000, "{}", att.content.len());
        assert!(att.content.contains("[truncado]"));
    }

    #[test]
    fn f_12_7_la_intencion_de_cambios_se_detecta_por_palabra() {
        for yes in [
            "Revisa los cambios pendientes.",
            "¿Qué cambios tengo sin commitear?",
            "revisa mis cambios",
            "explain the diff",
            "show my changes",
            "what changed?",
            "genera el mensaje de commit",
            "write a commit message",
            "qué hay en stage",
            "archivos modificados",
            "git status por favor",
        ] {
            assert!(asks_about_pending_changes(yes), "{yes}");
        }
        for no in [
            "explica el exchange de monedas",
            "actualiza el changelog",
            "what is the difference between a and b",
            "el intercambio de datos",
            "hola",
            "backstage pass",
        ] {
            assert!(!asks_about_pending_changes(no), "{no}");
        }
    }

    #[test]
    fn f_12_7_sin_intencion_o_con_chips_de_cambios_no_duplica_el_contexto() {
        let s = setup_with(FakeAi::new(Ok("ok".into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        s.chat(Chat {
            intent: None,
            repo: Some("/r/arka".into()),
            messages: vec![user("hola")],
            attachments: vec![],
        })
        .unwrap();
        s.chat(Chat {
            intent: None,
            repo: Some("/r/arka".into()),
            messages: vec![user("Revisa mis cambios")],
            attachments: vec![attachment(ChatAttachmentKind::Staged, None)],
        })
        .unwrap();
        assert_eq!(*s.source.calls.lock().unwrap(), ["staged:/r/arka"]);
    }

    #[test]
    fn f_12_7_la_vista_previa_cuenta_los_cambios_pendientes_automaticos() {
        let s = setup();
        let preview = s
            .preview(ChatContextPreview {
                repo: Some("/r/arka".into()),
                text: "¿Qué cambios tengo sin commitear?".into(),
                attachments: vec![],
            })
            .unwrap();
        assert!(
            preview
                .attachments
                .iter()
                .any(|a| a.label.starts_with("Cambios pendientes") && a.characters > 0)
        );
    }

    #[test]
    fn f_12_7_chat_sin_repo_ignora_los_adjuntos() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let msg = Chat {
            intent: None,
            repo: None,
            messages: vec![user("hola")],
            attachments: vec![attachment(ChatAttachmentKind::Staged, None)],
        };
        s.chat(msg).unwrap();
        assert!(s.source.calls.lock().unwrap().is_empty());
        assert_eq!(s.ai.requests()[0].0.messages[0].content, "hola");
    }

    #[test]
    fn f_12_7_resuelve_rama_conflictos_y_pr_y_la_vista_previa_los_cuenta() {
        let s = setup();
        let msg = ChatContextPreview {
            repo: Some("/r/arka".into()),
            text: "Explícame los conflictos".into(),
            attachments: vec![
                attachment(ChatAttachmentKind::Staged, None),
                attachment(ChatAttachmentKind::Branch, Some("main...feature/x")),
                attachment(ChatAttachmentKind::PullRequest, Some("7")),
                attachment(ChatAttachmentKind::Conflicts, None),
            ],
        };
        let preview = s.preview(msg).unwrap();
        assert_eq!(preview.attachments.len(), 4);
        assert_eq!(
            preview
                .attachments
                .iter()
                .map(|a| a.label.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Cambios en staged",
                "Rama main...feature/x",
                "Pull request #7",
                "Conflictos abiertos",
            ]
        );
        assert!(preview.characters > 0);
        assert_eq!(
            preview.estimated_tokens,
            crate::assistant::domain::estimate_tokens(preview.characters as usize)
        );
        assert!(preview.attachments.iter().all(|a| a.characters > 0));
        let calls = s.source.calls.lock().unwrap().clone();
        assert!(calls.contains(&"branch:/r/arka:main...feature/x".to_string()));
        assert!(calls.contains(&"pr:/r/arka:7".to_string()));
        assert!(calls.contains(&"conflicts:/r/arka".to_string()));
        assert!(calls.contains(&"file:/r/arka:a.ts".to_string()));
    }

    #[test]
    fn f_12_7_la_pr_no_disponible_no_rompe_el_contexto() {
        struct NoGh(Arc<FakeSource>);
        #[async_trait]
        impl RepoTextSource for NoGh {
            async fn staged_diff(&self, repo: &str) -> AppResult<String> {
                self.0.staged_diff(repo).await
            }
            async fn unstaged_diff(&self, repo: &str) -> AppResult<String> {
                self.0.unstaged_diff(repo).await
            }
            async fn working_tree_status(&self, repo: &str) -> AppResult<String> {
                self.0.working_tree_status(repo).await
            }
            async fn commit_patch(&self, repo: &str, hash: &str) -> AppResult<String> {
                self.0.commit_patch(repo, hash).await
            }
            async fn commit_context(
                &self,
                repo: &str,
                hash: &str,
            ) -> AppResult<crate::assistant::application::ports::CommitContext> {
                self.0.commit_context(repo, hash).await
            }
            async fn commits_between(
                &self,
                repo: &str,
                base: &str,
                head: &str,
            ) -> AppResult<Vec<String>> {
                self.0.commits_between(repo, base, head).await
            }
            async fn file_content(&self, repo: &str, path: &str) -> AppResult<String> {
                self.0.file_content(repo, path).await
            }
            async fn branch_diff(&self, repo: &str, base: &str, head: &str) -> AppResult<String> {
                self.0.branch_diff(repo, base, head).await
            }
            async fn current_branch(&self, repo: &str) -> AppResult<String> {
                self.0.current_branch(repo).await
            }
            async fn recent_commits(&self, repo: &str) -> AppResult<String> {
                self.0.recent_commits(repo).await
            }
            async fn conflicted_files(&self, repo: &str) -> AppResult<Vec<String>> {
                self.0.conflicted_files(repo).await
            }
            async fn pull_request_text(
                &self,
                _repo: &str,
                _number: Option<u32>,
            ) -> AppResult<String> {
                Err(DomainError::new(
                    "gh.not-installed",
                    "No se encuentra GitHub CLI.",
                ))
            }
        }
        let source = Arc::new(FakeSource::default());
        let h = ChatContextPreviewHandler::new(Arc::new(NoGh(source)));
        let preview = run(
            &h,
            ChatContextPreview {
                repo: Some("/r".into()),
                text: "hola".into(),
                attachments: vec![attachment(ChatAttachmentKind::PullRequest, None)],
            },
        )
        .unwrap();
        assert_eq!(preview.attachments[0].label, "Pull request actual");
        assert!(preview.attachments[0].characters > 0);
    }

    #[test]
    fn f_12_8_resuelve_las_variables_con_el_contexto_actual() {
        let s = setup();
        let text = s
            .render(
                "/r",
                "Rama {{branch}}\n{{diff}}\n{{commits}}\n{{desconocida}}",
            )
            .unwrap();
        assert!(text.contains("Rama feature/x"));
        assert!(text.contains("diff --git a/a.ts"));
        assert!(text.contains("- feat: uno"));
        assert!(text.ends_with("{{desconocida}}"));
        let calls = s.source.calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![
                "current:/r".to_string(),
                "staged:/r".to_string(),
                "commits:/r".to_string()
            ]
        );
    }

    #[test]
    fn f_12_8_si_no_hay_staged_usa_el_diff_sin_preparar() {
        let s = setup_with(
            FakeAi::default(),
            FakeSource {
                staged: "  \n".into(),
                ..Default::default()
            },
        );
        let text = s.render("/r", "{{diff}}").unwrap();
        assert!(text.contains("b.ts"));
    }

    #[test]
    fn f_12_8_la_biblioteca_permite_crear_editar_y_borrar() {
        let s = setup();
        assert_eq!(s.prompts().prompts.len(), 3);
        let created = s
            .save_prompt(SaveChatPrompt {
                id: None,
                name: "  Mi prompt  ".into(),
                body: "Mira {{diff}}".into(),
            })
            .unwrap();
        assert_eq!(created, "id-1");
        let find = |id: &str| {
            s.prompts()
                .prompts
                .into_iter()
                .find(|p| p.id == id)
                .unwrap()
        };
        assert_eq!(find("id-1").name, "Mi prompt");
        assert!(!find("id-1").builtin);
        assert_eq!(s.prompts().prompts.len(), 4);
        let edited = s
            .save_prompt(SaveChatPrompt {
                id: Some("id-1".into()),
                name: "Editado".into(),
                body: "Nuevo".into(),
            })
            .unwrap();
        assert_eq!(edited, "id-1");
        assert_eq!(find("id-1").name, "Editado");
        assert_eq!(s.prompts().prompts.len(), 4);
        assert_eq!(
            s.save_prompt(SaveChatPrompt {
                id: Some("no-existe".into()),
                name: "x".into(),
                body: "y".into()
            })
            .unwrap_err()
            .code,
            "prompt.not-found"
        );
        assert_eq!(
            s.save_prompt(SaveChatPrompt {
                id: None,
                name: " ".into(),
                body: "y".into()
            })
            .unwrap_err()
            .code,
            "prompt.name-required"
        );
        s.delete_prompt("id-1").unwrap();
        assert_eq!(s.prompts().prompts.len(), 3);
        assert_eq!(
            s.delete_prompt("id-1").unwrap_err().code,
            "prompt.not-found"
        );
        s.delete_prompt(BUILTIN_REVIEW_DIFF).unwrap();
        assert!(
            !s.prompts()
                .prompts
                .iter()
                .any(|p| p.id == BUILTIN_REVIEW_DIFF)
        );
    }

    #[test]
    fn f_12_10_guarda_lista_carga_y_borra_conversaciones_por_repo() {
        let s = setup();
        let saved = s
            .save_history(ChatHistorySave {
                repo: "/r/arka".into(),
                id: None,
                title: None,
                messages: vec![user("¿Qué cambia en esta rama?")],
                attachments: vec![attachment(ChatAttachmentKind::Staged, None)],
            })
            .unwrap();
        assert_eq!(saved.id, "id-1");
        assert_eq!(saved.title, "¿Qué cambia en esta rama?");
        assert_eq!(saved.created_at, "2026-12-05T10:00:00.000Z");
        assert_eq!(saved.updated_at, saved.created_at);
        let list = s.history("/r/arka");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].message_count, 1);
        assert_eq!(list[0].attachment_count, 1);
        assert!(s.history("/otro").is_empty());

        let updated = s
            .save_history(ChatHistorySave {
                repo: "/r/arka".into(),
                id: Some(saved.id.clone()),
                title: Some("Título propio".into()),
                messages: vec![
                    user("¿Qué cambia en esta rama?"),
                    ChatMessageDto {
                        findings: Vec::new(),
                        role: ChatRole::Assistant,
                        content: "Cambia el login".into(),
                        model: None,
                        steps: Vec::new(),
                    },
                ],
                attachments: vec![],
            })
            .unwrap();
        assert_eq!(updated.id, saved.id);
        assert_eq!(updated.title, "Título propio");
        assert_eq!(updated.created_at, saved.created_at);
        assert_eq!(s.history("/r/arka")[0].message_count, 2);

        let loaded = s.history_get("/r/arka", &saved.id).unwrap();
        assert_eq!(loaded.messages.len(), 2);
        assert!(s.history_get("/otro", &saved.id).is_none());
        s.delete_history("/r/arka", &saved.id).unwrap();
        assert!(s.history_get("/r/arka", &saved.id).is_none());
        assert_eq!(
            s.delete_history("/r/arka", &saved.id).unwrap_err().code,
            "chat.not-found"
        );
        let json = serde_json::to_string(&block_on(s.history.load()).unwrap()).unwrap();
        assert!(!json.contains("apiKey") && !json.contains("sk-"));
    }

    #[test]
    fn i392_renombra_y_archiva_conversaciones_guardadas() {
        let s = setup();
        let saved = s
            .save_history(ChatHistorySave {
                repo: "/r/arka".into(),
                id: None,
                title: None,
                messages: vec![user("hola")],
                attachments: vec![],
            })
            .unwrap();
        assert!(!saved.archived);

        s.rename_history("/r/arka", &saved.id, "  Título nuevo  ")
            .unwrap();
        assert_eq!(
            s.history_get("/r/arka", &saved.id).unwrap().title,
            "Título nuevo"
        );
        assert_eq!(s.history("/r/arka")[0].title, "Título nuevo");
        assert_eq!(
            s.rename_history("/r/arka", &saved.id, " ")
                .unwrap_err()
                .code,
            "chat.title-required"
        );
        assert_eq!(
            s.rename_history("/otro", &saved.id, "X").unwrap_err().code,
            "chat.not-found"
        );

        s.archive_history("/r/arka", &saved.id, true).unwrap();
        assert!(s.history_get("/r/arka", &saved.id).unwrap().archived);
        assert!(s.history("/r/arka")[0].archived);
        assert_eq!(
            s.archive_history("/otro", &saved.id, true)
                .unwrap_err()
                .code,
            "chat.not-found"
        );
        // Guardar de nuevo una conversación archivada conserva su estado.
        let updated = s
            .save_history(ChatHistorySave {
                repo: "/r/arka".into(),
                id: Some(saved.id.clone()),
                title: None,
                messages: vec![user("hola"), user("sigo")],
                attachments: vec![],
            })
            .unwrap();
        assert!(updated.archived);
        s.archive_history("/r/arka", &saved.id, false).unwrap();
        assert!(!s.history_get("/r/arka", &saved.id).unwrap().archived);
    }

    #[test]
    fn f_12_10_rechaza_conversaciones_vacias_o_con_id_desconocido() {
        let s = setup();
        assert_eq!(
            s.save_history(ChatHistorySave {
                repo: "/r".into(),
                id: None,
                title: None,
                messages: vec![],
                attachments: vec![],
            })
            .unwrap_err()
            .code,
            "chat.empty"
        );
        assert_eq!(
            s.save_history(ChatHistorySave {
                repo: " ".into(),
                id: None,
                title: None,
                messages: vec![user("hola")],
                attachments: vec![],
            })
            .unwrap_err()
            .code,
            "chat.repo-required"
        );
        assert_eq!(
            s.save_history(ChatHistorySave {
                repo: "/r".into(),
                id: Some("id-9".into()),
                title: None,
                messages: vec![user("hola")],
                attachments: vec![],
            })
            .unwrap_err()
            .code,
            "chat.not-found"
        );
    }

    #[test]
    fn f_12_1_listar_modelos_y_probar_conexion() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let models = run(
            &ListModelsHandler::new(s.secrets.clone(), s.registry.clone()),
            ListModels {
                kind: AiProviderKind::Openrouter,
            },
        );
        assert_eq!(
            models.unwrap(),
            vec![AiModelDto {
                id: "m1".into(),
                name: "Modelo 1".into(),
                context_length: None
            }]
        );
        let t = Arc::new(AtomicU64::new(0));
        let tc = t.clone();
        let now: MonotonicMs = Arc::new(move || tc.fetch_add(120, Ordering::SeqCst) + 120);
        let h =
            TestConnectionHandler::new(s.store.clone(), s.secrets.clone(), s.registry.clone(), now);
        assert_eq!(
            run(
                &h,
                TestConnection {
                    kind: AiProviderKind::Openrouter
                }
            ),
            Ok(LatencyDto { latency_ms: 120 })
        );
        let ping = s.ai.requests()[0].0.clone();
        assert_eq!((ping.model.as_str(), ping.max_tokens), ("m", 16));
        let e = run(
            &h,
            TestConnection {
                kind: AiProviderKind::Anthropic,
            },
        )
        .unwrap_err();
        assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            (
                "ai.not-configured",
                "Falta la clave API de Anthropic (Claude)"
            )
        );
    }

    #[test]
    fn f_12_1_probar_conexion_propaga_el_error_del_proveedor() {
        let s = setup_with(
            FakeAi::new(Err(DomainError::new("ai.invalid-key", "x"))),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let h = TestConnectionHandler::new(
            s.store.clone(),
            s.secrets.clone(),
            s.registry.clone(),
            Arc::new(|| 0),
        );
        assert_eq!(
            run(
                &h,
                TestConnection {
                    kind: AiProviderKind::Openrouter
                }
            )
            .unwrap_err()
            .code,
            "ai.invalid-key"
        );
    }

    #[test]
    fn f_12_1_quitar_clave_borra_el_llavero_y_cambia_de_proveedor_activo() {
        let s = setup();
        s.configure("openrouter/free", Some(KEY), true).unwrap();
        run(
            &ConfigureProviderHandler::new(s.store.clone(), s.secrets.clone()),
            ConfigureProvider {
                kind: AiProviderKind::Openai,
                model: "gpt-5".into(),
                api_key: Some("sk-xxxxxxxxxxxxxxxx".into()),
                activate: false,
            },
        )
        .unwrap();
        let remove = RemoveProviderKeyHandler::new(s.store.clone(), s.secrets.clone());
        let settings = || {
            run(
                &AiSettingsQueryHandler::new(s.store.clone(), s.secrets.clone()),
                AiSettings,
            )
            .unwrap()
        };
        let configured = |d: &AiSettingsDto, k| {
            d.providers
                .iter()
                .find(|p| p.kind == k)
                .is_some_and(|p| p.configured)
        };

        run(
            &remove,
            RemoveProviderKey {
                kind: AiProviderKind::Openrouter,
            },
        )
        .unwrap();
        let d = settings();
        assert!(!configured(&d, AiProviderKind::Openrouter));
        assert!(configured(&d, AiProviderKind::Openai));
        assert_eq!(
            d.active_provider,
            Some(AiProviderKind::Openai),
            "el activo pasa al otro configurado"
        );

        // quitar una clave que no es la activa no cambia el activo; sin ninguna, no queda activo
        run(
            &remove,
            RemoveProviderKey {
                kind: AiProviderKind::Openai,
            },
        )
        .unwrap();
        assert_eq!(settings().active_provider, None);
    }

    #[test]
    fn f_12_1_probar_conexion_acepta_modelos_razonadores_que_responden_sin_texto() {
        // openrouter/free enruta a modelos razonadores: con el ping mínimo agotan los tokens razonando
        // (`ai.truncated`) o devuelven solo razonamiento (`ai.reasoning-only`). La clave, el modelo y la
        // red funcionan: la conexión es correcta.
        for code in ["ai.truncated", "ai.reasoning-only"] {
            let s = setup_with(
                FakeAi::new(Err(DomainError::new(code, "sin texto"))),
                FakeSource::default(),
            );
            s.configure("openrouter/free", Some(KEY), true).unwrap();
            let h = TestConnectionHandler::new(
                s.store.clone(),
                s.secrets.clone(),
                s.registry.clone(),
                Arc::new(|| 7),
            );
            assert_eq!(
                run(
                    &h,
                    TestConnection {
                        kind: AiProviderKind::Openrouter
                    }
                ),
                Ok(LatencyDto { latency_ms: 0 }),
                "{code}"
            );
        }
        // una respuesta realmente vacía sigue siendo un error
        let s = setup_with(
            FakeAi::new(Err(DomainError::new("ai.empty-response", "x"))),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let h = TestConnectionHandler::new(
            s.store.clone(),
            s.secrets.clone(),
            s.registry.clone(),
            Arc::new(|| 0),
        );
        assert_eq!(
            run(
                &h,
                TestConnection {
                    kind: AiProviderKind::Openrouter
                }
            )
            .unwrap_err()
            .code,
            "ai.empty-response"
        );
    }

    #[test]
    fn f_12_1_lista_de_modelos_sin_clave_o_sin_proveedor() {
        let secrets = Arc::new(MemorySecrets::default());
        let registry = Arc::new(AiProviderRegistry::new(vec![Arc::new(FakeAi::default())]));
        let models = run(
            &ListModelsHandler::new(secrets.clone(), registry),
            ListModels {
                kind: AiProviderKind::Openrouter,
            },
        )
        .unwrap();
        assert_eq!(models[0].id, "anthropic/claude-opus-5.5");
        let empty = Arc::new(AiProviderRegistry::new(vec![]));
        let e = run(
            &ListModelsHandler::new(secrets, empty),
            ListModels {
                kind: AiProviderKind::Openrouter,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "ai.unknown-provider");
    }

    fn conflict_source() -> Arc<FakeConflicts> {
        let source = FakeConflicts::default();
        source.contexts.lock().unwrap().insert(
            "a.txt".into(),
            ConflictContext {
                path: "a.txt".into(),
                ours: "nuestro\n".into(),
                theirs: "suyo\n".into(),
                base: Some("base\n".into()),
                ours_label: "main".into(),
                theirs_label: "feature".into(),
                commit_messages: vec!["feat: uno".into()],
            },
        );
        Arc::new(source)
    }

    fn conflict_handler(s: &Setup, source: Arc<FakeConflicts>) -> SuggestConflictResolutionHandler {
        SuggestConflictResolutionHandler::new(
            Completion::new(s.store.clone(), s.secrets.clone(), s.registry.clone()),
            source,
        )
    }

    #[test]
    fn f_07_3_la_propuesta_llega_pendiente_con_diff_y_explicacion() {
        let s = setup_with(
            FakeAi::new(Ok(
                "nuestro\n---EXPLANATION---\nSe conserva el cambio de main.".into(),
            )),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let source = conflict_source();
        let (ctx, chunks) = capturing_ctx();
        let out = run_with(
            &conflict_handler(&s, source.clone()),
            SuggestConflictResolution {
                repo: "/r".into(),
                path: "a.txt".into(),
                block: Some(0),
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(out.proposal, "nuestro");
        assert_eq!(out.explanation, "Se conserva el cambio de main.");
        assert_eq!(out.confidence, ConflictConfidenceDto::High);
        assert!(out.pending_review, "nunca se aplica sola");
        assert_eq!(*source.calls.lock().unwrap(), ["/r:a.txt:Some(0)"]);
        assert!(chunks.lock().unwrap().concat().contains("nuestro"));
        let req = s.ai.requests()[0].0.clone();
        assert!(req.system.contains("conflicting block"));
        let content = &req.messages[0].content;
        assert!(content.contains("COMMITS INVOLVED:\n- feat: uno"));
        assert!(content.contains("OURS (main):\nnuestro"));
        assert!(content.contains("THEIRS (feature):\nsuyo"));
        assert!(content.contains("BASE:\nbase"));
    }

    #[test]
    fn f_07_3_el_archivo_completo_usa_el_prompt_de_archivo() {
        let s = setup_with(
            FakeAi::new(Ok(
                "archivo entero\n---EXPLANATION---\nRevisa manualmente el resto.".into(),
            )),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let out = run(
            &conflict_handler(&s, conflict_source()),
            SuggestConflictResolution {
                repo: "/r".into(),
                path: "a.txt".into(),
                block: None,
            },
        )
        .unwrap();
        assert_eq!(out.confidence, ConflictConfidenceDto::Low);
        assert_eq!(out.block, None);
        assert!(s.ai.requests()[0].0.system.contains("whole merged file"));
    }

    #[test]
    fn f_07_3_sin_proveedor_o_con_respuesta_vacia_no_hay_propuesta() {
        let source = conflict_source();
        let s = setup();
        let e = run(
            &conflict_handler(&s, source.clone()),
            SuggestConflictResolution {
                repo: "/r".into(),
                path: "a.txt".into(),
                block: Some(0),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "ai.not-configured");
        assert!(source.calls.lock().unwrap().is_empty());

        let s = setup_with(FakeAi::new(Ok("   ".into())), FakeSource::default());
        s.configure("m", Some(KEY), true).unwrap();
        let e = run(
            &conflict_handler(&s, conflict_source()),
            SuggestConflictResolution {
                repo: "/r".into(),
                path: "a.txt".into(),
                block: Some(0),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "ai.empty-response");
    }

    #[test]
    fn f_07_4_resolver_todo_recorre_los_archivos_y_no_marca_nada() {
        let s = setup_with(
            FakeAi::new(Ok(
                "resuelto\n---EXPLANATION---\nSe combinan ambos cambios.".into(),
            )),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let source = conflict_source();
        source
            .conflicted
            .lock()
            .unwrap()
            .extend(["a.txt".into(), "b.txt".into()]);
        source.contexts.lock().unwrap().insert(
            "b.txt".into(),
            ConflictContext {
                path: "b.txt".into(),
                ours: "b-ours".into(),
                theirs: "b-theirs".into(),
                ..Default::default()
            },
        );
        let handler = ResolveAllConflictsHandler::new(
            Completion::new(s.store.clone(), s.secrets.clone(), s.registry.clone()),
            source.clone(),
        );
        let out = run(&handler, ResolveAllConflicts { repo: "/r".into() }).unwrap();
        assert_eq!(out.len(), 2);
        assert!(
            out.iter()
                .all(|f| f.suggestion.as_ref().is_some_and(|s| s.pending_review))
        );
        assert_eq!(
            *source.calls.lock().unwrap(),
            ["/r:a.txt:None", "/r:b.txt:None"]
        );
    }

    #[test]
    fn audit_9_resolver_todo_se_detiene_al_cancelar_y_propaga_la_cancelacion() {
        let s = setup_with(
            FakeAi::new(Ok("resuelto\n---EXPLANATION---\nok".into())),
            FakeSource::default(),
        );
        s.configure("m", Some(KEY), true).unwrap();
        let source = conflict_source();
        source
            .conflicted
            .lock()
            .unwrap()
            .extend(["a.txt".into(), "b.txt".into()]);
        let handler = ResolveAllConflictsHandler::new(
            Completion::new(s.store.clone(), s.secrets.clone(), s.registry.clone()),
            source.clone(),
        );
        let ctx = Ctx::default();
        ctx.cancel();
        let e = run_with(&handler, ResolveAllConflicts { repo: "/r".into() }, &ctx).unwrap_err();
        assert_eq!(e.code, "ai.cancelled");
        assert!(
            source.calls.lock().unwrap().is_empty(),
            "no debe pedir el contexto de ningún fichero tras cancelar"
        );
    }
}
