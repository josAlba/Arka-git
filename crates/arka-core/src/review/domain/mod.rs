//! F-33: modelo de la revisión de código (lógica pura, sin E/S).

pub mod ai;
pub mod book;
pub mod raw_diff;
pub mod target;
pub mod tracking;

pub use ai::{
    MAX_AI_DIFF_CHARS, annotate_diff, parse_findings, review_system_prompt, review_user_prompt,
    truncate_diff,
};
pub use book::{DraftComment, DraftInput, MAX_COMMENT_LEN, ReviewBook, ReviewRecord};
pub use raw_diff::parse_raw_blobs;
pub use target::{ReviewTarget, safe_path};
pub use tracking::{commented_lines_changed, fix_status, same_commit};
