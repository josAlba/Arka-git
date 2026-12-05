//! Casos de uso de `assistant` (F-12).

use std::sync::Arc;

use arka_contract::{
    AiModelDto, AiProviderInfoDto, AiProviderKind, AiSettings, AiSettingsDto, Chat,
    ChatAttachmentDto, ChatAttachmentKind, ChatRole, CommitSuggestionDto, ConfigureProvider,
    ConflictConfidenceDto, ConflictFileSuggestionDto, ConflictSuggestionDto, GenerateCommitMessage,
    LatencyDto, ListModels, ResolveAllConflicts, SuggestConflictResolution, TestConnection,
    UpdateAiPreferences,
};
use async_trait::async_trait;

use super::ports::{
    AiCompletionPort, CompletionRequest, ConflictContext, ConflictContextSource, RepoTextSource,
    SecretStore, secret_key,
};
use crate::assistant::domain::{
    AiProviderConfig, AiSettingsState, Attachment, ConflictPrompt, Prompt, PromptBuilder,
    PromptMessage, parse_commit_suggestion, parse_conflict_suggestion, provider_info, providers,
};
use crate::shared::{AppResult, Ctx, DocumentStore, Handler, fail};
use crate::version_control::application::handlers::safe_diff_path;

/// Preferencias del asistente (sin claves).
pub type AiSettingsStore = dyn DocumentStore<AiSettingsState>;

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
        let active = self.active().await?;
        let req = CompletionRequest {
            model: active.model,
            system: prompt.system,
            messages: prompt.messages,
            max_tokens: prompt.max_tokens,
        };
        active.port.complete(req, &active.key, ctx).await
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

/// F-12.7: chat sobre el repo con contexto adjunto, en streaming.
pub struct ChatHandler {
    completion: Completion,
    source: Arc<dyn RepoTextSource>,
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
            source,
        }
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
                let hash = reference.unwrap_or("HEAD");
                (
                    format!("Commit {}", hash.chars().take(7).collect::<String>()),
                    self.source.commit_patch(repo, hash).await?,
                )
            }
            ChatAttachmentKind::File => {
                let path = reference.unwrap_or_default();
                (
                    format!("Archivo {path}"),
                    self.source.file_content(repo, path).await?,
                )
            }
        };
        Ok(Attachment { label, content })
    }
}

#[async_trait]
impl Handler<Chat> for ChatHandler {
    async fn handle(&self, p: Chat, ctx: &Ctx) -> AppResult<String> {
        if p.messages.last().is_none_or(|m| m.role != ChatRole::User) {
            return fail("ai.invalid-chat", "Escribe un mensaje");
        }
        let mut attachments = Vec::new();
        if let Some(repo) = &p.repo {
            for a in &p.attachments {
                attachments.push(self.resolve(repo, a).await?);
            }
        }
        let repo_name = p.repo.as_deref().and_then(|r| r.rsplit(['/', '\\']).next());
        let messages = p
            .messages
            .into_iter()
            .map(|m| PromptMessage {
                role: m.role,
                content: m.content,
            })
            .collect();
        self.completion
            .run(PromptBuilder::chat(repo_name, messages, &attachments), ctx)
            .await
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
            match self.file_suggestion(&p.repo, &path, ctx).await {
                Ok(item) => out.push(item),
                Err(e) if e.code == "ai.not-configured" => return Err(e),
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
        let mut s = self.store.load().await?;
        s.models.insert(p.kind, cfg.model);
        if p.activate || s.active_provider.is_none() {
            s.active_provider = Some(p.kind);
        }
        self.store.save(&s).await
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
        let s = AiSettingsState {
            language: p.language,
            conventional_commits: p.conventional_commits,
            ..self.store.load().await?
        };
        self.store.save(&s).await
    }
}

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
            }],
            max_tokens: 16,
        };
        let start = (self.now)();
        active
            .port
            .complete(req, &active.key, &Ctx::default())
            .await?;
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
    use futures::executor::block_on;

    use super::*;
    use crate::assistant::application::fakes::{
        FakeAi, FakeConflicts, FakeSource, MemorySecrets, UnavailableSecrets,
    };
    use crate::assistant::domain::AiSettingsState;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::shared::{AppResult, Ctx, DocumentStore, DomainError, InMemoryDocumentStore};

    const KEY: &str = "sk-or-v1-xxxxxxxxxxxx";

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
    }

    fn setup_with(ai: FakeAi, source: FakeSource) -> Setup {
        let ai = Arc::new(ai);
        Setup {
            store: Arc::new(InMemoryDocumentStore::new(AiSettingsState::default())),
            secrets: Arc::new(MemorySecrets::default()),
            registry: Arc::new(AiProviderRegistry::new(vec![ai.clone()])),
            ai,
            source: Arc::new(source),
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
        fn chat(&self, msg: Chat) -> AppResult<String> {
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
            role: ChatRole::User,
            content: content.into(),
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
    fn f_12_7_chat_adjunta_contexto_del_repo() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let msg = Chat {
            repo: Some("/r/arka".into()),
            messages: vec![user("Explica")],
            attachments: vec![attachment(ChatAttachmentKind::Unstaged, None)],
        };
        assert_eq!(s.chat(msg).unwrap(), "feat(ui): añade botón\n\n- Detalle");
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
            repo: None,
            messages: vec![],
            attachments: vec![],
        };
        assert_eq!(s.chat(empty).unwrap_err().code, "ai.invalid-chat");
        let from_assistant = Chat {
            repo: None,
            messages: vec![ChatMessageDto {
                role: ChatRole::Assistant,
                content: "x".into(),
            }],
            attachments: vec![],
        };
        assert_eq!(s.chat(from_assistant).unwrap_err().code, "ai.invalid-chat");
        let msg = Chat {
            repo: Some("C:\\repos\\arka".into()),
            messages: vec![user("hola")],
            attachments: vec![
                attachment(ChatAttachmentKind::Staged, None),
                attachment(ChatAttachmentKind::Commit, Some("abcdef1234")),
                attachment(ChatAttachmentKind::File, Some("a.ts")),
            ],
        };
        assert_eq!(s.chat(msg).unwrap(), "ok");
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
    fn f_12_7_chat_sin_repo_ignora_los_adjuntos() {
        let s = setup();
        s.configure("m", Some(KEY), true).unwrap();
        let msg = Chat {
            repo: None,
            messages: vec![user("hola")],
            attachments: vec![attachment(ChatAttachmentKind::Staged, None)],
        };
        s.chat(msg).unwrap();
        assert!(s.source.calls.lock().unwrap().is_empty());
        assert_eq!(s.ai.requests()[0].0.messages[0].content, "hola");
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
}
