//! Journal, page, and conflict graph features. Each operation uses the public `tine-store`
//! boundary. Store-backed writes use guarded transactions or the Store's graph creation/publish paths.
//! Callers need no graph path, lock, cache state, or write protocol.

#[cfg(test)]
#[path = "../../test-support/temp_dir.rs"]
mod test_support;

// The export and share writers (build graph, static and live export, quick
// share) are native only: the browser build (wasm32) reads what they wrote.
#[cfg(not(target_arch = "wasm32"))]
mod build_graph;
pub mod config;
pub mod config_problem;
pub mod conflicts;
pub mod graph_change_wire;
pub mod graph_read_wire;
pub mod guide;
pub mod inventory_wire;
pub mod journals;
pub mod live_conflict;
mod macro_budget;
mod output_comments;
pub mod page_read_wire;
pub mod pages;
pub mod print;
#[cfg(not(target_arch = "wasm32"))]
mod publication_options;
#[cfg(not(target_arch = "wasm32"))]
mod publication_snapshot;
mod publication_source;
#[cfg(not(target_arch = "wasm32"))]
pub mod publish;
#[cfg(not(target_arch = "wasm32"))]
pub mod publish_query;
pub mod query_error_wire;
pub mod query_wire;
#[cfg(not(target_arch = "wasm32"))]
pub mod quick_share;
mod render;
mod render_query_cache;
pub mod run_revert;
pub use render::{SheetExport, SheetInput};
pub mod search;
pub mod share_admission;
pub mod templates;

#[cfg(test)]
mod duplicate_day_keeper_tests;

#[cfg(test)]
use test_host::test_host;

#[cfg(test)]
use tine_store as store_crate;
#[cfg(test)]
#[path = "../../tine-store/src/test_host_writer.rs"]
mod test_host_writer;

#[cfg(test)]
#[path = "../../tine-ops/src/test_host.rs"]
mod test_host;
