use super::{off_ui_slot_read, Publication};
use crate::state::{slot_for_context, GraphContext, GraphSlot};
use std::sync::Arc;
use tine_interface::graph_read_wire;
use tine_store::Served;

/// Counts of referrers by durable block ID over the whole graph, and the
/// publication they were read at, fetched once per binding for badges and
/// edits that depend on those counts.
#[tauri::command]
pub(crate) async fn block_ref_counts(
    state: GraphContext<'_>,
) -> Result<Served<Arc<std::collections::HashMap<String, usize>>>, String> {
    counts_for_slot(slot_for_context(&state)?).await
}

async fn counts_for_slot(
    slot: Arc<GraphSlot>,
) -> Result<Served<Arc<std::collections::HashMap<String, usize>>>, String> {
    off_ui_slot_read(slot, Publication::Ready, |_, view| {
        Ok(graph_read_wire::block_ref_counts(&view))
    })
    .await
}

#[cfg(test)]
mod tests;
