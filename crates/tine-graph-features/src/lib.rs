//! PDF, asset, journal, page, and conflict graph features. Each operation uses the public `tine-store`
//! boundary; callers supply device source streams, while the asset client
//! validates a selected import name without opening its path. Store-backed
//! writes use guarded transactions or the Store's graph creation/publish paths.
//! Callers need no graph path, lock, cache state, or write protocol.

#[cfg(test)]
#[path = "../../test-support/temp_dir.rs"]
mod test_support;

// The export and share writers (build graph, static and live export, quick
// share) are native only: the browser build (wasm32) reads what they wrote.
pub mod assets;
#[cfg(not(target_arch = "wasm32"))]
mod build_graph;
pub mod config;
pub mod config_problem;
pub mod conflicts;
pub mod custom_css;
pub mod graph_change_wire;
pub mod graph_read_wire;
pub mod graph_verification;
pub mod guide;
pub mod inventory_wire;
pub mod journals;
pub mod live_conflict;
mod macro_budget;
mod output_comments;
pub mod page_read_wire;
pub mod pages;
mod parsed_text;
pub mod pdf;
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
mod retained;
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
mod test_host {
    /// A running page host for `store`, the only writer of page files
    /// (host-only-writer DESIGN §3.6), under its own app data; it derefs to
    /// the host, so `&test_host(&store)` is a writer's `&PageHost`. Drop it
    /// before removing the graph.
    pub(crate) struct TestHost {
        host: tine_store::PageHost,
        _app_data: tempfile::TempDir,
    }

    impl std::ops::Deref for TestHost {
        type Target = tine_store::PageHost;
        fn deref(&self) -> &tine_store::PageHost {
            &self.host
        }
    }

    pub(crate) fn test_host(store: &std::sync::Arc<tine_store::Store>) -> TestHost {
        let app_data = tempfile::tempdir().unwrap();
        let host = tine_store::PageHost::start_for_tests(store, app_data.path()).unwrap();
        TestHost {
            host,
            _app_data: app_data,
        }
    }
}
