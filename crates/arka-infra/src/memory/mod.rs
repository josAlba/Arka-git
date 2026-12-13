//! F-21: adaptadores del índice de contexto: SQLite por repositorio, worktree y vigía.

pub mod blocking;
pub mod commits;
pub mod incremental;
pub mod indexer;
pub mod reviewer;
pub mod source;
pub mod sqlite;

pub use blocking::BlockingMemoryStore;
pub use commits::GitCommitLog;
pub use indexer::MemoryIndexer;
pub use reviewer::CommitReviewWorker;
pub use source::MemoryRepoSource;
pub use sqlite::SqliteMemoryStore;
