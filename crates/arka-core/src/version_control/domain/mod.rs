//! Dominio de `version_control`: value objects, agregados y servicios puros (docs/sdd/04).

pub mod archive;
pub mod bisect;
pub mod blob;
pub mod branch_delete;
pub mod branch_name;
pub mod commit_hash;
pub mod commit_message;
pub mod compare;
pub mod conflict;
pub mod conflict_session;
pub mod diff_selection;
pub mod file_history;
pub mod fsck_report;
pub mod graph_layout;
pub mod history_filter;
pub mod hooks;
pub mod ignore;
pub mod integration;
pub mod maintenance_status;
pub mod notes;
pub mod patches;
pub mod recover;
pub mod reflog;
pub mod refs;
pub mod remote;
pub mod repository_health;
pub mod repository_size;
pub mod repository_size_history;
pub mod signature;
pub mod sparse;
pub mod stash;
pub mod submodule;
pub mod tag;
pub mod undo;
pub mod working_tree_status;
pub mod worktree;
pub mod worktree_color;
pub mod worktree_location;

pub use archive::{
    ARCHIVE_MAX_EXCLUDES, ArchivePlan, archive_args, archive_command_preview, archive_extension,
    normalize_archive_prefix, normalize_exclude, plan_archive, suggest_archive_name,
    validate_archive_file_name, validate_archive_ref, with_archive_extension,
};
pub use bisect::{
    BISECT_LOG_FORMAT, BISECT_PENDING_LIMIT, BisectLog, BisectParts, build_bisect_state,
    estimate_steps, parse_bisect_commits, parse_bisect_log,
};
pub use branch_delete::{
    BranchDeletePlanEntry, BranchDeleteSkip, BranchDeleteState, branch_delete_skip,
    dedupe_branch_names, plan_branch_delete,
};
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
pub use conflict_session::{
    OperationStep, branch_from_head_name, can_skip, merge_source_from_message, sides_swapped,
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
pub use ignore::{
    IgnoreKind, IgnoreMatch, RULES_PREVIEW_MAX_MATCHES, RULES_PREVIEW_MAX_PATTERNS, RulePattern,
    RulesFileKind, TRACKED_IGNORED_MAX, append_rule, escape_segment, folder_rule, has_rule,
    ignore_pattern, rule_patterns, rules_dir, scoped_exclude, validate_rules_file,
};
pub use integration::{
    MergeStrategy, MergeTreePreview, RebaseAction, RebasePlan, RebaseStep, ResetKind,
};
pub use maintenance_status::{
    MaintenanceStatus, MaintenanceTask, parse_maintenance_tasks, repo_is_registered,
    supports_maintenance,
};
pub use notes::{
    NOTE_MAX_BYTES, NOTES_LIST_LIMIT, NOTES_LOG_FORMAT, NOTES_PUSH_REFSPEC, NOTES_REF,
    parse_note_show, parse_notes_list, parse_notes_log, validate_note_text,
};
pub use patches::{
    PATCH_EXPORT_LIMIT, PATCH_LOG_FORMAT, PATCH_MAX_BYTES, ParsedPatch, decode_header,
    parse_apply_check, parse_diff_files, parse_export_log, parse_patch, patch_file_name,
    patch_range_args, read_patch, subject_slug, validate_out_dir, validate_patch_path,
};
pub use recover::{
    RECOVER_COMMITS_LIMIT, RECOVER_FILES_LIMIT, RecoverParts, ResetParts, build_recover_preview,
    build_reset_preview, parse_expiry_days, reflog_expiry, suggest_backup_branch,
    uncommitted_paths,
};
pub use reflog::{
    REF_DIFF_MAX_BYTES, ReflogEntry, UnreachableCommit, check_expire_confirmation, lost_commits,
    reflog_expire_arg, repo_folder_name, truncate_patch,
};
pub use refs::decorate_refs;
pub use remote::{RemoteEntry, RemoteName, parse_remote_verbose};
pub use repository_health::{StaleRemoteBranch, parse_remote_prune};
pub use repository_size::{RepositorySize, SizeSavings};
pub use repository_size_history::{RepositorySizeHistory, SIZE_HISTORY_RETENTION_DAYS, SizeSample};
pub use signature::{
    SIGNATURE_LOG_FORMAT, Signature, SignatureStatus, parse_allowed_signers, parse_gpg_keys,
    parse_signature_log, parse_verify_output,
};
pub use sparse::{
    SPARSE_AT_RISK_LIMIT, SparseState, build_sparse_dto, check_sparse_confirmation, checkout_mode,
    cone_covers, current_dirs, ensure_cone, parse_partial_filter, parse_sparse_list,
    parse_status_z_paths, plan_sparse_change, validate_cone_dir, validate_cone_dirs,
};
pub use stash::{StashEntry, parse_stash_list, parse_stash_subject};
pub use submodule::{
    LARGE_FILE_DEFAULT_MB, LARGE_FILES_LIMIT, RepoFileSize, SUBMODULE_RANGE_LIMIT, SubmoduleConfig,
    SubmoduleLine, SubmoduleRemovalStep, SubmoduleSnapshot, SubmoduleTracking, build_submodules,
    check_submodule_confirmation, classify_submodule, large_file_report, lfs_breakdown,
    lfs_category, lfs_pattern_matches, lfs_patterns, lfs_status, nesting_depth, plan_lfs_configure,
    plan_submodule_removal, removal_command, submodule_add_command, submodule_upstream,
    suggest_lfs_pattern, validate_lfs_include, validate_lfs_pattern, validate_submodule_branch,
    validate_submodule_path, validate_submodule_url,
};
pub use tag::{TagEntry, TagName, parse_tag_list};
pub use undo::{
    BranchTip, JournalEntry, JournalOperation, OperationJournal, RefSnapshot, UndoAction, UndoPlan,
    WorkState, plan_undo,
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
