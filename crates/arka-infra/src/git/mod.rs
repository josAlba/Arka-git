//! Adaptadores sobre la CLI de git (ADR-0002): ejecutor, parsers y puertos de cada contexto.

pub mod archive;
pub mod bisect;
pub mod blobs;
pub mod compare;
pub mod config_editor;
pub mod conflict;
pub mod credential_hosts;
pub mod hooks;
pub mod identity;
pub mod ignore;
pub mod integration;
pub mod maintenance;
pub mod notes;
pub mod parsers;
pub mod patches;
pub mod refs;
pub mod review;
pub mod runner;
pub mod scanner;
pub mod signatures;
pub mod sparse;
pub mod submodules;
pub mod templates;
pub mod version_control;
pub mod workspace;
pub mod worktrees;

pub use archive::GitArchive;
pub use bisect::GitBisect;
pub use blobs::GitBlobs;
pub use compare::GitRefCompare;
pub use config_editor::GitConfigCli;
pub use conflict::GitConflict;
pub use hooks::{GitHooks, HookRunLog};
pub use identity::GitIdentityConfig;
pub use ignore::GitIgnoreFiles;
pub use integration::GitIntegration;
pub use maintenance::GitRepositoryMaintenance;
pub use notes::GitNotes;
pub use patches::GitPatches;
pub use refs::GitRefs;
pub use review::GitReview;
pub use runner::{
    CommandAudit, CommandRecord, GitLimit, GitOptions, GitRunner, GitTimeouts, map_git_error,
};
pub use scanner::GitRepositoryScanner;
pub use signatures::GitSignatures;
pub use sparse::GitSparseCheckout;
pub use submodules::{GitLfs, GitSubmodules};
pub use version_control::{
    GitBranches, GitHistoryReader, GitRemotes, GitRepoTextSource, GitStashes, GitTags,
    GitWorkingTree, safe_ref,
};
pub use workspace::{GitRepositoryFactory, GitRepositoryInspector};
pub use worktrees::GitWorktrees;
