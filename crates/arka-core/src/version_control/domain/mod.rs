//! Dominio de `version_control`: value objects, agregados y servicios puros (docs/sdd/04).

pub mod branch_name;
pub mod commit_hash;
pub mod commit_message;
pub mod compare;
pub mod conflict;
pub mod diff_selection;
pub mod file_history;
pub mod fsck_report;
pub mod graph_layout;
pub mod history_filter;
pub mod hooks;
pub mod ignore;
pub mod integration;
pub mod maintenance_status;
pub mod reflog;
pub mod refs;
pub mod remote;
pub mod repository_health;
pub mod repository_size;
pub mod repository_size_history;
pub mod signature;
pub mod stash;
pub mod submodule;
pub mod tag;
pub mod undo;
pub mod working_tree_status;
pub mod worktree;
pub mod worktree_color;
pub mod worktree_location;

pub use branch_name::BranchName;
pub use commit_hash::CommitHash;
pub use commit_message::{CommitMessage, CommitMessageWarning, ConventionalHeader};
pub use compare::{
    COMPARE_COMMIT_LIMIT, COMPARE_LOG_FORMAT, CompareLog, ComparisonParts, build_comparison,
    compare_state, parse_compare_log, parse_left_right_count, parse_merge_base,
};
pub use conflict::{
    BlockResolution, ConflictBlock, ConflictChoice, ConflictFile, ConflictMarkerKind,
    ConflictSegment,
};
pub use diff_selection::{
    DiffHunk, DiffLine, DiffLineKind, FileDiff, HunkSelection, PatchDirection,
    build_selection_patch, diff_fingerprint, parse_file_diff,
};
pub use file_history::{
    BlameCommit, BlameGroup, BlameLine, BlameReport, FileHistoryEntry, parse_blame_porcelain,
    parse_file_history,
};
pub use fsck_report::{FsckFinding, FsckFindingKind, FsckReport};
pub use graph_layout::{GraphCommitInput, GraphLayout, GraphRowLayout, PALETTE_SIZE, layout_graph};
pub use history_filter::HistoryFilter;
pub use hooks::{
    DEFAULT_TEST_MESSAGE, DISABLED_SUFFIX, HookFile, HookSnapshot, KNOWN_HOOKS,
    SAMPLE_COMMIT_MSG_HOOK, SAMPLE_HOOK, build_hooks, classify_hook_file, detect_manager,
    find_hook_file, parse_git_version, supports_hook_run, takes_message, validate_hook_name,
};
pub use ignore::{IgnoreKind, append_rule, escape_segment, has_rule, ignore_pattern};
pub use integration::{
    MergeStrategy, MergeTreePreview, RebaseAction, RebasePlan, RebaseStep, ResetKind,
};
pub use maintenance_status::{
    MaintenanceStatus, MaintenanceTask, parse_maintenance_tasks, repo_is_registered,
    supports_maintenance,
};
pub use reflog::ReflogEntry;
pub use refs::decorate_refs;
pub use remote::{RemoteEntry, RemoteName, parse_remote_verbose};
pub use repository_health::{StaleRemoteBranch, parse_remote_prune};
pub use repository_size::{RepositorySize, SizeSavings};
pub use repository_size_history::{RepositorySizeHistory, SIZE_HISTORY_RETENTION_DAYS, SizeSample};
pub use signature::{
    SIGNATURE_LOG_FORMAT, Signature, SignatureStatus, parse_allowed_signers, parse_gpg_keys,
    parse_signature_log, parse_verify_output,
};
pub use stash::{StashEntry, parse_stash_list, parse_stash_subject};
pub use submodule::{
    SubmoduleConfig, SubmoduleLine, SubmoduleSnapshot, build_submodules, classify_submodule,
    lfs_patterns, lfs_status,
};
pub use tag::{TagEntry, TagName, parse_tag_list};
pub use undo::{
    JournalEntry, JournalOperation, OperationJournal, RefSnapshot, UndoAction, UndoPlan, WorkState,
    plan_undo,
};
pub use working_tree_status::WorkingTreeStatus;
pub use worktree::{
    Worktree, WorktreePathState, WorktreeSet, ensure_destination, validate_worktree_path,
};
pub use worktree_color::{
    ResolvedColor, WORKTREE_PALETTE_SIZE, WorktreeColors, first_free_color, normalize_color,
};
pub use worktree_location::{
    WorktreeLocations, effective_base, normalize_base, repo_parent, suggest_path_with_base,
    validate_base_dir,
};
