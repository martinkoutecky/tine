//! Direct page-commit regression tests live inside tine-store. Feature crates
//! can only construct PagePlan and hand it to the host.
use tine_store::Store;
// The moved integration cases share one lock: a cost case takes it
// exclusively, every other case shares it and runs in parallel.
static INTEGRATION_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());
fn integration_lock() -> std::sync::RwLockReadGuard<'static, ()> {
    INTEGRATION_LOCK.read().unwrap_or_else(|e| e.into_inner())
}
fn exclusive_integration_lock() -> std::sync::RwLockWriteGuard<'static, ()> {
    INTEGRATION_LOCK.write().unwrap_or_else(|e| e.into_inner())
}

#[path = "../tests/answer_changes.rs"]
mod answer_changes;
#[path = "../tests/c3s_content_loss.rs"]
mod c3s_content_loss;
#[path = "../tests/change_summary.rs"]
mod change_summary;
#[path = "../tests/cm_active_twins.rs"]
mod cm_active_twins;
#[path = "../tests/cm_preamble_refs.rs"]
mod cm_preamble_refs;
#[path = "../tests/conformance_fixture.rs"]
pub(crate) mod conformance_f3;
#[path = "../tests/f8_vcs_markers.rs"]
mod f8_vcs_markers;
#[path = "../tests/inventory_delta.rs"]
mod inventory_delta;
#[path = "../tests/lifecycle.rs"]
mod lifecycle;
#[path = "../tests/linkable_page_property_refs.rs"]
mod linkable_page_property_refs;
#[path = "../tests/loading_own_save.rs"]
mod loading_own_save;
#[path = "../tests/og_create_unreadable_owner.rs"]
mod og_create_unreadable_owner;
#[path = "../tests/page_lifecycle_summary.rs"]
mod page_lifecycle_summary;
#[path = "../tests/store_read.rs"]
mod store_read;
#[path = "../tests/store_save.rs"]
mod store_save;
#[path = "../tests/transaction.rs"]
mod transaction;
#[path = "../tests/transaction_plan.rs"]
mod transaction_plan;
#[path = "../tests/watch.rs"]
mod watch;

#[path = "../tests/internal_crash_transactions.rs"]
mod i02_crash_gaps;
#[path = "../tests/internal_case_transactions.rs"]
mod og_gh609_case_rename;

#[path = "../tests/alias_edit_cost.rs"]
mod alias_edit_cost;
#[path = "../tests/asset_trash_cost.rs"]
mod asset_trash_cost;
