//! Composition root (constitución V-D): único lugar donde se instancian los adaptadores.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use arka_contract::*;
use arka_core::agent_memory::application as agent_memory;
use arka_core::assistant::application::{self as assistant, AiProviderRegistry};
use arka_core::assistant::domain::{AiSettingsState, ChatHistoryState, PromptLibrary};
use arka_core::audit::application as audit;
use arka_core::github::application as github;
use arka_core::github::application::GitHubGateway;
use arka_core::identity::application as identity;
use arka_core::identity::domain::ProfilesSnapshot;
use arka_core::insights::application as insights;
use arka_core::integrations::application as forge;
use arka_core::integrations::domain::ForgeAccount;
use arka_core::memory::application as memory;
use arka_core::memory::application::commit_review::{
    CancelCommitReviewHandler, CommitNotesHandler, CommitReviewPlanHandler, CommitReviewService,
    CommitReviewStatusHandler, CommitTimelineHandler, ReviewCommitsHandler, SetCommitReviewHandler,
};
use arka_core::memory::application::external_publish::{
    EngramPublishStatusHandler, NotePublisher, PublishCommitNotesHandler, SetEngramPublishHandler,
};
use arka_core::memory::application::handlers::MemoryService;
use arka_core::memory::application::ports::McpControl;
use arka_core::memory::application::ports::{BackgroundCommitReviewer, ReviewJob};
use arka_core::review::application as review;
use arka_core::review::domain::ReviewBook;
use arka_core::settings::application as settings;
use arka_core::shared::ai::SecretsPolicy;
use arka_core::shared::{AppResult, Bus, Ctx, DocumentStore, Handler};
use arka_core::ssh::application as ssh;
use arka_core::ssh::domain::{SshConnection, SshRepository};
use arka_core::system::application as system;
use arka_core::updates::application as updates;
use arka_core::version_control::application as vc;
use arka_core::workspace::application as ws;
use arka_core::workspace::domain::{ProjectGroups, RecentRepository};
use arka_infra::engram::EngramEnricher;
use arka_infra::forge::{ForgeCredentialSource, HttpForgeApi};
use arka_infra::git_history::GitHistorySource;
use arka_infra::mcp::McpServer;
use arka_infra::memory::{
    BlockingMemoryStore, CommitReviewWorker, GitCommitLog, MemoryIndexer, MemoryRepoSource,
    SqliteMemoryStore,
};
use arka_infra::{
    AnthropicProvider, AuditLog, ChatRepoTextSource, EnvironmentProbe, GhCli, GitBlobs,
    GitBranches, GitConfigCli, GitConflict, GitHistoryReader, GitHooks, GitIdentityConfig,
    GitIgnoreFiles, GitIntegration, GitLfs, GitPatches, GitRefCompare, GitRefs, GitRemotes,
    GitRepoTextSource, GitRepositoryFactory, GitRepositoryInspector, GitRepositoryMaintenance,
    GitRepositoryScanner, GitReview, GitRunner, GitSignatures, GitSparseCheckout, GitStashes,
    GitSubmodules, GitTags, GitWorkingTree, GitWorktrees, HookRunLog, JsonDocumentStore,
    KeyringSecretStore, OpenAiCompatibleProvider, SshCli, SshKeysCli, SystemClock,
    SystemVolumesProbe, UuidIdGenerator,
};
use async_trait::async_trait;
use tauri::{AppHandle, Runtime};

use crate::shell::{
    AssistantWindowFullscreenHandler, NotifySystemHandler, OpenAssistantWindowHandler,
    OpenBlobHandler, OpenExternalHandler, OpenSystemTerminalHandler, PickDirectoryHandler,
    PickPatchFilesHandler, SaveMarkdownHandler, ShowInFolderHandler,
};

