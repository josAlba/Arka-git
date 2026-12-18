//! Adaptadores de infraestructura de Arka Git (ADR-0002, ADR-0004, ADR-0008).
//!
//! Implementa los puertos de `arka-core`: git por CLI (sin shell, formatos estables), proveedores de IA
//! por HTTP con streaming SSE, documentos JSON, llavero del sistema, reloj e identificadores.

pub mod ai;
pub mod askpass;
pub mod assistant_context;
pub mod audit;
pub mod binary;
pub mod engram;
pub mod engram_gateway;
pub mod engram_sink;
pub mod env;
pub mod forge;
pub mod git;
pub mod git_history;
pub mod github;
pub mod http;
pub mod mcp;
pub mod memory;
pub mod process;
pub mod ssh;
pub mod ssh_keys;
pub mod store;
pub mod system;
pub mod terminal;
pub mod third_party;

pub use ai::{AnthropicProvider, OpenAiCompatibleProvider};
pub use assistant_context::{ChatRepoTextSource, format_pull_request};
pub use audit::{AuditLog, DEFAULT_AUDIT_CAPACITY, redact};
pub use binary::{locate_program, resolve_program};
pub use engram_gateway::{EngramHttp, EngramMcpBridge};
pub use engram_sink::EngramSink;
pub use env::{EnvironmentProbe, ToolVersions};
pub use git::GitBisect;
pub use git::{
    GitBlobs, GitBranches, GitConfigCli, GitConflict, GitHistoryReader, GitHooks,
    GitIdentityConfig, GitIgnoreFiles, GitIntegration, GitLfs, GitOptions, GitPatches,
    GitRefCompare, GitRefs, GitRemotes, GitRepoTextSource, GitRepositoryFactory,
    GitRepositoryInspector, GitRepositoryMaintenance, GitRepositoryScanner, GitReview, GitRunner,
    GitSignatures, GitSparseCheckout, GitStashes, GitSubmodules, GitTags, GitWorkingTree,
    GitWorktrees, HookRunLog, map_git_error,
};
pub use third_party::{ProcessToolInstaller, SystemToolProbe};
// F-38: archivar y notas de commit.
pub use git::{GitArchive, GitNotes};
// #329: límites por defecto de git.
pub use git::{GitLimit, GitTimeouts};
pub use github::{GhCli, map_gh_error};
pub use process::{ProcessOutput, RunOptions};
pub use ssh::SshCli;
pub use ssh_keys::SshKeysCli;
pub use store::{
    JsonDocumentStore, KEYRING_SERVICE, KeyringSecretStore, SystemClock, UuidIdGenerator,
};
pub use system::SystemVolumesProbe;
pub use terminal::{
    DEFAULT_COLS, DEFAULT_ROWS, PtyOptions, PtySession, SystemTerminalCommand,
    open_system_terminal, resolve_shell, system_terminal_candidates, terminal_title,
};
