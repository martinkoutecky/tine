//! One integration executable; module names retain each source suite in test filters.

#[path = "logseq_pdf_edn.rs"]
mod logseq_pdf_edn;

// tine-store owns how a test starts its own binary again; tine-ops has no
// dependency on it, so its one such test compiles the same source.
#[cfg(unix)]
#[path = "../../tine-store/src/test_binary.rs"]
mod test_binary;

#[path = "region_edit_regressions.rs"]
mod region_edit_regressions;
