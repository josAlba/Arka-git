//! F-21: adaptadores del índice de contexto: SQLite por repositorio, worktree y vigía.

pub mod indexer;
pub mod source;
pub mod sqlite;

pub use indexer::MemoryIndexer;
pub use source::MemoryRepoSource;
pub use sqlite::SqliteMemoryStore;
