//! One integration executable; module names retain each source suite in test filters.

#[path = "../../test-support/temp_dir.rs"]
mod test_support;

// Store cost probes are process-global: the cost counters and the process's
// thread, file-descriptor and allocation totals. A case that reads them takes
// `exclusive_integration_lock`, so no other case's graph activity runs beside
// its measurement. Every other case takes the shared `integration_lock` and
// runs in parallel with the rest (scripts/test-rust-integration-layout.mjs
// checks that every case takes one).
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

/// `store`'s static site as `tine publish` writes it (`publish_static`, rendered
/// from the private build graph): the folder it landed in and its page count.
/// Each call writes a fresh folder outside the graph.
fn published_site(store: &tine_store::Store) -> std::io::Result<(String, usize)> {
    let parent = tempfile::Builder::new()
        .prefix("tine-published-site-")
        .tempdir()?
        .keep();
    let receipt = tine_render::publish_query::publish_static(
        store,
        &parent,
        "site",
        store.config().all_pages_public,
        true,
        None,
    )?;
    Ok((receipt.path, receipt.pages))
}

#[path = "cm_keys_publish.rs"]
mod cm_keys_publish;

#[path = "comment_surfaces.rs"]
mod comment_surfaces;

#[path = "export_limit.rs"]
mod export_limit;
#[cfg(target_os = "linux")]
#[path = "export_memory.rs"]
mod export_memory;

#[path = "export_written_links.rs"]
mod export_written_links;

#[path = "i22_macro_fanout.rs"]
mod i22_macro_fanout;

#[path = "legacy_publish.rs"]
mod legacy_publish;

#[path = "live_home.rs"]
mod live_home;

#[path = "og_r_print_cost.rs"]
mod og_r_print_cost;

#[path = "og_r_render.rs"]
mod og_r_render;

#[path = "og_r_render_facets.rs"]
mod og_r_render_facets;

#[path = "print_publish.rs"]
mod print_publish;

#[path = "publication_sources.rs"]
mod publication_sources;

#[path = "publish_selection.rs"]
mod publish_selection;

#[path = "query_owner_context.rs"]
mod query_owner_context;

#[path = "query_publication.rs"]
mod query_publication;

#[path = "quick_share.rs"]
mod quick_share;

#[path = "selection_view.rs"]
mod selection_view;

#[path = "share_cost.rs"]
mod share_cost;

#[path = "share_selector.rs"]
mod share_selector;

#[path = "sheets_export.rs"]
mod sheets_export;

#[path = "sheets_export_chrome.rs"]
mod sheets_export_chrome;

#[path = "live_export_cost.rs"]
mod live_export_cost;
