//! Cada mensaje del contrato que pertenece al núcleo tiene exactamente un handler (constitución IV).

use std::sync::Arc;

use arka_contract::*;
use futures::executor::block_on;

use crate::agent_memory::application as agent_memory;
use crate::agent_memory::application::fakes::FakeEngram;
use crate::assistant::application::fakes::{
    FakeAi, FakeConflicts as FakeAiConflicts, FakeSource, MemorySecrets, SeqChatIds,
};
use crate::assistant::application::{self as assistant, AiProviderRegistry};
use crate::assistant::domain::{AiSettingsState, ChatHistoryState, PromptLibrary};
use crate::audit::application as audit;
use crate::audit::application::fakes::FakeAuditTrail;
use crate::github::application as github;
use crate::github::application::fakes::FakeGitHub;
use crate::identity::application as identity;
use crate::identity::application::fakes::{FakeGitIdentity, SeqIds};
use crate::identity::domain::ProfilesSnapshot;
use crate::insights::application as insights;
use crate::integrations::application as forge;
use crate::integrations::application::fakes::FakeForgeApi;
use crate::memory::application as memory;
use crate::memory::application::commit_review::{
    CancelCommitReviewHandler, CommitNotesHandler, CommitReviewPlanHandler, CommitReviewService,
    CommitReviewStatusHandler, CommitTimelineHandler, ReviewCommitsHandler, SetCommitReviewHandler,
};
use crate::memory::application::external_publish::{
    EngramPublishStatusHandler, NotePublisher, PublishCommitNotesHandler, SetEngramPublishHandler,
};
use crate::memory::application::fakes::{
    FakeCommitLog, FakeInsightModel, FakeSink, InMemoryInsightStore, InMemoryOutbox, ManualReviewer,
};
use crate::memory::application::fakes::{
    FakeFacade, FakeMcp, InMemoryMemoryStore, InMemorySource, ManualIndexer, NullEnricher,
    NullHistory,
};
use crate::memory::application::handlers::MemoryService;
use crate::review::application as review;
use crate::review::application::fakes::{FakeReviewGateway, FakeReviewGit, SeqDraftIds};
use crate::review::domain::ReviewBook;
use crate::settings::application as settings;
use crate::settings::application::fakes::{FakeAutostart, FakeGitConfig};
use crate::shared::{Bus, Ctx, FixedClock, InMemoryDocumentStore};
use crate::ssh::application as ssh;
use crate::ssh::application::fakes::{FakeSshGateway, FakeSshKeys, SeqSshIds};
use crate::system::application as system;
use crate::system::application::fakes::{FakeInstaller, FakeTools, FakeVolumes};
use crate::updates::application as updates;
use crate::updates::application::fakes::FakeUpdater;
use crate::updates::domain::InstallKind;
use crate::version_control::application as vc;
use crate::version_control::application::fakes::FakeBisect;
use crate::version_control::application::fakes::{
    FakeBranches, FakeCompare, FakeConflicts, FakeFileHistory, FakeHistory, FakeHooks, FakeIgnore,
    FakeIntegration, FakeLfs, FakeMaintenance, FakePatch, FakePatches, FakeRefs, FakeRemotes,
    FakeSignatures, FakeSparse, FakeStashes, FakeSubmodules, FakeTags, FakeWorkingTree,
    FakeWorktrees,
};
use crate::version_control::domain::{RepositorySizeHistory, WorktreeColors, WorktreeLocations};
use crate::workspace::application as ws;
use crate::workspace::application::fakes::{FakeFactory, FakeInspector, FakeScanner, SeqGroupIds};
use crate::workspace::domain::ProjectGroups;