pub fn build<R: Runtime>(app: AppHandle<R>, data_dir: &Path) -> Bus {
    let data = |f: &str| data_dir.join(f);
    let app_version = app.package_info().version.to_string();
    let updater = Arc::new(crate::updater::TauriUpdater::new(app.clone()));

    // Ajustes primero: la ruta de git configurada se comparte con el GitRunner.
    let settings_store = Arc::new(JsonDocumentStore::new(
        data("settings.json"),
        AppSettingsDto::default(),
    ));
    // F-15: un único registro en memoria para todo lo que ejecutan git y gh.
    let audit_log = Arc::new(AuditLog::default());
    // F-23: cuentas de forjas (JSON sin secretos) y tokens en el llavero; git los usa en red.
    let secrets = Arc::new(KeyringSecretStore::new());
    let forge_store = Arc::new(JsonDocumentStore::new(
        data("forge-accounts.json"),
        Vec::<ForgeAccount>::new(),
    ));
    let forge_api = Arc::new(HttpForgeApi::new());
    // F-24 (ADR-0010): conexiones SSH y repositorios remotos (JSON sin secretos) y cliente `ssh`.
    let ssh_store = Arc::new(JsonDocumentStore::new(
        data("ssh-connections.json"),
        Vec::<SshConnection>::new(),
    ));
    let ssh_repos = Arc::new(JsonDocumentStore::new(
        data("ssh-repositories.json"),
        Vec::<SshRepository>::new(),
    ));
    let ssh_gateway = Arc::new(SshCli::new());
    // F-32: claves de ~/.ssh con ssh-keygen, ssh-add y ssh. F-32.5: la passphrase llega a OpenSSH
    // por `SSH_ASKPASS` = este mismo binario (modo askpass en `main.rs`), nunca en la línea de órdenes.
    let ssh_keys = Arc::new(match std::env::current_exe() {
        Ok(exe) => SshKeysCli::new().with_askpass(exe),
        Err(_) => SshKeysCli::new(),
    });
    // F-29: última salida conocida de los hooks (operaciones fallidas y «Ejecutar ahora»).
    let hook_log = HookRunLog::default();
    let git = GitRunner::new()
        .with_audit(audit_log.hook())
        .with_hook_log(hook_log.clone())
        .with_credentials(Arc::new(ForgeCredentialSource::new(
            forge_store.clone(),
            secrets.clone(),
        )));
    let gh = GhCli::new()
        .with_git(git.clone())
        .with_audit(audit_log.hook());
    let gateway: Arc<dyn GitHubGateway> = Arc::new(gh.clone());
    if let Some(saved) = std::fs::read_to_string(data("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<AppSettingsDto>(&s).ok())
    {
        if !saved.git_path.trim().is_empty() {
            git.set_git_path(saved.git_path);
        }
        if !saved.gh_path.trim().is_empty() {
            gh.set_gh_path(saved.gh_path);
        }
    }

    let clock = Arc::new(SystemClock);
    let history = Arc::new(GitHistoryReader::new(git.clone()));
    let working_tree = Arc::new(GitWorkingTree::new(git.clone()));
    let branches = Arc::new(GitBranches::new(git.clone()));
    let stashes = Arc::new(GitStashes::new(git.clone()));
    let tags = Arc::new(GitTags::new(git.clone()));
    let worktrees = Arc::new(GitWorktrees::new(git.clone()));
    let remotes = Arc::new(GitRemotes::new(git.clone()));
    let maintenance = Arc::new(GitRepositoryMaintenance::new(git.clone()));
    let integration = Arc::new(GitIntegration::new(git.clone()));
    let conflict = Arc::new(GitConflict::new(git.clone()));
    // F-25: referencias y diario de operaciones hechas desde Arka (para «Deshacer»).
    let refs = Arc::new(GitRefs::new(git.clone()));
    // F-26: submódulos y Git LFS.
    let submodules = Arc::new(GitSubmodules::new(git.clone()));
    let lfs = Arc::new(GitLfs::new(git.clone()));
    // F-27: reglas de ignorado.
    let ignore = Arc::new(GitIgnoreFiles::new(git.clone()));
    // F-29: hooks de git.
    let hooks = Arc::new(GitHooks::new(git.clone(), hook_log));
    // F-40: sparse checkout en cono y modo del worktree.
    let sparse = Arc::new(GitSparseCheckout::new(git.clone()));
    // F-31: verificación de firmas en segundo plano, con caché por hash compartida.
    let signatures = Arc::new(GitSignatures::new(git.clone()));
    let signature_cache = Arc::new(vc::SignatureCache::default());
    // F-38: notas de commit (refs/notes/commits).
    let f38_notes = Arc::new(arka_infra::GitNotes::new(git.clone()));
    let f38_archive = Arc::new(arka_infra::GitArchive::new(git.clone()));
    // F-30: comparar ramas, tags o commits.
    let compare = Arc::new(GitRefCompare::new(git.clone()));
    // F-35: bisect guiado.
    let bisect = Arc::new(arka_infra::git::GitBisect::new(git.clone()));
    // F-36: exportar e importar parches.
    let patches = Arc::new(GitPatches::new(git.clone()));
    // F-37: visor de imágenes y binarios del diff.
    let blobs: Arc<dyn vc::BlobGateway> = Arc::new(GitBlobs::new(git.clone()));
    // F-33: revisión de código (estado local por repo y revisión; reutiliza F-30 y gh).
    let review_git = Arc::new(GitReview::new(git.clone()));
    let review_store = Arc::new(JsonDocumentStore::new(
        data("review-state.json"),
        ReviewBook::default(),
    ));
    let review_gh = Arc::new(gh.clone());
    let journal = Arc::new(JsonDocumentStore::new(
        data("operation-journal.json"),
        arka_core::version_control::domain::OperationJournal::default(),
    ));
    let journaled = Journaling {
        refs: refs.clone(),
        journal: journal.clone(),
        clock: clock.clone(),
    };
    let inspector = Arc::new(GitRepositoryInspector::new(git.clone()).with_clock(clock.clone()));
    let factory = Arc::new(GitRepositoryFactory::new(git.clone()));
    let identity_git = Arc::new(GitIdentityConfig::new(git.clone()));
    // F-39: `git config` y `git difftool|mergetool` (nunca se editan los .gitconfig a mano).
    let git_config = Arc::new(GitConfigCli::new(git.clone()));
    let ssh_key_identity = identity_git.clone();
    // F-12.7: el chat lee git y, si está disponible, la PR actual vía `gh`.
    let text_source = Arc::new(ChatRepoTextSource::new(
        GitRepoTextSource::new(git.clone()),
        gateway.clone(),
    ));

    let recents = Arc::new(JsonDocumentStore::<Vec<RecentRepository>>::new(
        data("recents.json"),
        Vec::new(),
    ));
    // F-19.2: grupos de proyectos en su propio documento JSON.
    let groups = Arc::new(JsonDocumentStore::<ProjectGroups>::new(
        data("workspace-groups.json"),
        ProjectGroups::empty(),
    ));
    let scanner = Arc::new(GitRepositoryScanner::new());
    // F-16.6: color estable por ruta de worktree; sobrevive a reinicios.
    let worktree_colors = Arc::new(JsonDocumentStore::new(
        data("worktree-colors.json"),
        arka_core::version_control::domain::WorktreeColors::default(),
    ));
    // F-16.7: carpeta base por repositorio (el global vive en settings.json).
    let worktree_locations = Arc::new(JsonDocumentStore::new(
        data("worktree-locations.json"),
        arka_core::version_control::domain::WorktreeLocations::default(),
    ));
    // F-17.2: una muestra diaria de tamaño por repositorio para la gráfica de evolución.
    let size_history = Arc::new(JsonDocumentStore::new(
        data("repo-size-history.json"),
        arka_core::version_control::domain::RepositorySizeHistory::default(),
    ));
    let profiles = Arc::new(JsonDocumentStore::new(
        data("profiles.json"),
        ProfilesSnapshot::default(),
    ));
    let ai_store = Arc::new(JsonDocumentStore::new(
        data("ai.json"),
        AiSettingsState::default(),
    ));
    // F-12.8: biblioteca de prompts editable; F-12.10: historial local por repositorio.
    let prompts_store = Arc::new(JsonDocumentStore::new(
        data("chat-prompts.json"),
        PromptLibrary::default(),
    ));
    let chat_history_store = Arc::new(JsonDocumentStore::new(
        data("chat-history.json"),
        ChatHistoryState::default(),
    ));
    let chat_ids = Arc::new(UuidIdGenerator);
    let registry = Arc::new(AiProviderRegistry::new(vec![
        Arc::new(OpenAiCompatibleProvider::openrouter()),
        Arc::new(AnthropicProvider::new()),
        Arc::new(OpenAiCompatibleProvider::openai()),
    ]));
    let review_completion =
        assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone());
    static START: OnceLock<Instant> = OnceLock::new();
    let monotonic_ms = Arc::new(|| START.get_or_init(Instant::now).elapsed().as_millis() as u64);

    // F-21: índice de contexto por repositorio, indexador en segundo plano y MCP.
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    // Auditoría #414: misma política de secretos (con el home real) para todo lo que va a la IA.
    let secrets_policy = SecretsPolicy::new(home.clone());
    // #327: rusqlite es síncrono; cada consulta va al pool bloqueante y no a los workers async.
    // #337: un registro de memoria corrupto o inaccesible no tumba la app: la memoria queda
    // en solo lectura y el motivo se registra (sin datos sensibles).
    let (sqlite_memory, memory_error) = SqliteMemoryStore::open_or_degraded(data_dir, home.clone());
    if let Some(error) = memory_error {
        eprintln!(
            "Arka: memoria de contexto en solo lectura ({}): {}",
            error.code, error.message
        );
    }
    let memory_store = Arc::new(BlockingMemoryStore::new(Arc::new(sqlite_memory)));
    let memory_source = Arc::new(MemoryRepoSource::new(git.clone(), home.clone()));
    let memory_indexer = Arc::new(MemoryIndexer::new(
        memory_store.clone(),
        memory_source.clone(),
        home.clone(),
    ));
    let memory_history = Arc::new(GitHistorySource::new(git.clone()));
    let memory_enricher = Arc::new(EngramEnricher::from_env());
    let lazy_mcp = Arc::new(LazyMcp::new(data_dir.to_path_buf()));
    let tool_probe = Arc::new(arka_infra::SystemToolProbe);
    let engram = Arc::new(arka_infra::EngramHttp::from_env());
    let memory_service = Arc::new(
        MemoryService::new(
            memory_store.clone(),
            memory_source.clone(),
            memory_history,
            memory_enricher,
            memory_indexer.clone(),
            lazy_mcp.clone(),
            home.clone(),
        )
        .with_insights(memory_store.clone()),
    );
    // F-21.33: la IA revisa los commits y deja notas en la memoria (ADR-0012).
    // F-21.34: publicación opcional de las notas en Engram (ADR-0015). Reutiliza el cliente de F-44.
    let note_publisher = Arc::new(NotePublisher::new(
        memory_store.clone(),
        memory_store.clone(),
        Arc::new(arka_infra::EngramSink::new((*engram).clone())),
        clock.clone(),
        home.clone(),
    ));
    let commit_review = Arc::new(
        CommitReviewService::new(
            Arc::new(GitCommitLog::new(git.clone())),
            memory_store.clone(),
            Arc::new(assistant::Completion::new(
                ai_store.clone(),
                secrets.clone(),
                registry.clone(),
            )),
            clock.clone(),
            home.clone(),
        )
        .with_publisher(note_publisher.clone()),
    );
    let commit_worker = Arc::new(CommitReviewWorker::new(commit_review.clone()));
    {
        // Cada indexación correcta (también tras un commit o un merge) mira si hay commits nuevos.
        let worker = commit_worker.clone();
        memory_indexer.set_after_index(Arc::new(move |repo: &str| {
            let _ = worker.enqueue(repo, ReviewJob::Auto);
        }));
    }
    lazy_mcp.attach(memory_service.clone());
    // F-41: mejoras de código con IA (reutiliza F-33, F-12 y la memoria de F-21/F-22).
    let f41_improvements = review::ImprovementsService::new(
        assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
        compare.clone(),
        review_git.clone(),
    )
    .with_source(text_source.clone())
    .with_memory(memory_service.clone())
    .with_clock(clock.clone())
    .with_secrets_policy(secrets_policy.clone());
    let f41_patches = review_git.clone();

    Bus::new()
        // Sistema y entrega
        .register::<SystemEnvironment, _>(EnvironmentHandler {
            probe: EnvironmentProbe::new(git.clone()).with_gh_path(gh.gh_path()),
            app_version,
        })
        .register::<PickDirectory, _>(PickDirectoryHandler(app.clone()))
        .register::<PickPatchFiles, _>(PickPatchFilesHandler(app.clone()))
        .register::<SaveMarkdown, _>(SaveMarkdownHandler(app.clone()))
        .register::<OpenExternal, _>(OpenExternalHandler(app.clone()))
        .register::<NotifySystem, _>(NotifySystemHandler(app.clone()))
        .register::<OpenAssistantWindow, _>(OpenAssistantWindowHandler(app.clone()))
        .register::<AssistantWindowFullscreen, _>(AssistantWindowFullscreenHandler(app.clone()))
        .register::<OpenBlob, _>(OpenBlobHandler {
            app: app.clone(),
            blobs: blobs.clone(),
        })
        .register::<ShowInFolder, _>(ShowInFolderHandler(app.clone()))
        // F-34 (#56): actualizaciones firmadas desde GitHub Releases.
        .register::<CheckForUpdates, _>(updates::CheckForUpdatesHandler::new(updater.clone()))
        .register::<InstallUpdate, _>(updates::InstallUpdateHandler::new(updater.clone()))
        .register::<RestartApp, _>(updates::RestartAppHandler::new(updater))
        // F-18.4: abrir en la terminal del sistema (preferencia en Ajustes).
        .register::<OpenSystemTerminal, _>(OpenSystemTerminalHandler::new(settings_store.clone()))
        // Sistema: unidades con espacio libre (F-16.7)
        .register::<SystemVolumes, _>(system::VolumesQueryHandler::new(Arc::new(
            SystemVolumesProbe,
        )))
        // F-43: software de terceros (detección e instalación sin shell).
        .register::<ThirdPartyTools, _>(system::ThirdPartyToolsHandler::new(tool_probe.clone()))
        .register::<InstallThirdPartyTool, _>(system::InstallThirdPartyToolHandler::new(
            tool_probe,
            Arc::new(arka_infra::ProcessToolInstaller),
        ))
        // F-44.1: memoria de agentes en Engram (API HTTP local).
        .register::<EngramStatus, _>(agent_memory::EngramStatusHandler::new(engram.clone()))
        .register::<EngramObservations, _>(agent_memory::EngramObservationsHandler::new(
            engram.clone(),
        ))
        .register::<EngramStart, _>(agent_memory::EngramStartHandler::new(engram))
        // Auditoría de comandos (F-15)
        .register::<AuditLogEntries, _>(audit::AuditLogQueryHandler::new(audit_log.clone()))
        .register::<ClearAuditLog, _>(audit::ClearAuditLogHandler::new(audit_log))
        // F-39: configuración de git y herramientas externas de diff/merge.
        .register::<GitConfig, _>(settings::GitConfigHandler::new(git_config.clone()))
        .register::<SetGitConfig, _>(settings::SetGitConfigHandler::new(git_config.clone()))
        .register::<UnsetGitConfig, _>(settings::UnsetGitConfigHandler::new(git_config.clone()))
        .register::<ExternalTools, _>(settings::ExternalToolsHandler::new(git_config.clone()))
        .register::<OpenDiffTool, _>(settings::OpenDiffToolHandler::new(git_config.clone()))
        .register::<OpenMergeTool, _>(settings::OpenMergeToolHandler::new(git_config))
        // Ajustes
        .register::<GetSettings, _>(settings::GetSettingsHandler::new(settings_store.clone()))
        .register::<UpdateSettings, _>(UpdateSettingsAndPaths {
            inner: settings::UpdateSettingsHandler::new(settings_store.clone()),
            store: settings_store.clone(),
            git,
            gh: gh.clone(),
            on_saved: {
                // F-42.9: la bandeja cambia de idioma sin reiniciar.
                let app = app.clone();
                Box::new(move |settings: &AppSettingsDto| {
                    crate::background::apply_language(&app, settings.language);
                })
            },
        })
        // F-42.8: «Arrancar con el sistema» (registro del SO + ajuste).
        .register::<SetLaunchAtLogin, _>(settings::SetLaunchAtLoginHandler::new(
            settings_store.clone(),
            Arc::new(crate::background::TauriAutostart(app.clone())),
        ))
        // Workspace
        .register::<WorkspaceRecents, _>(ws::RecentsQueryHandler::new(recents.clone()))
        .register::<WorkspaceSnapshot, _>(ws::SnapshotQueryHandler::new(inspector.clone()))
        .register::<WorkspaceInspect, _>(ws::InspectQueryHandler::new(inspector.clone()))
        .register::<ValidateCloneUrl, _>(ws::ValidateCloneUrlHandler)
        .register::<WorkspaceGroups, _>(ws::GroupsQueryHandler::new(groups.clone()))
        .register::<SaveProjectGroup, _>(ws::SaveProjectGroupHandler::new(
            groups.clone(),
            Arc::new(UuidIdGenerator),
        ))
        .register::<DeleteProjectGroup, _>(ws::DeleteProjectGroupHandler::new(groups.clone()))
        .register::<AssignProjectGroup, _>(ws::AssignProjectGroupHandler::new(groups))
        .register::<ScanWorkspaceFolder, _>(ws::ScanFolderQueryHandler::new(scanner))
        .register::<AddWorkspaceRepositories, _>(ws::AddRepositoriesHandler::new(
            inspector.clone(),
            recents.clone(),
            clock.clone(),
        ))
        .register::<OpenRepository, _>(OpenRepositoryAndMemory {
            inner: ws::OpenRepositoryHandler::new(inspector, recents.clone(), clock.clone()),
            memory: memory_service.clone(),
        })
        .register::<InitRepository, _>(ws::InitRepositoryHandler::new(
            factory.clone(),
            recents.clone(),
            clock.clone(),
        ))
        .register::<CloneRepository, _>(ws::CloneRepositoryHandler::new(
            factory,
            recents.clone(),
            clock.clone(),
        ))
        .register::<ToggleFavorite, _>(ws::ToggleFavoriteHandler::new(recents.clone()))
        .register::<RemoveRecent, _>(ws::RemoveRecentHandler::new(recents))
        // Version control
        .register::<VcHistory, _>(
            vc::HistoryQueryHandler::new(history.clone())
                .with_worktrees(worktrees.clone(), worktree_colors.clone()),
        )
        .register::<VcCommitDetail, _>(vc::CommitDetailQueryHandler::new(history.clone()))
        .register::<VcCommitFileDiff, _>(vc::CommitFileDiffQueryHandler::new(history.clone()))
        .register::<VcFileHistory, _>(vc::FileHistoryQueryHandler::new(history.clone()))
        .register::<VcBlame, _>(vc::BlameQueryHandler::new(history.clone()))
        .register::<VcStatus, _>(vc::StatusQueryHandler::new(working_tree.clone()))
        .register::<VcDiff, _>(vc::DiffQueryHandler::new(working_tree.clone()))
        .register::<VcFileDiff, _>(vc::FileDiffQueryHandler::new(working_tree.clone()))
        .register::<ApplyDiffSelection, _>(vc::ApplyDiffSelectionHandler::new(
            working_tree.clone(),
            working_tree.clone(),
        ))
        .register::<VcRepoSize, _>(vc::RepoSizeQueryHandler::new(maintenance.clone()))
        .register::<VcBranches, _>(vc::BranchesQueryHandler::new(branches.clone()))
        .register::<VcBranchDeletePreview, _>(vc::BranchDeletePreviewHandler::new(
            branches.clone(),
            worktrees.clone(),
        ))
        .register::<VcAuthors, _>(vc::AuthorsQueryHandler::new(history.clone()))
        .register::<ValidateBranchName, _>(vc::ValidateBranchNameHandler)
        .register::<ValidateCommitMessage, _>(vc::ValidateCommitMessageHandler)
        .register::<Stage, _>(vc::StageHandler::new(working_tree.clone()))
        .register::<Unstage, _>(vc::UnstageHandler::new(working_tree.clone()))
        .register::<Discard, _>(vc::DiscardHandler::new(working_tree.clone()))
        .register::<Stash, _>(vc::StashHandler::new(working_tree.clone()))
        .register::<StashPop, _>(vc::StashPopHandler::new(stashes.clone()))
        .register::<VcStashes, _>(vc::StashesQueryHandler::new(stashes.clone()))
        .register::<VcStashDiff, _>(vc::StashDiffQueryHandler::new(stashes.clone()))
        .register::<StashApply, _>(vc::StashApplyHandler::new(stashes.clone()))
        .register::<StashDrop, _>(vc::StashDropHandler::new(stashes.clone()))
        .register::<arka_contract::VcPublishedTags, _>(vc::PublishedTagsQueryHandler(tags.clone()))
        .register::<VcTags, _>(vc::TagsQueryHandler::new(tags.clone()))
        .register::<CreateTag, _>(vc::CreateTagHandler::new(tags.clone()))
        .register::<DeleteTag, _>(vc::DeleteTagHandler::new(tags.clone()))
        .register::<PushTags, _>(vc::PushTagsHandler::new(tags.clone()))
        .register::<VcRepoHealth, _>(vc::RepoHealthQueryHandler::new(
            maintenance.clone(),
            worktrees.clone(),
        ))
        .register::<VcRepoSizeHistory, _>(vc::RepoSizeHistoryQueryHandler::new(
            size_history.clone(),
            clock.clone(),
        ))
        .register::<RecordRepoSizeSample, _>(vc::RecordRepoSizeSampleHandler::new(
            maintenance.clone(),
            size_history,
            clock.clone(),
        ))
        .register::<VcFsck, _>(vc::FsckQueryHandler::new(maintenance.clone()))
        .register::<VcMaintenanceStatus, _>(vc::MaintenanceStatusQueryHandler::new(
            maintenance.clone(),
        ))
        .register::<PruneRemote, _>(vc::PruneRemoteHandler::new(maintenance.clone()))
        .register::<RunMaintenance, _>(vc::RunMaintenanceHandler::new(maintenance.clone()))
        .register::<StartMaintenance, _>(vc::StartMaintenanceHandler::new(maintenance.clone()))
        .register::<StopMaintenance, _>(vc::StopMaintenanceHandler::new(maintenance.clone()))
        .register::<ClearStaleLock, _>(vc::ClearStaleLockHandler::new(maintenance.clone()))
        .register::<OptimizeRepository, _>(vc::OptimizeRepositoryHandler::new(maintenance))
        .register::<VcMergePreview, _>(vc::MergePreviewHandler::new(integration.clone()))
        .register::<Merge, _>(journaled.wrap(vc::MergeHandler::new(
            integration.clone(),
            working_tree.clone(),
            branches.clone(),
        )))
        .register::<VcRebasePreview, _>(vc::RebasePreviewHandler::new(integration.clone()))
        .register::<VcValidateRebasePlan, _>(vc::ValidateRebasePlanHandler)
        .register::<Rebase, _>(journaled.wrap(vc::RebaseHandler::new(
            integration.clone(),
            working_tree.clone(),
        )))
        .register::<CherryPick, _>(vc::CherryPickHandler::new(
            integration.clone(),
            working_tree.clone(),
        ))
        .register::<Revert, _>(vc::RevertHandler::new(
            integration.clone(),
            working_tree.clone(),
        ))
        .register::<Reset, _>(journaled.wrap(vc::ResetHandler::new(
            integration.clone(),
            working_tree.clone(),
        )))
        // F-06 (#279): vista previa del wizard de reset.
        .register::<VcResetPreview, _>(vc::ResetPreviewQueryHandler::new(
            compare.clone(),
            history.clone(),
            working_tree.clone(),
        ))
        // F-25.8: «Recuperar estado» (rama de seguridad + reset), también en el diario.
        .register::<RecoverState, _>(journaled.wrap(vc::RecoverStateHandler::new(
            integration.clone(),
            working_tree.clone(),
            branches.clone(),
        )))
        .register::<ContinueOperation, _>(vc::ContinueOperationHandler::new(integration.clone()))
        .register::<AbortOperation, _>(vc::AbortOperationHandler::new(integration.clone()))
        .register::<SkipOperation, _>(vc::SkipOperationHandler::new(integration.clone()))
        // F-07.6: Conflict Wizard (resumen de la operación y revisión del resultado).
        .register::<VcConflictSession, _>(vc::ConflictSessionQueryHandler::new(
            integration,
            conflict.clone(),
        ))
        .register::<VcConflictResultDiff, _>(vc::ConflictResultDiffQueryHandler::new(
            conflict.clone(),
        ))
        .register::<VcConflictFile, _>(vc::ConflictFileQueryHandler::new(conflict.clone()))
        .register::<SaveConflictResolution, _>(vc::SaveConflictResolutionHandler::new(
            conflict.clone(),
        ))
        .register::<MarkConflictResolved, _>(vc::MarkConflictResolvedHandler::new(conflict.clone()))
        .register::<Commit, _>(journaled.wrap(vc::CommitHandler::new(working_tree.clone())))
        .register::<Checkout, _>(journaled.wrap(vc::CheckoutHandler::new(branches.clone())))
        .register::<CreateBranch, _>(vc::CreateBranchHandler::new(branches.clone()))
        .register_journaled_branches(&journaled, branches.clone(), worktrees.clone())
        // F-27: ignorar desde Cambios
        .register::<VcIgnorePreview, _>(vc::IgnorePreviewQueryHandler::new(ignore.clone()))
        .register::<IgnorePath, _>(vc::IgnorePathHandler::new(ignore.clone()))
        // F-27.3/F-27.4: editor de reglas y archivos con seguimiento ignorados
        .register::<VcRulesFile, _>(vc::RulesFileQueryHandler::new(ignore.clone()))
        .register::<SaveRulesFile, _>(vc::SaveRulesFileHandler::new(ignore.clone()))
        .register::<VcRulesPreview, _>(vc::RulesPreviewQueryHandler::new(ignore.clone()))
        .register::<VcTrackedIgnored, _>(vc::TrackedIgnoredQueryHandler::new(ignore.clone()))
        .register::<UntrackPaths, _>(vc::UntrackPathsHandler::new(ignore))
        // F-36: exportar e importar parches
        .register::<VcPatchExportPreview, _>(vc::PatchExportPreviewQueryHandler::new(
            patches.clone(),
        ))
        .register::<VcExportPatches, _>(vc::ExportPatchesHandler::new(patches.clone()))
        .register::<VcPreviewPatch, _>(vc::PreviewPatchQueryHandler::new(patches.clone()))
        .register::<VcApplyPatch, _>(vc::ApplyPatchHandler::new(patches))
        // F-30: comparar refs
        .register::<VcCompareRefs, _>(vc::CompareRefsQueryHandler::new(compare.clone()))
        .register::<VcCompareFileDiff, _>(vc::CompareFileDiffQueryHandler::new(compare.clone()))
        // F-35: bisect guiado
        .register::<VcBisectState, _>(vc::BisectStateQueryHandler::new(bisect.clone()))
        .register::<VcBisectCheck, _>(vc::BisectCheckQueryHandler::new(bisect.clone()))
        .register::<StartBisect, _>(vc::StartBisectHandler::new(
            bisect.clone(),
            working_tree.clone(),
        ))
        .register::<MarkBisect, _>(vc::MarkBisectHandler::new(bisect.clone()))
        .register::<ResetBisect, _>(vc::ResetBisectHandler::new(bisect))
        // F-37: visor de imágenes y binarios
        .register::<VcBlob, _>(vc::BlobQueryHandler::new(blobs))
        .register::<VcRecoverPreview, _>(vc::RecoverPreviewQueryHandler::new(
            compare.clone(),
            working_tree.clone(),
            branches.clone(),
            clock.clone(),
        ))
        // F-26: submódulos y Git LFS
        .register::<VcSubmodules, _>(vc::SubmodulesQueryHandler::new(submodules.clone()))
        .register::<UpdateSubmodules, _>(vc::UpdateSubmodulesHandler::new(submodules.clone()))
        .register::<SyncSubmodules, _>(vc::SyncSubmodulesHandler::new(submodules.clone()))
        .register::<VcSubmoduleAddPreview, _>(vc::SubmoduleAddPreviewHandler::new(
            submodules.clone(),
        ))
        .register::<AddSubmodule, _>(vc::AddSubmoduleHandler::new(submodules.clone()))
        .register::<VcSubmoduleRemovePreview, _>(vc::SubmoduleRemovePreviewHandler::new(
            submodules.clone(),
        ))
        .register::<RemoveSubmodule, _>(vc::RemoveSubmoduleHandler::new(submodules.clone()))
        .register::<VcSubmoduleRemotePreview, _>(vc::SubmoduleRemotePreviewHandler::new(
            submodules.clone(),
        ))
        .register::<UpdateSubmoduleRemote, _>(vc::UpdateSubmoduleRemoteHandler::new(submodules))
        .register::<VcLfsStatus, _>(vc::LfsStatusQueryHandler::new(lfs.clone()))
        .register::<LfsPull, _>(vc::LfsPullHandler::new(lfs.clone()))
        .register::<LfsFetch, _>(vc::LfsFetchHandler::new(lfs.clone()))
        .register::<VcLfsFsck, _>(vc::LfsFsckQueryHandler::new(lfs.clone()))
        .register::<VcLargeFiles, _>(vc::LargeFilesQueryHandler::new(lfs.clone()))
        .register::<VcLfsTrackPreview, _>(vc::LfsTrackPreviewHandler::new(lfs.clone()))
        .register::<ConfigureLfs, _>(vc::ConfigureLfsHandler::new(lfs))
        // F-29: hooks de git
        .register::<VcHooks, _>(vc::HooksQueryHandler::new(hooks.clone()))
        .register::<VcHookContent, _>(vc::HookContentQueryHandler::new(hooks.clone()))
        .register::<SetHookEnabled, _>(vc::SetHookEnabledHandler::new(hooks.clone()))
        .register::<RunHook, _>(vc::RunHookHandler::new(hooks.clone()))
        .register::<InstallSampleHook, _>(vc::InstallSampleHookHandler::new(hooks))
        // F-40: sparse checkout
        .register::<VcSparseCheckout, _>(vc::SparseCheckoutQueryHandler::new(sparse.clone()))
        .register::<VcSparsePreview, _>(vc::SparsePreviewQueryHandler::new(sparse.clone()))
        .register::<SetSparsePaths, _>(vc::SetSparsePathsHandler::new(sparse.clone()))
        .register::<AddSparsePaths, _>(vc::AddSparsePathsHandler::new(sparse.clone()))
        .register::<SetSparseEnabled, _>(vc::SetSparseEnabledHandler::new(sparse))
        // F-31: verificación de firmas GPG/SSH
        .register::<VcCommitSignatures, _>(vc::CommitSignaturesQueryHandler::new(
            signatures.clone(),
            settings_store.clone(),
            signature_cache.clone(),
        ))
        .register::<VcCommitSignature, _>(vc::CommitSignatureQueryHandler::new(
            signatures.clone(),
            settings_store.clone(),
            signature_cache.clone(),
        ))
        .register::<VcTagSignatures, _>(vc::TagSignaturesQueryHandler::new(
            signatures.clone(),
            settings_store.clone(),
            signature_cache,
        ))
        .register::<VcTrustedKeys, _>(vc::TrustedKeysQueryHandler::new(
            signatures,
            settings_store.clone(),
        ))
        // F-25: reflog, restaurar referencias y deshacer
        .register::<VcReflog, _>(vc::ReflogQueryHandler::new(refs.clone()))
        .register::<VcRefDiff, _>(vc::RefDiffQueryHandler::new(refs.clone()))
        .register::<VcLostCommits, _>(vc::LostCommitsQueryHandler::new(refs.clone()))
        .register::<ExpireReflog, _>(vc::ExpireReflogHandler::new(refs.clone()))
        .register::<VcReflogExpiry, _>(vc::ReflogExpiryQueryHandler::new(refs.clone()))
        .register::<RestoreRef, _>(journaled.wrap(vc::RestoreRefHandler::new(
            refs.clone(),
            working_tree.clone(),
        )))
        .register::<VcUndoPreview, _>(vc::UndoPreviewHandler::new(
            refs.clone(),
            working_tree.clone(),
            journal.clone(),
        ))
        .register::<UndoLastOperation, _>(vc::UndoLastOperationHandler::new(
            refs,
            working_tree.clone(),
            branches.clone(),
            journal,
        ))
        .register::<VcWorktrees, _>(vc::WorktreesQueryHandler::new(
            worktrees.clone(),
            working_tree.clone(),
            worktree_colors.clone(),
        ))
        .register::<VcWorktreeLocation, _>(vc::WorktreeLocationQueryHandler::new(
            settings_store.clone(),
            worktree_locations.clone(),
        ))
        .register::<VcWorktreeSuggestedPath, _>(vc::SuggestedPathQueryHandler::new(
            settings_store.clone(),
            worktree_locations.clone(),
        ))
        .register::<VcValidateWorktreeCreate, _>(vc::ValidateWorktreeCreateHandler::new(
            worktrees.clone(),
            settings_store,
            worktree_locations.clone(),
        ))
        .register::<VcWorktreeDeletePreview, _>(vc::WorktreeDeletePreviewHandler::new(
            worktrees.clone(),
            working_tree.clone(),
        ))
        .register::<VcWorktreePrunePreview, _>(vc::WorktreePrunePreviewHandler::new(
            worktrees.clone(),
        ))
        .register::<CreateWorktree, _>(vc::CreateWorktreeHandler::new(worktrees.clone()))
        .register::<RemoveWorktree, _>(vc::RemoveWorktreeHandler::new(
            worktrees.clone(),
            working_tree.clone(),
            branches,
        ))
        .register::<RemoveAllWorktrees, _>(vc::RemoveAllWorktreesHandler::new(
            worktrees.clone(),
            working_tree.clone(),
        ))
        .register::<LockWorktree, _>(vc::LockWorktreeHandler::new(worktrees.clone()))
        .register::<UnlockWorktree, _>(vc::UnlockWorktreeHandler::new(worktrees.clone()))
        .register::<SetWorktreeRepoBase, _>(vc::SetWorktreeRepoBaseHandler::new(worktree_locations))
        .register::<SetWorktreeColor, _>(vc::SetWorktreeColorHandler::new(
            worktrees.clone(),
            worktree_colors.clone(),
        ))
        .register::<EnsureWorktreeColors, _>(vc::EnsureWorktreeColorsHandler::new(
            worktrees.clone(),
            worktree_colors,
        ))
        .register::<PruneWorktrees, _>(vc::PruneWorktreesHandler::new(worktrees))
        .register::<VcRemotes, _>(vc::RemotesQueryHandler::new(remotes.clone()))
        .register::<ValidateRemote, _>(vc::ValidateRemoteHandler)
        .register::<VcForcePushPreview, _>(vc::ForcePushPreviewHandler::new(remotes.clone()))
        .register::<Fetch, _>(vc::FetchHandler::new(remotes.clone()))
        .register::<Pull, _>(vc::PullHandler::new(remotes.clone()))
        .register::<Push, _>(vc::PushHandler::new(remotes.clone()))
        .register::<ForcePush, _>(vc::ForcePushHandler::new(remotes.clone()))
        .register::<AddRemote, _>(vc::AddRemoteHandler::new(remotes.clone()))
        .register::<RenameRemote, _>(vc::RenameRemoteHandler::new(remotes.clone()))
        .register::<SetRemoteUrl, _>(vc::SetRemoteUrlHandler::new(remotes.clone()))
        .register::<RemoveRemote, _>(vc::RemoveRemoteHandler::new(remotes))
        // Insights
        .register::<InsightsActivity, _>(insights::ActivityQueryHandler::new(
            history,
            clock.clone(),
        ))
        // Identity
        .register::<ListProfiles, _>(identity::ListProfilesHandler::new(
            profiles.clone(),
            identity_git.clone(),
        ))
        .register::<CurrentIdentity, _>(identity::CurrentIdentityHandler::new(
            profiles.clone(),
            identity_git.clone(),
        ))
        .register::<SaveProfile, _>(identity::SaveProfileHandler::new(
            profiles.clone(),
            Arc::new(UuidIdGenerator),
        ))
        .register::<DeleteProfile, _>(identity::DeleteProfileHandler::new(profiles.clone()))
        .register::<SaveRule, _>(identity::SaveRuleHandler::new(profiles.clone()))
        .register::<DeleteRule, _>(identity::DeleteRuleHandler::new(profiles.clone()))
        .register::<ApplyProfile, _>(identity::ApplyProfileHandler::new(
            profiles.clone(),
            identity_git.clone(),
        ))
        .register::<AutoApplyIdentity, _>(identity::AutoApplyIdentityHandler::new(
            profiles.clone(),
            identity_git.clone(),
        ))
        .register::<ImportGlobalIdentity, _>(identity::ImportGlobalIdentityHandler::new(
            profiles.clone(),
            Arc::new(UuidIdGenerator),
            identity_git.clone(),
        ))
        .register::<SetGlobalProfile, _>(identity::SetGlobalProfileHandler::new(
            profiles.clone(),
            identity_git.clone(),
        ))
        .register::<SyncGlobalIdentity, _>(identity::SyncGlobalIdentityHandler::new(
            profiles,
            Arc::new(UuidIdGenerator),
            identity_git,
        ))
        // Assistant
        .register::<AiSettings, _>(assistant::AiSettingsQueryHandler::new(
            ai_store.clone(),
            secrets.clone(),
        ))
        .register::<ListModels, _>(assistant::ListModelsHandler::new(
            secrets.clone(),
            registry.clone(),
        ))
        .register::<GenerateCommitMessage, _>(assistant::GenerateCommitMessageHandler::new(
            ai_store.clone(),
            secrets.clone(),
            registry.clone(),
            text_source.clone(),
        ))
        .register::<ExplainCommit, _>(assistant::ExplainCommitHandler::new(
            ai_store.clone(),
            secrets.clone(),
            registry.clone(),
            text_source.clone(),
        ))
        .register::<GeneratePullRequest, _>(assistant::GeneratePullRequestHandler::new(
            ai_store.clone(),
            secrets.clone(),
            registry.clone(),
            text_source.clone(),
        ))
        .register::<Chat, _>(
            assistant::ChatHandler::new(
                ai_store.clone(),
                secrets.clone(),
                registry.clone(),
                text_source.clone(),
            )
            .with_memory(memory_service.clone())
            .with_secrets_policy(secrets_policy.clone()),
        )
        .register::<ChatContextPreview, _>(
            assistant::ChatContextPreviewHandler::new(text_source.clone())
                .with_memory(memory_service.clone())
                .with_secrets_policy(secrets_policy.clone()),
        )
        .register::<AgentRun, _>(
            assistant::AgentRunHandler::new(
                assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
                memory_service.clone(),
                text_source.clone(),
            )
            .with_secrets_policy(secrets_policy.clone()),
        )
        .register::<RenderChatPrompt, _>(assistant::RenderChatPromptHandler::new(
            text_source.clone(),
        ))
        .register::<ChatPrompts, _>(assistant::ChatPromptsQueryHandler::new(
            prompts_store.clone(),
        ))
        .register::<SaveChatPrompt, _>(assistant::SaveChatPromptHandler::new(
            prompts_store.clone(),
            chat_ids.clone(),
        ))
        .register::<DeleteChatPrompt, _>(assistant::DeleteChatPromptHandler::new(prompts_store))
        .register::<ChatHistoryList, _>(assistant::ChatHistoryListHandler::new(
            chat_history_store.clone(),
        ))
        .register::<ChatHistoryGet, _>(assistant::ChatHistoryGetHandler::new(
            chat_history_store.clone(),
        ))
        .register::<ChatHistorySave, _>(assistant::SaveChatHistoryHandler::new(
            chat_history_store.clone(),
            chat_ids,
            clock.clone(),
        ))
        .register::<ChatHistoryDelete, _>(assistant::DeleteChatHistoryHandler::new(
            chat_history_store.clone(),
        ))
        .register::<ChatHistoryRename, _>(assistant::RenameChatHistoryHandler::new(
            chat_history_store.clone(),
        ))
        .register::<ChatHistoryArchive, _>(assistant::ArchiveChatHistoryHandler::new(
            chat_history_store,
        ))
        .register::<SuggestConflictResolution, _>(assistant::SuggestConflictResolutionHandler::new(
            assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
            conflict.clone(),
        ))
        .register::<ResolveAllConflicts, _>(assistant::ResolveAllConflictsHandler::new(
            assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
            conflict,
        ))
        .register::<SshConnections, _>(ssh::SshConnectionsHandler::new(ssh_store.clone()))
        .register::<SaveSshConnection, _>(ssh::SaveSshConnectionHandler::new(
            ssh_store.clone(),
            Arc::new(UuidIdGenerator),
        ))
        .register::<DeleteSshConnection, _>(ssh::DeleteSshConnectionHandler::new(
            ssh_store.clone(),
            ssh_repos.clone(),
        ))
        .register::<TestSshConnection, _>(ssh::TestSshConnectionHandler::new(ssh_gateway.clone()))
        .register::<SshListDirectory, _>(ssh::SshListDirectoryHandler::new(
            ssh_store.clone(),
            ssh_gateway.clone(),
        ))
        .register::<SshFindRepositories, _>(ssh::SshFindRepositoriesHandler::new(
            ssh_store.clone(),
            ssh_gateway.clone(),
        ))
        .register::<SshRepositories, _>(ssh::SshRepositoriesHandler::new(
            ssh_store.clone(),
            ssh_repos.clone(),
        ))
        .register::<AddSshRepositories, _>(ssh::AddSshRepositoriesHandler::new(
            ssh_store.clone(),
            ssh_repos.clone(),
        ))
        .register::<RemoveSshRepository, _>(ssh::RemoveSshRepositoryHandler::new(ssh_repos.clone()))
        .register::<SshCloneRepository, _>(ssh::SshCloneRepositoryHandler::new(
            ssh_store.clone(),
            ssh_gateway.clone(),
            ssh_repos,
        ))
        .register::<SshRepositoryStatus, _>(ssh::SshRepositoryStatusHandler::new(
            ssh_store,
            ssh_gateway,
        ))
        .register::<SshKeys, _>(ssh::SshKeysHandler::new(ssh_keys.clone(), ssh_key_identity))
        .register::<GenerateSshKey, _>(ssh::GenerateSshKeyHandler::new(ssh_keys.clone()))
        .register::<SshPublicKey, _>(ssh::SshPublicKeyHandler::new(ssh_keys.clone()))
        .register::<AddSshKeyToAgent, _>(ssh::AddSshKeyToAgentHandler::new(ssh_keys.clone()))
        .register::<ImportSshKey, _>(ssh::ImportSshKeyHandler::new(ssh_keys.clone()))
        .register::<DeleteSshKey, _>(ssh::DeleteSshKeyHandler::new(ssh_keys.clone()))
        .register::<TestSshKey, _>(ssh::TestSshKeyHandler::new(ssh_keys.clone()))
        .register::<UploadSshKeyToGitHub, _>(ssh::UploadSshKeyToGitHubHandler::new(
            ssh_keys,
            gateway.clone(),
        ))
        .register::<ForgeAccounts, _>(forge::ForgeAccountsHandler::new(forge_store.clone()))
        .register::<ConnectForge, _>(forge::ConnectForgeHandler::new(
            forge_store.clone(),
            secrets.clone(),
            forge_api.clone(),
        ))
        .register::<DisconnectForge, _>(forge::DisconnectForgeHandler::new(
            forge_store.clone(),
            secrets.clone(),
        ))
        .register::<ForgeRepositories, _>(forge::ForgeRepositoriesHandler::new(
            forge_store.clone(),
            secrets.clone(),
            forge_api,
        ))
        .register::<ConfigureProvider, _>(assistant::ConfigureProviderHandler::new(
            ai_store.clone(),
            secrets.clone(),
        ))
        .register::<RemoveProviderKey, _>(assistant::RemoveProviderKeyHandler::new(
            ai_store.clone(),
            secrets.clone(),
        ))
        .register::<UpdateAiPreferences, _>(assistant::UpdateAiPreferencesHandler::new(
            ai_store.clone(),
        ))
        .register::<TestConnection, _>(assistant::TestConnectionHandler::new(
            ai_store,
            secrets,
            registry,
            monotonic_ms,
        ))
        // GitHub mediante `gh` (F-13)
        .register::<GhStatus, _>(github::StatusQueryHandler::new(gateway.clone()))
        .register::<GhPullRequests, _>(github::PullRequestsQueryHandler::new(gateway.clone()))
        .register::<GhPullRequest, _>(github::PullRequestQueryHandler::new(gateway.clone()))
        .register::<GhCreatePullRequest, _>(github::CreatePullRequestHandler::new(gateway.clone()))
        .register::<GhCheckoutPullRequest, _>(github::CheckoutPullRequestHandler::new(
            gateway.clone(),
        ))
        .register::<GhIssues, _>(github::IssuesQueryHandler::new(gateway.clone()))
        .register::<GhIssue, _>(github::IssueQueryHandler::new(gateway.clone()))
        .register::<GhCreateIssue, _>(github::CreateIssueHandler::new(gateway.clone()))
        .register::<GhCreateIssueBranch, _>(github::CreateIssueBranchHandler::new(gateway.clone()))
        .register::<GhRepositories, _>(github::RepositoriesQueryHandler::new(gateway.clone()))
        .register::<GhOwners, _>(github::OwnersQueryHandler::new(gateway.clone()))
        .register::<GhCreateRepository, _>(github::CreateRepositoryHandler::new(gateway.clone()))
        .register::<GhNotifications, _>(github::NotificationsQueryHandler::new(gateway.clone()))
        .register::<GhMarkNotificationRead, _>(github::MarkNotificationReadHandler::new(
            gateway.clone(),
        ))
        .register::<GhMarkAllNotificationsRead, _>(github::MarkAllNotificationsReadHandler::new(
            gateway,
        ))
        // F-33: revisión de código
        .register::<ReviewOpen, _>(review::OpenReviewHandler::new(
            compare.clone(),
            review_git.clone(),
            review_store.clone(),
        ))
        .register::<MarkReviewFile, _>(review::MarkReviewFileHandler::new(review_store.clone()))
        .register::<SaveReviewDraft, _>(review::SaveReviewDraftHandler::new(
            review_store.clone(),
            Arc::new(UuidIdGenerator),
            clock.clone(),
        ))
        .register::<DeleteReviewDraft, _>(review::DeleteReviewDraftHandler::new(
            review_store.clone(),
        ))
        .register::<PublishReview, _>(review::PublishReviewHandler::new(
            compare.clone(),
            review_store,
            review_gh.clone(),
        ))
        .register::<ReviewPrComments, _>(review::ReviewPrCommentsHandler::new(
            compare.clone(),
            review_gh,
        ))
        .register::<ReviewWithAi, _>(
            review::ReviewWithAiHandler::new(review_completion, compare, review_git)
                .with_secrets_policy(secrets_policy),
        )
        // F-38: archivar y notas de commit
        .register::<ArchiveRef, _>(vc::ArchiveRefHandler::new(f38_archive))
        .register::<VcCommitNote, _>(vc::CommitNoteQueryHandler::new(f38_notes.clone()))
        .register::<SetCommitNote, _>(vc::SetCommitNoteHandler::new(f38_notes.clone()))
        .register::<RemoveCommitNote, _>(vc::RemoveCommitNoteHandler::new(f38_notes.clone()))
        .register::<VcNotes, _>(vc::NotesQueryHandler::new(f38_notes.clone()))
        .register::<PushNotes, _>(vc::PushNotesHandler::new(f38_notes))
        // F-41: mejoras de código con IA y diffs sugeridos
        .register::<PlanImprovements, _>(review::PlanImprovementsHandler::new(
            f41_improvements.clone(),
        ))
        .register::<AnalyzeImprovements, _>(review::AnalyzeImprovementsHandler::new(
            f41_improvements,
        ))
        .register::<CheckSuggestedPatch, _>(review::CheckSuggestedPatchHandler::new(
            f41_patches.clone(),
        ))
        .register::<ApplySuggestedPatch, _>(review::ApplySuggestedPatchHandler::new(f41_patches))
        // F-21: memoria del repositorio y MCP
        .register::<MemoryStatus, _>(memory::StatusHandler::new(memory_service.clone()))
        .register::<MemoryModuleMap, _>(memory::ModuleMapHandler::new(memory_service.clone()))
        .register::<MemoryCommitNotes, _>(CommitNotesHandler::new(commit_review.clone()))
        .register::<MemoryCommitTimeline, _>(CommitTimelineHandler::new(commit_review.clone()))
        .register::<MemoryCommitReviewPlan, _>(CommitReviewPlanHandler::new(commit_review.clone()))
        .register::<MemoryCommitReviewStatus, _>(CommitReviewStatusHandler::new(
            commit_review.clone(),
            commit_worker.clone(),
        ))
        .register::<MemorySetCommitReview, _>(SetCommitReviewHandler::new(
            commit_review.clone(),
            commit_worker.clone(),
        ))
        .register::<MemoryReviewCommits, _>(ReviewCommitsHandler::new(
            commit_review.clone(),
            commit_worker.clone(),
        ))
        .register::<MemoryEngramPublishStatus, _>(EngramPublishStatusHandler::new(
            note_publisher.clone(),
            commit_worker.clone(),
        ))
        .register::<MemorySetEngramPublish, _>(SetEngramPublishHandler::new(note_publisher.clone()))
        .register::<MemoryPublishCommitNotes, _>(PublishCommitNotesHandler::new(
            note_publisher.clone(),
            commit_worker.clone(),
        ))
        .register::<MemoryCancelCommitReview, _>(CancelCommitReviewHandler::new(
            commit_worker.clone(),
        ))
        .register::<MemorySearch, _>(memory::SearchHandler::new(memory_service.clone()))
        .register::<MemoryRepoMap, _>(memory::RepoMapHandler::new(memory_service.clone()))
        .register::<MemoryGetContext, _>(memory::GetContextHandler::new(memory_service.clone()))
        .register::<MemorySymbol, _>(memory::SymbolHandler::new(memory_service.clone()))
        .register::<MemoryConsumers, _>(memory::ConsumersHandler::new(memory_service.clone()))
        .register::<MemoryNeighbors, _>(memory::NeighborsHandler::new(memory_service.clone()))
        .register::<MemoryShortestPath, _>(memory::ShortestPathHandler::new(memory_service.clone()))
        .register::<MemoryGodNodes, _>(memory::GodNodesHandler::new(memory_service.clone()))
        .register::<MemoryGraphStats, _>(memory::GraphStatsHandler::new(memory_service.clone()))
        .register::<MemoryEvolution, _>(memory::EvolutionHandler::new(memory_service.clone()))
        .register::<MemoryExplain, _>(memory::ExplainHandler::new(memory_service.clone()))
        .register::<MemoryDoctor, _>(memory::DoctorHandler::new(memory_service.clone()))
        .register::<MemoryEval, _>(memory::EvalHandler::new(memory_service.clone()))
        .register::<MemoryDeletePreview, _>(memory::DeletePreviewHandler::new(
            memory_service.clone(),
        ))
        .register::<MemoryIndexNow, _>(memory::IndexNowHandler::new(memory_service.clone()))
        .register::<MemoryPause, _>(memory::PauseHandler::new(memory_service.clone()))
        .register::<MemoryResume, _>(memory::ResumeHandler::new(memory_service.clone()))
        .register::<MemorySetEnabled, _>(memory::SetEnabledHandler::new(memory_service.clone()))
        .register::<MemoryDelete, _>(memory::DeleteHandler::new(memory_service.clone()))
        .register::<MemoryGc, _>(memory::GcHandler::new(memory_service.clone()))
        .register::<McpStatus, _>(memory::McpStatusHandler::new(memory_service.clone()))
        .register::<McpClients, _>(memory::McpClientsHandler::new(memory_service.clone()))
        .register::<McpConfigureClient, _>(memory::McpConfigureHandler::new(memory_service.clone()))
        .register::<McpStart, _>(memory::McpStartHandler::new(memory_service.clone()))
        .register::<McpStop, _>(memory::McpStopHandler::new(memory_service.clone()))
        .register::<McpRevokeClient, _>(memory::McpRevokeHandler::new(memory_service.clone()))
}

/// F-25: envuelve los handlers de historia para registrar el diario de operaciones.
struct Journaling {
    refs: Arc<GitRefs>,
    journal: Arc<dyn DocumentStore<arka_core::version_control::domain::OperationJournal>>,
    clock: Arc<SystemClock>,
}

impl Journaling {
    fn wrap<H>(&self, inner: H) -> vc::JournaledHandler<H> {
        vc::JournaledHandler::new(
            inner,
            self.refs.clone(),
            self.journal.clone(),
            self.clock.clone(),
        )
    }
}

/// F-05 (#407): registra el borrado de una rama y el borrado en lote siempre a través del
/// diario de operaciones, para que «Deshacer» pueda restaurar lo borrado.
trait JournaledBranches {
    fn register_journaled_branches(
        self,
        journaled: &Journaling,
        branches: Arc<GitBranches>,
        worktrees: Arc<GitWorktrees>,
    ) -> Self;
}

impl JournaledBranches for Bus {
    fn register_journaled_branches(
        self,
        journaled: &Journaling,
        branches: Arc<GitBranches>,
        worktrees: Arc<GitWorktrees>,
    ) -> Self {
        self.register::<DeleteBranch, _>(
            journaled.wrap(vc::DeleteBranchHandler::new(branches.clone())),
        )
        .register::<DeleteBranches, _>(
            journaled.wrap(vc::DeleteBranchesHandler::new(branches, worktrees)),
        )
    }
}

/// F-21.5/F-21.6: servidor MCP creado de forma perezosa para romper el ciclo
/// `MemoryService ↔ McpControl` sin abrir puertos hasta que el usuario lo pida.
struct LazyMcp {
    data_dir: PathBuf,
    facade: OnceLock<Arc<MemoryService>>,
    server: std::sync::Mutex<Option<Arc<McpServer>>>,
}

impl LazyMcp {
    fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            facade: OnceLock::new(),
            server: std::sync::Mutex::new(None),
        }
    }

    fn attach(&self, facade: Arc<MemoryService>) {
        let _ = self.facade.set(facade);
        // M06: si la sesión anterior dejó MCP activo, se restablece sin comandos manuales.
        if self.data_dir.join("mcp-session.json").exists()
            && let Ok(server) = self.ensure()
        {
            let _ = server.start();
        }
    }

    fn ensure(&self) -> AppResult<Arc<McpServer>> {
        if let Some(server) = self
            .server
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            return Ok(server);
        }
        let facade = self.facade.get().cloned().ok_or_else(|| {
            arka_core::shared::DomainError::new("mcp.not-ready", "MCP aún no está listo")
        })?;
        // F-44.2: las herramientas `mem_*` de Engram viajan con el MCP de Arka.
        let server = Arc::new(
            McpServer::new(facade, self.data_dir.clone())
                .with_engram(Arc::new(arka_infra::EngramMcpBridge::default())),
        );
        *self.server.lock().unwrap_or_else(|e| e.into_inner()) = Some(server.clone());
        Ok(server)
    }
}

