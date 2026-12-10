//! Page conflict review and resolution.
//! `sync_diff` and `concord_queue` work on supplied page versions and marker text.
//! `journals` reads the graph, `conflicts` reads and writes it, and `live_conflict`
//! and `run_revert` read graph information to build replacement pages.

pub mod concord_queue;
pub mod conflicts;
pub mod journals;
pub mod live_conflict;
pub mod run_revert;
pub mod sync_diff;
mod text_merge;
