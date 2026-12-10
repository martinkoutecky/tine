//! Block-level page diffs and merges, plus the conflict queue's data and marker parser.
//! Works on the supplied page versions or marker text without graph or disk access.

pub mod concord_queue;
pub mod sync_diff;
mod text_merge;