impl McpControl for LazyMcp {
    fn status(&self) -> McpStatusDto {
        self.server
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.status())
            .unwrap_or_else(|| McpStatusDto {
                enabled: false,
                running: false,
                host: "127.0.0.1".into(),
                ..Default::default()
            })
    }

    fn start(&self) -> AppResult<()> {
        self.ensure()?.start()
    }

    fn stop(&self) -> AppResult<()> {
        if let Some(server) = self
            .server
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            server.stop()?;
        }
        Ok(())
    }

    fn configure(
        &self,
        client: &str,
        repo: Option<&str>,
        write: bool,
    ) -> AppResult<McpClientConfigDto> {
        self.ensure()?.configure(client, repo, write)
    }

    fn revoke(&self, client: &str) -> AppResult<()> {
        self.ensure()?.revoke(client)
    }
}

/// F-21.3: al abrir un repo se lanza la indexación en segundo plano si está desfasado.
struct OpenRepositoryAndMemory {
    inner: ws::OpenRepositoryHandler,
    memory: Arc<MemoryService>,
}

#[async_trait]
impl Handler<OpenRepository> for OpenRepositoryAndMemory {
    async fn handle(&self, msg: OpenRepository, ctx: &Ctx) -> AppResult<RecentRepositoryDto> {
        let out = self.inner.handle(msg, ctx).await?;
        // #415: abrir el repo no falla por la memoria, pero el motivo queda registrado.
        if let Err(e) = self.memory.auto_index(&out.path).await {
            eprintln!("Arka: indexación automática ({}): {}", e.code, e.message);
        }
        Ok(out)
    }
}

