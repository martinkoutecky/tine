use super::off_ui_slot_read;
use crate::state::{slot_for_context, GraphContext, GraphSlot};
use std::sync::Arc;
use tine_interface::graph_read_wire::{self, BlockRefCounts};
use tine_store::Purpose;

/// Counts of referrers by durable block ID over the whole graph, and the
/// publication they were read at, fetched once per binding for badges and
/// edits that depend on those counts.
#[tine_interface::command]
pub(crate) async fn block_ref_counts(state: GraphContext<'_>) -> Result<BlockRefCounts, String> {
    counts_for_slot(slot_for_context(&state)?).await
}

async fn counts_for_slot(slot: Arc<GraphSlot>) -> Result<BlockRefCounts, String> {
    off_ui_slot_read(slot, Purpose::Lookup, |_, view| {
        Ok(graph_read_wire::block_ref_counts(&view))
    })
    .await
}

#[cfg(test)]
mod tests;
