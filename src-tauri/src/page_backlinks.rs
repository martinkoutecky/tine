//! All pages' backlink-count column: a separate graph-wide count read, kept
//! out of `commands.rs` (an oversized file the size ratchet holds).

use crate::state::GraphContext;
use tine_interface::inventory_wire::{page_backlink_counts_wire, PageBacklinkCounts};

/// Initial count snapshot: owner files by path, reference-only pages by name,
/// and publication revision. Later answers arrive in publication deltas.
#[tine_interface::command]
pub(crate) async fn page_backlink_counts(
    state: GraphContext<'_>,
) -> Result<tine_store::Served<PageBacklinkCounts>, String> {
    crate::commands::off_ui_graph_read(&state, |_, view| Ok(page_backlink_counts_wire(&view))).await
}