/// `system.environment`: versiones de git y gh, plataforma y versión de la app.
struct EnvironmentHandler {
    probe: EnvironmentProbe,
    app_version: String,
}

#[async_trait]
impl Handler<SystemEnvironment> for EnvironmentHandler {
    async fn handle(&self, _msg: SystemEnvironment, _ctx: &Ctx) -> AppResult<EnvironmentDto> {
        let v = self.probe.versions().await;
        Ok(EnvironmentDto {
            git_version: v.git,
            gh_version: v.gh,
            platform: platform().into(),
            app_version: self.app_version.clone(),
            home_dir: std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .unwrap_or_default(),
        })
    }
}

/// Nombres de plataforma compatibles con la UI (`darwin`, `win32`, `linux`).
fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    }
}

/// Decorador de `settings.update`: además de guardar, aplica las rutas de git y `gh`
/// a los adaptadores compartidos.
struct UpdateSettingsAndPaths<S: DocumentStore<AppSettingsDto>> {
    inner: settings::UpdateSettingsHandler,
    store: Arc<S>,
    git: GitRunner,
    gh: GhCli,
    /// Efectos del shell tras guardar (idioma de la bandeja).
    on_saved: Box<dyn Fn(&AppSettingsDto) + Send + Sync>,
}

#[async_trait]
impl<S: DocumentStore<AppSettingsDto> + 'static> Handler<UpdateSettings>
    for UpdateSettingsAndPaths<S>
{
    async fn handle(&self, msg: UpdateSettings, ctx: &Ctx) -> AppResult<()> {
        self.inner.handle(msg, ctx).await?;
        let settings = self.store.load().await?;
        (self.on_saved)(&settings);
        self.git.set_git_path(settings.git_path);
        self.gh.set_gh_path(settings.gh_path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_core::shared::InMemoryDocumentStore;
    use arka_core::version_control::domain::OperationJournal;
    use arka_infra::git_args;

    #[tokio::test]
    async fn delete_branches_en_el_bus_real_queda_en_el_diario_para_deshacer() {
        let tmp = tempfile::tempdir().unwrap();
        // git no lee `GIT_CONFIG_GLOBAL` con el prefijo `\\?\` que añade Windows.
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let root = match root.to_string_lossy().strip_prefix(r"\\?\") {
            Some(rest) => std::path::PathBuf::from(rest),
            None => root,
        };
        let repo_dir = root.join("repo");
        std::fs::create_dir(&repo_dir).unwrap();
        let repo = repo_dir.to_string_lossy().into_owned();
        let global = root.join(".gitconfig-global");
        std::fs::write(&global, "").unwrap();
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy().into_owned())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Test")
            .with_env("GIT_AUTHOR_EMAIL", "t@x.com")
            .with_env("GIT_COMMITTER_NAME", "Test")
            .with_env("GIT_COMMITTER_EMAIL", "t@x.com");
        git.exec(&repo, &git_args!["init", "-q", "-b", "main"])
            .await
            .unwrap();
        git.exec(&repo, &git_args!["config", "user.name", "Test"])
            .await
            .unwrap();
        git.exec(&repo, &git_args!["config", "user.email", "t@x.com"])
            .await
            .unwrap();
        std::fs::write(repo_dir.join("a.txt"), "uno\n").unwrap();
        git.exec(&repo, &git_args!["add", "--", "a.txt"])
            .await
            .unwrap();
        git.exec(&repo, &git_args!["commit", "-q", "-m", "inicial"])
            .await
            .unwrap();
        git.exec(&repo, &git_args!["branch", "feature/a"])
            .await
            .unwrap();

        let branches = Arc::new(GitBranches::new(git.clone()));
        let worktrees = Arc::new(GitWorktrees::new(git.clone()));
        let journal = Arc::new(InMemoryDocumentStore::new(OperationJournal::default()));
        let journaled = Journaling {
            refs: Arc::new(GitRefs::new(git.clone())),
            journal: journal.clone(),
            clock: Arc::new(SystemClock),
        };
        let bus = Bus::new()
            .register_journaled_branches(&journaled, branches.clone(), worktrees.clone())
            .register::<VcUndoPreview, _>(vc::UndoPreviewHandler::new(
                journaled.refs.clone(),
                Arc::new(GitWorkingTree::new(git.clone())),
                journal,
            ));

        let out: OperationOutcomeDto = bus
            .dispatch(
                DeleteBranches {
                    repo: repo.clone(),
                    names: vec!["feature/a".into()],
                    force: false,
                },
                &Ctx::default(),
            )
            .await
            .unwrap();
        assert_eq!(out.branch_results[0].status, BranchDeleteStatusDto::Deleted);
        assert!(
            git.exec(
                &repo,
                &git_args!["rev-parse", "--verify", "refs/heads/feature/a"]
            )
            .await
            .is_err()
        );

        let plan: UndoPlanDto = bus
            .dispatch(VcUndoPreview { repo: repo.clone() }, &Ctx::default())
            .await
            .unwrap();
        assert_eq!(plan.action, Some(UndoActionDto::RecreateBranches));
    }
}
