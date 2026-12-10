use crate::state::GraphSlot;
use std::{path::PathBuf, sync::Arc, time::Instant};
use tine_pagehost::ledger::{ConcordLedger, WithStore, EXIT_DRAIN_BUDGET, LEDGER_DIR};

#[cfg(test)]
use tine_pagehost::ledger::*;

/// Attach a ledger to a freshly bound graph slot and queue its prune. A
/// missing app-data directory leaves the slot without a ledger (2-way diffs).
pub(crate) fn attach(app_data: Option<PathBuf>, slot: &Arc<GraphSlot>) {
    let Some(app_data) = app_data else {
        return;
    };
    let dir = app_data
        .join(LEDGER_DIR)
        .join(crate::backup::root_backup_id(&slot.root_key));
    let slot_ref = Arc::downgrade(slot);
    let with_store: WithStore = Arc::new(move |job| {
        if let Some(slot) = slot_ref.upgrade() {
            job(&slot.store);
        }
    });
    let ledger = ConcordLedger::new(dir, with_store, crate::debug::diag_private);
    ledger.queue_prune();
    let _ = slot.concord_ledger.set(ledger);
}

/// Quitting: give every bound graph's queued ledger updates one shared
/// [`EXIT_DRAIN_BUDGET`].
pub(crate) fn drain_all_for_exit(state: &crate::state::AppState) {
    let deadline = Instant::now() + EXIT_DRAIN_BUDGET;
    let slots = state
        .graphs
        .read()
        .map(|graphs| graphs.entries())
        .unwrap_or_default();
    for (_, slot) in slots {
        if let Some(ledger) = slot.concord_ledger.get() {
            ledger.drain_for_exit(deadline);
        }
    }
}

#[cfg(test)]
#[path = "concord_ledger_tests.rs"]
mod tests;