fn bus() -> Bus {
    let updater = Arc::new(FakeUpdater::new("", InstallKind::Development));
    let clock = Arc::new(FixedClock::at("2026-11-29T10:00:00Z"));
    // F-43 / F-44: software de terceros y Engram.
    let tool_probe = Arc::new(FakeTools::new(crate::system::domain::Os::Linux));
    let engram = Arc::new(FakeEngram::default());
    let review_compare = Arc::new(FakeCompare::default());
    let review_git = Arc::new(FakeReviewGit::default());
    let review_store = Arc::new(InMemoryDocumentStore::new(ReviewBook::default()));
    let review_gateway = Arc::new(FakeReviewGateway::default());
    // F-38: notas de commit.
    let f38_notes = Arc::new(crate::version_control::application::fakes::FakeNotes::default());
    let f41_patches = Arc::new(crate::review::application::fakes::FakePatches::default());
    let refs = Arc::new(FakeRefs::default());
    let hooks = Arc::new(FakeHooks::default());
    let sparse = Arc::new(FakeSparse::default());
    let journal = Arc::new(InMemoryDocumentStore::new(
        crate::version_control::domain::OperationJournal::default(),
    ));
    let history = Arc::new(FakeHistory::new());
    let file_history = Arc::new(FakeFileHistory::default());
    let wt = Arc::new(FakeWorkingTree::new());
    let bisect = Arc::new(FakeBisect::default());
    let branches = Arc::new(FakeBranches::default());
    let stashes = Arc::new(FakeStashes::default());
    let tags = Arc::new(FakeTags::default());
    let worktrees = Arc::new(FakeWorktrees::default());
    let worktree_colors = Arc::new(InMemoryDocumentStore::new(WorktreeColors::default()));
    let worktree_locations = Arc::new(InMemoryDocumentStore::new(WorktreeLocations::default()));
    let remotes = Arc::new(FakeRemotes::default());
    let maintenance = Arc::new(FakeMaintenance::default());
    let size_history = Arc::new(InMemoryDocumentStore::new(RepositorySizeHistory::default()));
    let patches = Arc::new(FakePatch::default());
    let integration = Arc::new(FakeIntegration::default());
    let conflicts = Arc::new(FakeConflicts::default());
    let ai_conflicts = Arc::new(FakeAiConflicts::default());
    let inspector = Arc::new(FakeInspector::default());
    let factory = Arc::new(FakeFactory::default());
    let recents = Arc::new(InMemoryDocumentStore::new(Vec::new()));
    let groups = Arc::new(InMemoryDocumentStore::new(ProjectGroups::empty()));
    let scanner = Arc::new(FakeScanner::default());
    let profiles = Arc::new(InMemoryDocumentStore::new(ProfilesSnapshot::default()));
    let identity_ids: Arc<SeqIds> = Arc::new(SeqIds::default());
    let git_identity = Arc::new(FakeGitIdentity::new());
    let ai_store = Arc::new(InMemoryDocumentStore::new(AiSettingsState::default()));
    let prompts_store = Arc::new(InMemoryDocumentStore::new(PromptLibrary::default()));
    let chat_history = Arc::new(InMemoryDocumentStore::new(ChatHistoryState::default()));
    let chat_ids = Arc::new(SeqChatIds::default());
    let secrets = Arc::new(MemorySecrets::default());
    let forge_store = Arc::new(InMemoryDocumentStore::new(Vec::new()));
    let forge_api = Arc::new(FakeForgeApi::with_user("ana"));
    let registry = Arc::new(AiProviderRegistry::new(vec![Arc::new(FakeAi::default())]));
    let source = Arc::new(FakeSource::default());
    let app_settings = Arc::new(InMemoryDocumentStore::new(AppSettingsDto::default()));
    let signatures = Arc::new(FakeSignatures::default());
    let signature_cache = Arc::new(vc::SignatureCache::default());
    let github = Arc::new(FakeGitHub::ready());
    let audit_trail = Arc::new(FakeAuditTrail::default());

    let memory_service = Arc::new(MemoryService::new(
        Arc::new(InMemoryMemoryStore::default()),
        Arc::new(InMemorySource::default()),
        Arc::new(NullHistory),
        Arc::new(NullEnricher),
        Arc::new(ManualIndexer::default()),
        Arc::new(FakeMcp::default()),
        "/home/ci".into(),
    ));
    let insight_store = Arc::new(InMemoryInsightStore::default());
    let note_publisher = Arc::new(NotePublisher::new(
        insight_store.clone(),
        Arc::new(InMemoryOutbox::default()),
        Arc::new(FakeSink::not_detected()),
        clock.clone(),
        "/home/ci".into(),
    ));
    let commit_review = Arc::new(
        CommitReviewService::new(
            Arc::new(FakeCommitLog::default()),
            insight_store,
            Arc::new(FakeInsightModel::new(false, "")),
            clock.clone(),
            "/home/ci".into(),
        )
        .with_publisher(note_publisher.clone()),
    );
    let commit_worker = Arc::new(ManualReviewer::default());

    let ssh_store = Arc::new(InMemoryDocumentStore::new(Vec::new()));
    let ssh_repos = Arc::new(InMemoryDocumentStore::new(Vec::new()));
    let ssh_gateway = Arc::new(FakeSshGateway::default());
    let ssh_keys = Arc::new(FakeSshKeys::default());

    let git_config = Arc::new(FakeGitConfig::default());

    let f41_improvements = review::ImprovementsService::new(
        assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
        Arc::new(FakeCompare::default()),
        Arc::new(FakeReviewGit::default()),
    );
    Bus::new()
        .register::<SshConnections, _>(ssh::SshConnectionsHandler::new(ssh_store.clone()))
        .register::<SaveSshConnection, _>(ssh::SaveSshConnectionHandler::new(
            ssh_store.clone(),
            Arc::new(SeqSshIds::default()),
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
        .register::<SshKeys, _>(ssh::SshKeysHandler::new(
            ssh_keys.clone(),
            git_identity.clone(),
        ))
        .register::<GenerateSshKey, _>(ssh::GenerateSshKeyHandler::new(ssh_keys.clone()))
        .register::<SshPublicKey, _>(ssh::SshPublicKeyHandler::new(ssh_keys.clone()))
        .register::<AddSshKeyToAgent, _>(ssh::AddSshKeyToAgentHandler::new(ssh_keys.clone()))
        .register::<ImportSshKey, _>(ssh::ImportSshKeyHandler::new(ssh_keys.clone()))
        .register::<DeleteSshKey, _>(ssh::DeleteSshKeyHandler::new(ssh_keys.clone()))
        .register::<TestSshKey, _>(ssh::TestSshKeyHandler::new(ssh_keys.clone()))
        .register::<UploadSshKeyToGitHub, _>(ssh::UploadSshKeyToGitHubHandler::new(
            ssh_keys,
            github.clone(),
        ))
        .register::<SystemVolumes, _>(system::VolumesQueryHandler::new(Arc::new(
            FakeVolumes::default(),
        )))
        .register::<ThirdPartyTools, _>(system::ThirdPartyToolsHandler::new(tool_probe.clone()))
        .register::<InstallThirdPartyTool, _>(system::InstallThirdPartyToolHandler::new(
            tool_probe.clone(),
            Arc::new(FakeInstaller::default()),
        ))
        .register::<EngramStatus, _>(agent_memory::EngramStatusHandler::new(engram.clone()))
        .register::<EngramObservations, _>(agent_memory::EngramObservationsHandler::new(
            engram.clone(),
        ))
        .register::<EngramStart, _>(agent_memory::EngramStartHandler::new(engram.clone()))
        .register::<AuditLogEntries, _>(audit::AuditLogQueryHandler::new(audit_trail.clone()))
        .register::<ClearAuditLog, _>(audit::ClearAuditLogHandler::new(audit_trail))
        .register::<GetSettings, _>(settings::GetSettingsHandler::new(app_settings.clone()))
        .register::<UpdateSettings, _>(settings::UpdateSettingsHandler::new(app_settings.clone()))
        .register::<SetLaunchAtLogin, _>(settings::SetLaunchAtLoginHandler::new(
            app_settings.clone(),
            Arc::new(FakeAutostart::default()),
        ))
        // F-39: configuración de git y herramientas externas.
        .register::<GitConfig, _>(settings::GitConfigHandler::new(git_config.clone()))
        .register::<SetGitConfig, _>(settings::SetGitConfigHandler::new(git_config.clone()))
        .register::<UnsetGitConfig, _>(settings::UnsetGitConfigHandler::new(git_config.clone()))
        .register::<ExternalTools, _>(settings::ExternalToolsHandler::new(git_config.clone()))
        .register::<OpenDiffTool, _>(settings::OpenDiffToolHandler::new(git_config.clone()))
        .register::<OpenMergeTool, _>(settings::OpenMergeToolHandler::new(git_config.clone()))
        .register::<WorkspaceRecents, _>(ws::RecentsQueryHandler::new(recents.clone()))
        .register::<WorkspaceSnapshot, _>(ws::SnapshotQueryHandler::new(inspector.clone()))
        .register::<WorkspaceInspect, _>(ws::InspectQueryHandler::new(inspector.clone()))
        .register::<ValidateCloneUrl, _>(ws::ValidateCloneUrlHandler)
        .register::<WorkspaceGroups, _>(ws::GroupsQueryHandler::new(groups.clone()))
        .register::<SaveProjectGroup, _>(ws::SaveProjectGroupHandler::new(
            groups.clone(),
            Arc::new(SeqGroupIds::default()),
        ))
        .register::<DeleteProjectGroup, _>(ws::DeleteProjectGroupHandler::new(groups.clone()))
        .register::<AssignProjectGroup, _>(ws::AssignProjectGroupHandler::new(groups.clone()))
        .register::<ScanWorkspaceFolder, _>(ws::ScanFolderQueryHandler::new(scanner))
        .register::<AddWorkspaceRepositories, _>(ws::AddRepositoriesHandler::new(
            inspector.clone(),
            recents.clone(),
            clock.clone(),
        ))
        .register::<OpenRepository, _>(ws::OpenRepositoryHandler::new(
            inspector,
            recents.clone(),
            clock.clone(),
        ))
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
        .register::<VcHistory, _>(
            vc::HistoryQueryHandler::new(history.clone())
                .with_worktrees(worktrees.clone(), worktree_colors.clone()),
        )
        .register::<VcCommitDetail, _>(vc::CommitDetailQueryHandler::new(history.clone()))
        .register::<VcCommitFileDiff, _>(vc::CommitFileDiffQueryHandler::new(history.clone()))
        .register::<VcFileHistory, _>(vc::FileHistoryQueryHandler::new(file_history.clone()))
        .register::<VcBlame, _>(vc::BlameQueryHandler::new(file_history.clone()))
        .register::<VcStatus, _>(vc::StatusQueryHandler::new(wt.clone()))
        .register::<VcDiff, _>(vc::DiffQueryHandler::new(wt.clone()))
        .register::<VcFileDiff, _>(vc::FileDiffQueryHandler::new(wt.clone()))
        .register::<ApplyDiffSelection, _>(vc::ApplyDiffSelectionHandler::new(wt.clone(), patches))
        .register::<VcRepoSize, _>(vc::RepoSizeQueryHandler::new(maintenance.clone()))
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
            size_history.clone(),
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
        .register::<VcBranches, _>(vc::BranchesQueryHandler::new(branches.clone()))
        .register::<VcAuthors, _>(vc::AuthorsQueryHandler::new(history.clone()))
        .register::<ValidateBranchName, _>(vc::ValidateBranchNameHandler)
        .register::<ValidateCommitMessage, _>(vc::ValidateCommitMessageHandler)
        .register::<Stage, _>(vc::StageHandler::new(wt.clone()))
        .register::<Unstage, _>(vc::UnstageHandler::new(wt.clone()))
        .register::<Discard, _>(vc::DiscardHandler::new(wt.clone()))
        .register::<Commit, _>(vc::JournaledHandler::new(
            vc::CommitHandler::new(wt.clone()),
            refs.clone(),
            journal.clone(),
            clock.clone(),
        ))
        // F-27: ignorar desde Cambios
        .register::<VcIgnorePreview, _>(vc::IgnorePreviewQueryHandler::new(Arc::new(
            FakeIgnore::default(),
        )))
        .register::<IgnorePath, _>(vc::IgnorePathHandler::new(Arc::new(FakeIgnore::default())))
        .register::<VcRulesFile, _>(vc::RulesFileQueryHandler::new(Arc::new(
            FakeIgnore::default(),
        )))
        .register::<SaveRulesFile, _>(vc::SaveRulesFileHandler::new(Arc::new(
            FakeIgnore::default(),
        )))
        .register::<VcRulesPreview, _>(vc::RulesPreviewQueryHandler::new(Arc::new(
            FakeIgnore::default(),
        )))
        .register::<VcTrackedIgnored, _>(vc::TrackedIgnoredQueryHandler::new(Arc::new(
            FakeIgnore::default(),
        )))
        .register::<UntrackPaths, _>(vc::UntrackPathsHandler::new(
            Arc::new(FakeIgnore::default()),
        ))
        // F-26: submódulos y LFS
        .register::<VcSubmodules, _>(vc::SubmodulesQueryHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<UpdateSubmodules, _>(vc::UpdateSubmodulesHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<SyncSubmodules, _>(vc::SyncSubmodulesHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<VcSubmoduleAddPreview, _>(vc::SubmoduleAddPreviewHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<AddSubmodule, _>(vc::AddSubmoduleHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<VcSubmoduleRemovePreview, _>(vc::SubmoduleRemovePreviewHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<RemoveSubmodule, _>(vc::RemoveSubmoduleHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<VcSubmoduleRemotePreview, _>(vc::SubmoduleRemotePreviewHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<UpdateSubmoduleRemote, _>(vc::UpdateSubmoduleRemoteHandler::new(Arc::new(
            FakeSubmodules::default(),
        )))
        .register::<VcLfsStatus, _>(vc::LfsStatusQueryHandler::new(Arc::new(FakeLfs::default())))
        .register::<LfsPull, _>(vc::LfsPullHandler::new(Arc::new(FakeLfs::default())))
        .register::<LfsFetch, _>(vc::LfsFetchHandler::new(Arc::new(FakeLfs::default())))
        .register::<VcLfsFsck, _>(vc::LfsFsckQueryHandler::new(Arc::new(FakeLfs::default())))
        .register::<VcLargeFiles, _>(vc::LargeFilesQueryHandler::new(
            Arc::new(FakeLfs::default()),
        ))
        .register::<VcLfsTrackPreview, _>(vc::LfsTrackPreviewHandler::new(Arc::new(
            FakeLfs::default(),
        )))
        .register::<ConfigureLfs, _>(vc::ConfigureLfsHandler::new(Arc::new(FakeLfs::default())))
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
        .register::<VcCommitSignatures, _>(vc::CommitSignaturesQueryHandler::new(
            signatures.clone(),
            app_settings.clone(),
            signature_cache.clone(),
        ))
        .register::<VcCommitSignature, _>(vc::CommitSignatureQueryHandler::new(
            signatures.clone(),
            app_settings.clone(),
            signature_cache.clone(),
        ))
        .register::<VcTagSignatures, _>(vc::TagSignaturesQueryHandler::new(
            signatures.clone(),
            app_settings.clone(),
            signature_cache,
        ))
        .register::<VcTrustedKeys, _>(vc::TrustedKeysQueryHandler::new(
            signatures,
            app_settings.clone(),
        ))
        // F-30: comparar refs
        .register::<VcCompareRefs, _>(vc::CompareRefsQueryHandler::new(Arc::new(
            FakeCompare::default(),
        )))
        .register::<VcCompareFileDiff, _>(vc::CompareFileDiffQueryHandler::new(Arc::new(
            FakeCompare::default(),
        )))
        // F-35: bisect guiado
        .register::<VcBisectState, _>(vc::BisectStateQueryHandler::new(bisect.clone()))
        .register::<VcBisectCheck, _>(vc::BisectCheckQueryHandler::new(bisect.clone()))
        .register::<StartBisect, _>(vc::StartBisectHandler::new(bisect.clone(), wt.clone()))
        .register::<MarkBisect, _>(vc::MarkBisectHandler::new(bisect.clone()))
        .register::<ResetBisect, _>(vc::ResetBisectHandler::new(bisect))
        // F-36: parches
        .register::<VcPatchExportPreview, _>(vc::PatchExportPreviewQueryHandler::new(Arc::new(
            FakePatches::default(),
        )))
        .register::<VcExportPatches, _>(vc::ExportPatchesHandler::new(Arc::new(
            FakePatches::default(),
        )))
        .register::<VcPreviewPatch, _>(vc::PreviewPatchQueryHandler::new(Arc::new(
            FakePatches::default(),
        )))
        .register::<VcApplyPatch, _>(vc::ApplyPatchHandler::new(Arc::new(FakePatches::default())))
        // F-37: visor de imágenes y binarios
        .register::<VcBlob, _>(vc::BlobQueryHandler::new(
            Arc::new(vc::FakeBlobs::default()),
        ))
        // F-25: reflog, restaurar y deshacer
        .register::<VcReflog, _>(vc::ReflogQueryHandler::new(refs.clone()))
        .register::<RestoreRef, _>(vc::RestoreRefHandler::new(refs.clone(), wt.clone()))
        .register::<VcRefDiff, _>(vc::RefDiffQueryHandler::new(refs.clone()))
        .register::<VcLostCommits, _>(vc::LostCommitsQueryHandler::new(refs.clone()))
        .register::<ExpireReflog, _>(vc::ExpireReflogHandler::new(refs.clone()))
        .register::<VcReflogExpiry, _>(vc::ReflogExpiryQueryHandler::new(refs.clone()))
        .register::<VcRecoverPreview, _>(vc::RecoverPreviewQueryHandler::new(
            Arc::new(FakeCompare::default()),
            wt.clone(),
            branches.clone(),
            clock.clone(),
        ))
        .register::<RecoverState, _>(vc::RecoverStateHandler::new(
            integration.clone(),
            wt.clone(),
            branches.clone(),
        ))
        .register::<VcUndoPreview, _>(vc::UndoPreviewHandler::new(
            refs.clone(),
            wt.clone(),
            journal.clone(),
        ))
        .register::<UndoLastOperation, _>(vc::UndoLastOperationHandler::new(
            refs.clone(),
            wt.clone(),
            branches.clone(),
            journal.clone(),
        ))
        .register::<Stash, _>(vc::StashHandler::new(wt.clone()))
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
        .register::<Checkout, _>(vc::CheckoutHandler::new(branches.clone()))
        .register::<CreateBranch, _>(vc::CreateBranchHandler::new(branches.clone()))
        .register::<DeleteBranch, _>(vc::DeleteBranchHandler::new(branches.clone()))
        .register::<VcWorktrees, _>(vc::WorktreesQueryHandler::new(
            worktrees.clone(),
            wt.clone(),
            worktree_colors.clone(),
        ))
        .register::<VcWorktreeLocation, _>(vc::WorktreeLocationQueryHandler::new(
            app_settings.clone(),
            worktree_locations.clone(),
        ))
        .register::<VcWorktreeSuggestedPath, _>(vc::SuggestedPathQueryHandler::new(
            app_settings.clone(),
            worktree_locations.clone(),
        ))
        .register::<VcValidateWorktreeCreate, _>(vc::ValidateWorktreeCreateHandler::new(
            worktrees.clone(),
            app_settings,
            worktree_locations.clone(),
        ))
        .register::<VcWorktreeDeletePreview, _>(vc::WorktreeDeletePreviewHandler::new(
            worktrees.clone(),
            wt.clone(),
        ))
        .register::<VcWorktreePrunePreview, _>(vc::WorktreePrunePreviewHandler::new(
            worktrees.clone(),
        ))
        .register::<CreateWorktree, _>(vc::CreateWorktreeHandler::new(worktrees.clone()))
        .register::<RemoveWorktree, _>(vc::RemoveWorktreeHandler::new(
            worktrees.clone(),
            Arc::new(FakeWorkingTree::new()),
            branches.clone(),
        ))
        .register::<RemoveAllWorktrees, _>(vc::RemoveAllWorktreesHandler::new(
            worktrees.clone(),
            Arc::new(FakeWorkingTree::new()),
        ))
        .register::<LockWorktree, _>(vc::LockWorktreeHandler::new(worktrees.clone()))
        .register::<UnlockWorktree, _>(vc::UnlockWorktreeHandler::new(worktrees.clone()))
        .register::<SetWorktreeColor, _>(vc::SetWorktreeColorHandler::new(
            worktrees.clone(),
            worktree_colors.clone(),
        ))
        .register::<EnsureWorktreeColors, _>(vc::EnsureWorktreeColorsHandler::new(
            worktrees.clone(),
            worktree_colors,
        ))
        .register::<SetWorktreeRepoBase, _>(vc::SetWorktreeRepoBaseHandler::new(worktree_locations))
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
        .register::<OptimizeRepository, _>(vc::OptimizeRepositoryHandler::new(maintenance))
        .register::<VcMergePreview, _>(vc::MergePreviewHandler::new(integration.clone()))
        .register::<Merge, _>(vc::MergeHandler::new(
            integration.clone(),
            wt.clone(),
            branches.clone(),
        ))
        .register::<VcRebasePreview, _>(vc::RebasePreviewHandler::new(integration.clone()))
        .register::<VcValidateRebasePlan, _>(vc::ValidateRebasePlanHandler)
        .register::<Rebase, _>(vc::RebaseHandler::new(integration.clone(), wt.clone()))
        .register::<CherryPick, _>(vc::CherryPickHandler::new(integration.clone(), wt.clone()))
        .register::<Revert, _>(vc::RevertHandler::new(integration.clone(), wt.clone()))
        .register::<Reset, _>(vc::ResetHandler::new(integration.clone(), wt.clone()))
        .register::<VcResetPreview, _>(vc::ResetPreviewQueryHandler::new(
            Arc::new(FakeCompare::default()),
            history.clone(),
            wt.clone(),
        ))
        .register::<ContinueOperation, _>(vc::ContinueOperationHandler::new(integration.clone()))
        .register::<AbortOperation, _>(vc::AbortOperationHandler::new(integration.clone()))
        .register::<SkipOperation, _>(vc::SkipOperationHandler::new(integration.clone()))
        .register::<VcConflictSession, _>(vc::ConflictSessionQueryHandler::new(
            integration,
            conflicts.clone(),
        ))
        .register::<VcConflictResultDiff, _>(vc::ConflictResultDiffQueryHandler::new(
            conflicts.clone(),
        ))
        .register::<VcConflictFile, _>(vc::ConflictFileQueryHandler::new(conflicts.clone()))
        .register::<SaveConflictResolution, _>(vc::SaveConflictResolutionHandler::new(
            conflicts.clone(),
        ))
        .register::<MarkConflictResolved, _>(vc::MarkConflictResolvedHandler::new(conflicts))
        .register::<InsightsActivity, _>(insights::ActivityQueryHandler::new(
            history,
            clock.clone(),
        ))
        .register::<ListProfiles, _>(identity::ListProfilesHandler::new(
            profiles.clone(),
            git_identity.clone(),
        ))
        .register::<CurrentIdentity, _>(identity::CurrentIdentityHandler::new(
            profiles.clone(),
            git_identity.clone(),
        ))
        .register::<SaveProfile, _>(identity::SaveProfileHandler::new(
            profiles.clone(),
            identity_ids.clone(),
        ))
        .register::<DeleteProfile, _>(identity::DeleteProfileHandler::new(profiles.clone()))
        .register::<SaveRule, _>(identity::SaveRuleHandler::new(profiles.clone()))
        .register::<DeleteRule, _>(identity::DeleteRuleHandler::new(profiles.clone()))
        .register::<ApplyProfile, _>(identity::ApplyProfileHandler::new(
            profiles.clone(),
            git_identity.clone(),
        ))
        .register::<AutoApplyIdentity, _>(identity::AutoApplyIdentityHandler::new(
            profiles.clone(),
            git_identity.clone(),
        ))
        .register::<ImportGlobalIdentity, _>(identity::ImportGlobalIdentityHandler::new(
            profiles.clone(),
            identity_ids.clone(),
            git_identity.clone(),
        ))
        .register::<SetGlobalProfile, _>(identity::SetGlobalProfileHandler::new(
            profiles.clone(),
            git_identity.clone(),
        ))
        .register::<SyncGlobalIdentity, _>(identity::SyncGlobalIdentityHandler::new(
            profiles,
            identity_ids,
            git_identity,
        ))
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
            source.clone(),
        ))
        .register::<ExplainCommit, _>(assistant::ExplainCommitHandler::new(
            ai_store.clone(),
            secrets.clone(),
            registry.clone(),
            source.clone(),
        ))
        .register::<GeneratePullRequest, _>(assistant::GeneratePullRequestHandler::new(
            ai_store.clone(),
            secrets.clone(),
            registry.clone(),
            source.clone(),
        ))
        .register::<Chat, _>(assistant::ChatHandler::new(
            ai_store.clone(),
            secrets.clone(),
            registry.clone(),
            source.clone(),
        ))
        .register::<SuggestConflictResolution, _>(assistant::SuggestConflictResolutionHandler::new(
            assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
            ai_conflicts.clone(),
        ))
        .register::<ResolveAllConflicts, _>(assistant::ResolveAllConflictsHandler::new(
            assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
            ai_conflicts,
        ))
        // F-33: revisión de código
        .register::<ReviewOpen, _>(review::OpenReviewHandler::new(
            review_compare.clone(),
            review_git.clone(),
            review_store.clone(),
        ))
        .register::<MarkReviewFile, _>(review::MarkReviewFileHandler::new(review_store.clone()))
        .register::<SaveReviewDraft, _>(review::SaveReviewDraftHandler::new(
            review_store.clone(),
            Arc::new(SeqDraftIds::default()),
            clock.clone(),
        ))
        .register::<DeleteReviewDraft, _>(review::DeleteReviewDraftHandler::new(
            review_store.clone(),
        ))
        .register::<PublishReview, _>(review::PublishReviewHandler::new(
            review_compare.clone(),
            review_store,
            review_gateway.clone(),
        ))
        .register::<ReviewPrComments, _>(review::ReviewPrCommentsHandler::new(
            review_compare.clone(),
            review_gateway,
        ))
        .register::<ReviewWithAi, _>(review::ReviewWithAiHandler::new(
            assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
            review_compare,
            review_git,
        ))
        // F-38: archivar y notas de commit
        .register::<ArchiveRef, _>(vc::ArchiveRefHandler::new(Arc::new(
            crate::version_control::application::fakes::FakeArchive::default(),
        )))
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
        .register::<ChatContextPreview, _>(assistant::ChatContextPreviewHandler::new(
            source.clone(),
        ))
        .register::<AgentRun, _>(assistant::AgentRunHandler::new(
            assistant::Completion::new(ai_store.clone(), secrets.clone(), registry.clone()),
            Arc::new(FakeFacade::default()),
            source.clone(),
        ))
        .register::<RenderChatPrompt, _>(assistant::RenderChatPromptHandler::new(source.clone()))
        .register::<ChatPrompts, _>(assistant::ChatPromptsQueryHandler::new(
            prompts_store.clone(),
        ))
        .register::<SaveChatPrompt, _>(assistant::SaveChatPromptHandler::new(
            prompts_store.clone(),
            chat_ids.clone(),
        ))
        .register::<DeleteChatPrompt, _>(assistant::DeleteChatPromptHandler::new(prompts_store))
        .register::<ChatHistoryList, _>(assistant::ChatHistoryListHandler::new(
            chat_history.clone(),
        ))
        .register::<ChatHistoryGet, _>(assistant::ChatHistoryGetHandler::new(chat_history.clone()))
        .register::<ChatHistorySave, _>(assistant::SaveChatHistoryHandler::new(
            chat_history.clone(),
            chat_ids,
            clock.clone(),
        ))
        .register::<ChatHistoryDelete, _>(assistant::DeleteChatHistoryHandler::new(chat_history))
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
            forge_api.clone(),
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
            Arc::new(|| 0),
        ))
        .register::<GhStatus, _>(github::StatusQueryHandler::new(github.clone()))
        .register::<GhPullRequests, _>(github::PullRequestsQueryHandler::new(github.clone()))
        .register::<GhPullRequest, _>(github::PullRequestQueryHandler::new(github.clone()))
        .register::<GhCreatePullRequest, _>(github::CreatePullRequestHandler::new(github.clone()))
        .register::<GhCheckoutPullRequest, _>(github::CheckoutPullRequestHandler::new(
            github.clone(),
        ))
        .register::<GhIssues, _>(github::IssuesQueryHandler::new(github.clone()))
        .register::<GhIssue, _>(github::IssueQueryHandler::new(github.clone()))
        .register::<GhCreateIssue, _>(github::CreateIssueHandler::new(github.clone()))
        .register::<GhCreateIssueBranch, _>(github::CreateIssueBranchHandler::new(github.clone()))
        .register::<GhRepositories, _>(github::RepositoriesQueryHandler::new(github.clone()))
        .register::<GhOwners, _>(github::OwnersQueryHandler::new(github.clone()))
        .register::<GhCreateRepository, _>(github::CreateRepositoryHandler::new(github.clone()))
        .register::<GhNotifications, _>(github::NotificationsQueryHandler::new(github.clone()))
        .register::<GhMarkNotificationRead, _>(github::MarkNotificationReadHandler::new(
            github.clone(),
        ))
        .register::<GhMarkAllNotificationsRead, _>(github::MarkAllNotificationsReadHandler::new(
            github,
        ))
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
        .register::<CheckForUpdates, _>(updates::CheckForUpdatesHandler::new(updater.clone()))
        .register::<InstallUpdate, _>(updates::InstallUpdateHandler::new(updater.clone()))
        .register::<RestartApp, _>(updates::RestartAppHandler::new(updater))
}

#[test]
fn todos_los_mensajes_del_nucleo_tienen_handler() {
    // Sistema y shell los resuelve la app (src-tauri), no el núcleo.
    let app_only = [
        SystemEnvironment::TYPE,
        PickDirectory::TYPE,
        OpenExternal::TYPE,
        ShowInFolder::TYPE,
        SaveMarkdown::TYPE,
        OpenAssistantWindow::TYPE,
        NotifySystem::TYPE,
        PickPatchFiles::TYPE,
        OpenBlob::TYPE,
    ];
    let registered = bus().registered();
    assert_eq!(registered.len(), 316 - app_only.len());
    assert!(app_only.iter().all(|t| !registered.contains(t)));
}

#[test]
fn el_bus_despacha_mensajes_json_de_extremo_a_extremo() {
    let bus = bus();
    let ctx = Ctx::default();
    let v = block_on(bus.dispatch(
        ValidateBranchName {
            name: "feature/x".into(),
        },
        &ctx,
    ))
    .unwrap();
    assert!(v.valid);
    let payload = serde_json::json!({ "parentDir": "/p", "name": "app", "initialBranch": "main", "gitignoreTemplate": null, "license": "MIT", "withReadme": true });
    let out =
        block_on(bus.dispatch_json(MessageKind::Command, InitRepository::TYPE, payload, &ctx))
            .unwrap();
    assert_eq!(out, serde_json::json!({ "path": "/p/app" }));
    let recents = block_on(bus.dispatch(WorkspaceRecents, &ctx)).unwrap();
    assert_eq!(recents[0].last_opened_at, "2026-11-29T10:00:00.000Z");
    let e = block_on(bus.dispatch(
        Commit {
            repo: "/r".into(),
            summary: "x".into(),
            body: String::new(),
            amend: false,
            no_verify: false,
        },
        &ctx,
    ))
    .unwrap_err();
    assert_eq!(e.code, "commit.nothing-staged");
}
