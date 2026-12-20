//! Direct page-commit regression tests live inside tine-store. Feature crates
//! can only construct PagePlan and hand it to the host.
pub(crate) use crate::{exclusive_integration_lock, integration_lock};
use tine_store::Store;

#[path = "answer_changes.rs"]
mod answer_changes;
#[path = "c3s_content_loss.rs"]
mod c3s_content_loss;
#[path = "change_summary.rs"]
mod change_summary;
#[path = "cm_active_twins.rs"]
mod cm_active_twins;
#[path = "cm_preamble_refs.rs"]
mod cm_preamble_refs;
#[path = "conformance_fixture.rs"]
pub(crate) mod conformance_f3;
#[path = "f8_vcs_markers.rs"]
mod f8_vcs_markers;
#[path = "inventory_delta.rs"]
mod inventory_delta;
#[path = "lifecycle.rs"]
mod lifecycle;
#[path = "linkable_page_property_refs.rs"]
mod linkable_page_property_refs;
#[path = "loading_own_save.rs"]
mod loading_own_save;
#[path = "og_create_unreadable_owner.rs"]
mod og_create_unreadable_owner;
#[path = "page_lifecycle_summary.rs"]
mod page_lifecycle_summary;
#[path = "store_read.rs"]
mod store_read;
#[path = "store_save.rs"]
mod store_save;
#[path = "transaction.rs"]
mod transaction;
#[path = "transaction_plan.rs"]
mod transaction_plan;
#[path = "watch.rs"]
mod watch;

#[path = "internal_crash_transactions.rs"]
mod i02_crash_gaps;
#[path = "internal_case_transactions.rs"]
mod og_gh609_case_rename;

#[path = "alias_edit_cost.rs"]
mod alias_edit_cost;
#[path = "asset_trash_cost.rs"]
mod asset_trash_cost;
