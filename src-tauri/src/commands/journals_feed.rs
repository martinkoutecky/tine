//! Journals feed bridge: file-backed bodies and virtual referenced days.
use super::*;
use tine_interface::journals::FeedPage;
use tine_interface::page_read_wire::{get_journal_day, PagePathAnswer};

#[tine_interface::command]
pub(crate) async fn journal_day(
    day: i64,
    state: GraphContext<'_>,
) -> Result<PagePathAnswer, String> {
    let day = tine_names::Day::from_ordinal(day).map_err(|error| error.to_string())?;
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        get_journal_day(PageSource::Live(&slot.store), day).map_err(store_error)
    })
    .await
}

/// Feed-only pagination by ordinal day. Viewing virtual days writes no files.
#[tine_interface::command]
pub(crate) async fn journal_feed_page(
    limit: usize,
    before_day: Option<i64>,
    wait_for_references: Option<bool>,
    through_day: Option<i64>,
    state: GraphContext<'_>,
) -> Result<FeedPage<PageWire>, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_interface::page_read_wire::journal_feed_page(
            PageSource::Live(&slot.store),
            limit,
            before_day,
            through_day,
            wait_for_references.unwrap_or(false),
        )
        .map_err(|error| {
            crate::flight::journal_feed_io_failure(error.kind());
            error.to_string()
        })
    })
    .await
    .map_err(|error| error.to_string())?
}
