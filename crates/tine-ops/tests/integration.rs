//! One integration executable; module names retain each source suite in test filters.

#[path = "logseq_pdf_edn.rs"]
mod logseq_pdf_edn;

#[cfg(unix)]
use tine_store::test_binary;

#[path = "region_edit_regressions.rs"]
mod region_edit_regressions;

#[path = "../src/test_host.rs"]
mod test_host;
use tine_testhost as test_host_writer;
#[path = "../../test-support/temp_dir.rs"]
mod test_support;
use test_host::test_host;

// Cost probes hold the exclusive lock because their counters are process-wide.
static INTEGRATION_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn integration_lock() -> std::sync::RwLockReadGuard<'static, ()> {
    INTEGRATION_LOCK
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn exclusive_integration_lock() -> std::sync::RwLockWriteGuard<'static, ()> {
    INTEGRATION_LOCK
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

mod asset_limits;

#[path = "../examples/wasm_window_constants.rs"]
mod wasm_window_constants;

#[test]
fn committed_window_constants_match_rust() {
    let _integration_guard = integration_lock();
    wasm_window_constants::assert_window_constants_current();
}

#[path = "c3w_rename_refs.rs"]
mod c3w_rename_refs;

#[path = "rename_faults.rs"]
mod rename_faults;

#[path = "cm_rename_bytes.rs"]
mod cm_rename_bytes;

#[path = "rename_report_identities.rs"]
mod rename_report_identities;

#[path = "rename_would_change.rs"]
mod rename_would_change;

#[path = "blank_org_page.rs"]
mod blank_org_page;

#[path = "cm_merge_rules.rs"]
mod cm_merge_rules;

#[path = "cm_helper_native_crash.rs"]
mod cm_helper_native_crash;

#[path = "cm_helper_preview_cost.rs"]
mod cm_helper_preview_cost;

#[path = "cm_rename_helpers.rs"]
mod cm_rename_helpers;

#[path = "cm_merge_o6.rs"]
mod cm_merge_o6;

#[path = "cm_operation_cost.rs"]
mod cm_operation_cost;

#[path = "cm_alias_merge.rs"]
mod cm_alias_merge;

#[path = "cm_favorites_rename.rs"]
mod cm_favorites_rename;

#[path = "c3w_rename_unreadable.rs"]
mod c3w_rename_unreadable;

#[path = "c3y_alias_separator.rs"]
mod c3y_alias_separator;

#[path = "c3y_long_names.rs"]
mod c3y_long_names;

#[path = "home_rename.rs"]
mod home_rename;

#[path = "host_moves.rs"]
mod host_moves;

#[path = "i04_roundtrip.rs"]
mod i04_roundtrip;

#[path = "og_c5_p2_merge_rename.rs"]
mod og_c5_p2_merge_rename;

mod merge_generated;

#[path = "merge_keeps_aliases.rs"]
mod merge_keeps_aliases;

mod merge_text_trace;

#[path = "operation_claims_keep_rows.rs"]
mod operation_claims_keep_rows;

#[path = "os_handoff.rs"]
mod os_handoff;

#[path = "page_delete_missing.rs"]
mod page_delete_missing;

#[path = "page_op_walks.rs"]
mod page_op_walks;

mod written_create;

#[cfg(unix)]
mod attack_proof;

#[cfg(unix)]
mod made_page_kill;

#[path = "page_rename_identity.rs"]
mod page_rename_identity;

#[path = "page_rename_subfolder.rs"]
mod page_rename_subfolder;

#[path = "page_rename_merge.rs"]
mod page_rename_merge;

#[path = "page_rename_touched.rs"]
mod page_rename_touched;

#[path = "rename_cost.rs"]
mod rename_cost;

#[path = "rename_io.rs"]
mod rename_io;

#[path = "rename_marker_quarantine.rs"]
mod rename_marker_quarantine;

#[path = "rescue_identity.rs"]
mod rescue_identity;

#[path = "retained_over_running_rename.rs"]
mod retained_over_running_rename;

#[path = "org_link_spans_in_tags.rs"]
mod org_link_spans_in_tags;

#[path = "onboarding_search.rs"]
mod onboarding_search;

#[path = "query_guide.rs"]
mod query_guide;

#[path = "read_back_files.rs"]
mod read_back_files;
