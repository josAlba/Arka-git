//! Dobles in-memory de los puertos de `assistant`.

use std::collections::HashMap;
use std::sync::Mutex;

use arka_contract::{AiModelDto, AiProviderKind};
use async_trait::async_trait;

use super::ports::{
    AiCompletionPort, ChatIdGenerator, CommitContext, Completed, CompletionRequest,
    ConflictContext, ConflictContextSource, RepoTextSource, SecretStore,
};
use crate::shared::DomainError;
use crate::shared::{AppResult, Ctx};

#[derive(Default)]
pub struct MemorySecrets {
    pub data: Mutex<HashMap<String, String>>,
}

impl MemorySecrets {
    pub fn value(&self, key: &str) -> Option<String> {
        self.data.lock().unwrap().get(key).cloned()
    }
}

#[async_trait]
impl SecretStore for MemorySecrets {
    async fn get(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self.value(key))
    }
    async fn set(&self, key: &str, value: &str) -> AppResult<()> {
        self.data.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    async fn delete(&self, key: &str) -> AppResult<()> {
        self.data.lock().unwrap().remove(key);
        Ok(())
    }
}

/// Llavero no disponible (p. ej. Linux sin Secret Service): toda operación falla.
pub struct UnavailableSecrets;

#[async_trait]
impl SecretStore for UnavailableSecrets {
    async fn get(&self, _key: &str) -> AppResult<Option<String>> {
        Err(DomainError::new(
            "secrets.unavailable",
            "No hay llavero del sistema disponible",
        ))
    }
    async fn set(&self, _key: &str, _value: &str) -> AppResult<()> {
        Err(DomainError::new(
            "secrets.unavailable",
            "No hay llavero del sistema disponible",
        ))
    }
    async fn delete(&self, _key: &str) -> AppResult<()> {
        Err(DomainError::new(
            "secrets.unavailable",
            "No hay llavero del sistema disponible",
        ))
    }
}

/// Proveedor falso: emite la respuesta palabra a palabra y registra las peticiones.
pub struct FakeAi {
    pub kind: AiProviderKind,
    pub reply: AppResult<String>,
    pub models: Vec<AiModelDto>,
    pub requests: Mutex<Vec<(CompletionRequest, String)>>,
    /// Modelo que «informa» el proveedor (#222); `None` = no lo informa.
    pub reported_model: Option<String>,
    /// Respuestas sucesivas (p. ej. los pasos del agente); agotadas, se usa `reply`.
    pub script: Mutex<std::collections::VecDeque<String>>,
    /// Razonamiento que emite antes de responder (se detiene si se cancela).
    pub thinking: Vec<String>,
    /// La respuesta llega cortada por el límite de tokens.
    pub truncated: bool,
}

impl FakeAi {
    pub fn new(reply: AppResult<String>) -> Self {
        Self {
            kind: AiProviderKind::Openrouter,
            reply,
            models: vec![AiModelDto {
                id: "m1".into(),
                name: "Modelo 1".into(),
                context_length: None,
            }],
            requests: Mutex::default(),
            reported_model: None,
            script: Mutex::default(),
            thinking: Vec::new(),
            truncated: false,
        }
    }
    /// Contesta primero con `replies` (en orden) y después con `reply`.
    pub fn scripted(replies: &[&str], reply: AppResult<String>) -> Self {
        let ai = Self::new(reply);
        ai.script
            .lock()
            .unwrap()
            .extend(replies.iter().map(|r| (*r).to_string()));
        ai
    }
    pub fn requests(&self) -> Vec<(CompletionRequest, String)> {
        self.requests.lock().unwrap().clone()
    }
}

impl Default for FakeAi {
    fn default() -> Self {
        Self::new(Ok("feat(ui): añade botón\n\n- Detalle".into()))
    }
}

#[async_trait]
impl AiCompletionPort for FakeAi {
    fn kind(&self) -> AiProviderKind {
        self.kind
    }
    async fn complete(
        &self,
        req: CompletionRequest,
        api_key: &str,
        ctx: &Ctx,
    ) -> AppResult<String> {
        self.requests
            .lock()
            .unwrap()
            .push((req, api_key.to_string()));
        for piece in &self.thinking {
            if ctx.is_cancelled() {
                return Err(DomainError::new("ai.cancelled", "Cancelado"));
            }
            ctx.emit_thinking(piece.clone());
        }
        if ctx.is_cancelled() {
            return Err(DomainError::new("ai.cancelled", "Cancelado"));
        }
        if let Some(next) = self.script.lock().unwrap().pop_front() {
            ctx.emit(next.clone());
            return Ok(next);
        }
        if let Ok(text) = &self.reply {
            for part in text.split(' ') {
                ctx.emit(format!("{part} "));
            }
        }
        self.reply.clone()
    }
    async fn complete_reporting(
        &self,
        req: CompletionRequest,
        api_key: &str,
        ctx: &Ctx,
    ) -> AppResult<Completed> {
        let text = self.complete(req, api_key, ctx).await?;
        Ok(Completed {
            text,
            model: self.reported_model.clone(),
            truncated: self.truncated,
        })
    }
    async fn list_models(&self, _api_key: &str) -> AppResult<Vec<AiModelDto>> {
        Ok(self.models.clone())
    }
}

