//! tine-base: the leaf utilities the other Tine crates share (the clock, the
//! civil calendar, the diagnostic line, the EDN reader and writer, the page file format, MIME
//! types, stable hashing, graph path display, the bench event sink and the test cost
//! counters). It holds no graph model.

pub mod bench_events;
pub mod civil;
pub mod clock;
#[cfg(feature = "test-faults")]
pub mod cost_counters;
pub mod diag_line;
pub mod edn;
pub mod format;
pub mod graph_paths;
pub mod hash;
pub mod io_error;
pub mod key_fold;
pub mod latency;
pub mod macro_names;
pub mod media_mime;
pub mod persistent;
pub mod property_key;
pub mod search_fold;
/// Pure policy of the browser module's panic hook (lsdoc-wasm).
pub mod wasm_panic_report;

/// Task-marker words recognized by the block reader, in query vocabulary order.
pub const MARKERS: &[&str] = &[
    "TODO",
    "DOING",
    "DONE",
    "NOW",
    "LATER",
    "WAITING",
    "WAIT",
    "CANCELED",
    "CANCELLED",
    "STARTED",
    "IN-PROGRESS",
];

/// Finished task markers omitted from the open-tasks query and carry-over.
pub const DONE_MARKERS: &[&str] = &["DONE", "CANCELED", "CANCELLED"];