pub struct FakeSource {
    pub staged: String,
    pub unstaged: String,
    pub status: String,
    pub branch: String,
    pub commits: String,
    pub commit_meta: CommitContext,
    pub range_commits: Vec<String>,
    pub conflicts: Vec<String>,
    pub pull_request: String,
    pub calls: Mutex<Vec<String>>,
}

impl Default for FakeSource {
    fn default() -> Self {
        Self {
            staged: "diff --git a/a.ts b/a.ts\n+x".into(),
            unstaged: "diff --git a/b.ts b/b.ts\n+y".into(),
            status: "## feature/x\nM  a.ts\n M b.ts\n?? nuevo.ts".into(),
            branch: "feature/x".into(),
            commits: "- feat: uno\n- fix: dos".into(),
            commit_meta: CommitContext {
                summary: "feat: uno".into(),
                body: "Detalle del commit".into(),
                author: "Ana".into(),
                date: "2026-12-05T10:00:00Z".into(),
                files: vec!["M a.ts".into()],
            },
            range_commits: vec!["abc1234 feat: uno".into(), "def5678 fix: dos".into()],
            conflicts: vec!["a.ts".into()],
            pull_request: "PR #7: Arregla el login\n\nDetalle de la PR".into(),
            calls: Mutex::default(),
        }
    }
}

impl FakeSource {
    fn record(&self, call: String, out: &str) -> AppResult<String> {
        self.calls.lock().unwrap().push(call);
        Ok(out.to_string())
    }
}

#[async_trait]
impl RepoTextSource for FakeSource {
    async fn staged_diff(&self, repo: &str) -> AppResult<String> {
        self.record(format!("staged:{repo}"), &self.staged)
    }
    async fn unstaged_diff(&self, repo: &str) -> AppResult<String> {
        self.record(format!("unstaged:{repo}"), &self.unstaged)
    }
    async fn working_tree_status(&self, repo: &str) -> AppResult<String> {
        self.record(format!("status:{repo}"), &self.status)
    }
    async fn commit_patch(&self, repo: &str, hash: &str) -> AppResult<String> {
        self.record(format!("commit:{repo}:{hash}"), "patch")
    }
    async fn commit_context(&self, repo: &str, hash: &str) -> AppResult<CommitContext> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("commit-meta:{repo}:{hash}"));
        Ok(self.commit_meta.clone())
    }
    async fn commits_between(&self, repo: &str, base: &str, head: &str) -> AppResult<Vec<String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("range:{repo}:{base}..{head}"));
        Ok(self.range_commits.clone())
    }
    async fn file_content(&self, repo: &str, path: &str) -> AppResult<String> {
        self.record(format!("file:{repo}:{path}"), "contenido")
    }
    async fn branch_diff(&self, repo: &str, base: &str, head: &str) -> AppResult<String> {
        self.record(
            format!("branch:{repo}:{base}...{head}"),
            "diff --git a/rama.ts b/rama.ts\n+z",
        )
    }
    async fn current_branch(&self, repo: &str) -> AppResult<String> {
        self.record(format!("current:{repo}"), &self.branch)
    }
    async fn recent_commits(&self, repo: &str) -> AppResult<String> {
        self.record(format!("commits:{repo}"), &self.commits)
    }
    async fn conflicted_files(&self, repo: &str) -> AppResult<Vec<String>> {
        self.calls.lock().unwrap().push(format!("conflicts:{repo}"));
        Ok(self.conflicts.clone())
    }
    async fn pull_request_text(&self, repo: &str, number: Option<u32>) -> AppResult<String> {
        self.record(
            format!(
                "pr:{repo}:{}",
                number.map_or_else(|| "current".to_string(), |n| n.to_string())
            ),
            &self.pull_request,
        )
    }
}

/// Ids secuenciales deterministas para prompts e historial.
#[derive(Default)]
pub struct SeqChatIds(Mutex<u32>);

impl ChatIdGenerator for SeqChatIds {
    fn next_id(&self) -> String {
        let mut n = self.0.lock().unwrap();
        *n += 1;
        format!("id-{n}")
    }
}

/// F-07: contexto de conflicto configurable por ruta y bloque.
#[derive(Default)]
pub struct FakeConflicts {
    pub contexts: Mutex<HashMap<String, ConflictContext>>,
    pub conflicted: Mutex<Vec<String>>,
    pub calls: Mutex<Vec<String>>,
    pub error: Option<DomainError>,
}

#[async_trait]
impl ConflictContextSource for FakeConflicts {
    async fn context(
        &self,
        repo: &str,
        path: &str,
        block: Option<u32>,
    ) -> AppResult<ConflictContext> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{repo}:{path}:{block:?}"));
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.contexts
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .ok_or_else(|| DomainError::new("conflict.not-found", "Archivo sin conflicto"))
    }

    async fn conflicted_files(&self, _repo: &str) -> AppResult<Vec<String>> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        Ok(self.conflicted.lock().unwrap().clone())
    }
}
