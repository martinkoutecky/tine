use crate::capture_asset::{import_asset_blocking, save_asset_blocking};
#[cfg(desktop)]
use crate::debug::diag_private;
#[cfg(desktop)]
use crate::platform::{open_page_source, opener_command, reveal_page_source, spawn_reaped};
use crate::state::{
    capture_quick_switch_slot, slot_for_bound_window, slot_for_context, AppState, GraphContext,
    GraphSlot,
};
use serde::Serialize;
use std::sync::Arc;
use tauri::{State, WebviewWindow};
use tine_index::model::{AssetInfo, BacklinkFilterContext, BacklinkFilterTarget, RefGroup};
use tine_interface::graph_read_wire::{self, AutocompleteFacetScope};
use tine_interface::inventory_wire::{
    alias_group_wire, capture_quick_switch as capture_completion, completion_entries, page_address,
    page_inventory_wire, page_modified_wire, resolve_name, AliasGroupWire, CompletionPageEntry,
    PageInventoryWire, PageModifiedWire, ResolvedWire,
};
use tine_names::{PageId, PageKind};
use tine_ops::assets::{MAX_PHOTO_BYTES, MAX_RECORDING_BYTES};
use tine_ops::journals::{self, JournalFilenameMigration};
use tine_store::io_error::IncompleteTransaction as IncompleteTx;
use tine_store::search as graph_search;
use tine_store::{Purpose, Served, StoreError, WholeGraph};
pub(crate) mod block_reference_counts;
#[cfg(test)]
mod browser_core_fixture_tests;
pub(crate) mod device_reads;
pub(crate) mod discovery;
#[cfg(test)]
mod index_unit_tests;
pub(crate) mod templates;

pub(crate) fn feature_asset_error(error: std::io::Error, slot: &GraphSlot) -> String {
    tine_ops::assets::error_for_user(&slot.store, error)
}
fn feature_pdf_error(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::WouldBlock {
        "conflict".to_string()
    } else {
        error.to_string()
    }
}

use tine_interface::page_read_wire::{PagePathAnswer, PageSource, PageWire};
fn store_error(error: StoreError) -> String {
    match error {
        StoreError::NotFound(_) => std::io::ErrorKind::NotFound.to_string(),
        StoreError::InvalidTarget(_) | StoreError::PageSource(_) | StoreError::StreamSymlink(_) => {
            "invalid page path".into()
        }
        StoreError::Undecodable => "the file is not UTF-8 text".into(),
        StoreError::Unparseable(reason) => reason,
        StoreError::TooLarge { .. } => "asset-too-large".into(),
        StoreError::Io(error) => error.to_string(),
        StoreError::Closed => "store closed".into(),
    }
}

fn asset_error(error: StoreError) -> String {
    match error {
        StoreError::NotFound(_) => std::io::Error::from_raw_os_error(2).to_string(),
        StoreError::InvalidTarget(_) | StoreError::PageSource(_) | StoreError::StreamSymlink(_) => {
            "invalid asset".into()
        }
        StoreError::TooLarge { .. } => "asset-too-large".into(),
        other => store_error(other),
    }
}

pub(crate) fn sync_conflict_error(error: std::io::Error) -> String {
    if error.get_ref().is_some_and(|e| e.is::<IncompleteTx>()) {
        return error.to_string();
    }
    if error.kind() == std::io::ErrorKind::AlreadyExists {
        "conflict".into()
    } else {
        format!("io:{:?}", error.kind())
    }
}

pub(crate) fn feature_asset_access_error(error: tine_ops::assets::AssetAccessError) -> String {
    match error {
        tine_ops::assets::AssetAccessError::BadName => "bad asset name".into(),
        tine_ops::assets::AssetAccessError::StreamSymlink => {
            "asset symlinks cannot be streamed".into()
        }
        tine_ops::assets::AssetAccessError::Store(error) => asset_error(error),
    }
}

fn asset_handoff_target(slot: &GraphSlot, name: &str) -> Result<std::path::PathBuf, String> {
    tine_ops::assets::path_for_os_handoff(&slot.store, name).map_err(feature_asset_access_error)
}

fn feature_page_read_error(error: tine_ops::pages::PageReadError) -> String {
    match error {
        tine_ops::pages::PageReadError::Load(error) => error.to_string(),
        tine_ops::pages::PageReadError::Source(reason) => reason,
        tine_ops::pages::PageReadError::Store(error) => store_error(error),
    }
}

#[cfg(test)]
mod device_read_tests {
    use super::*;

    #[test]
    fn read_text_file_refuses_bound_graph_csv() {
        let temp = tempfile::tempdir().unwrap();
        let graph = temp.path().join("graph");
        std::fs::create_dir_all(graph.join("pages")).unwrap();
        let csv = graph.join("private.csv");
        std::fs::write(&csv, "secret").unwrap();
        let state = test_bound_state(&graph);
        assert!(read_text_file_from_path(&csv, &state).is_err());
        assert!(read_text_file_from_path(&graph.join("pages/../private.csv"), &state).is_err());
        #[cfg(unix)]
        {
            let alias = temp.path().join("alias.csv");
            std::os::unix::fs::symlink(&csv, &alias).unwrap();
            assert!(read_text_file_from_path(&alias, &state).is_err());
        }
    }

    #[test]
    fn read_local_image_admits_only_image_extensions() {
        for name in ["photo.png", "icon.ICO", "animation.apng"] {
            assert_eq!(
                device_reads::image_path(name).unwrap(),
                std::path::Path::new(name)
            );
        }
        for name in [
            "photo.png.pdf",
            "music.mp3",
            "unknown.xyz",
            "extensionless",
            "C:docs/photo.png",
            "c:photo.png",
            "/C:docs/photo.png",
            "C%3Adocs/photo.png",
            "a/../C:docs/photo.png",
        ] {
            assert!(device_reads::image_path(name).is_err(), "{name}");
        }
        assert!(device_reads::image_path("C:/docs/photo.png").is_ok());
    }

    #[test]
    fn read_local_image_requires_a_bound_root_check_before_metadata() {
        let image = include_str!("commands/device_reads.rs");
        assert!(image.contains("refuse_bound_graph_path"));
    }

    pub(super) fn test_bound_state(root: &std::path::Path) -> AppState {
        let (store, _, _) =
            tine_store::Store::open(root, tine_store::OpenOptions::default()).unwrap();
        let mut graphs = crate::state::GraphRegistry::default();
        graphs
            .bind(
                "main".into(),
                Arc::new(GraphSlot::new(store, root.to_path_buf())),
            )
            .unwrap();
        AppState {
            graphs: std::sync::RwLock::new(graphs),
            graph_load: std::sync::Mutex::new(()),
            last_focused: std::sync::Mutex::new(None),
            capture_graph: std::sync::Mutex::new(Default::default()),
            #[cfg(desktop)]
            next_window: std::sync::atomic::AtomicU64::new(1),
        }
    }

    #[test]
    fn read_local_image_refuses_bound_graph_through_alias_and_parent() {
        let temp = tempfile::tempdir().unwrap();
        let graph = temp.path().join("graph");
        std::fs::create_dir_all(graph.join("pages")).unwrap();
        let image = graph.join("pages/private.png");
        std::fs::write(&image, b"private").unwrap();
        let state = test_bound_state(&graph);
        assert!(
            refuse_bound_graph_path(&graph.join("pages/../pages/private.png"), &state).is_err()
        );
        #[cfg(unix)]
        {
            let alias = temp.path().join("alias.png");
            std::os::unix::fs::symlink(&image, &alias).unwrap();
            assert!(refuse_bound_graph_path(&alias, &state).is_err());
        }
    }
}

fn refuse_bound_graph_path(
    path: &std::path::Path,
    state: &AppState,
) -> Result<std::path::PathBuf, String> {
    let resolved = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    if state
        .graphs
        .read()
        .unwrap()
        .entries()
        .iter()
        .any(|(_, slot)| resolved.starts_with(&slot.root_key))
    {
        return Err("device read of a bound graph file is forbidden; use tine-store".into());
    }
    Ok(resolved)
}

pub(crate) mod query_error_wire;
use query_error_wire::reference_error;
use tine_interface::query_error_wire::query_error;

#[tine_interface::command]
pub(crate) fn load_workspaces(
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<String, String> {
    crate::settings::load_workspaces(app, state)
}

#[tine_interface::command]
pub(crate) async fn save_workspaces(
    data: String,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<crate::settings::WorkspaceSaveOutcome, String> {
    crate::settings::save_workspaces(data, app, state).await
}

#[cfg(test)]
mod result_bridge_budget_tests {
    use super::query_error;
    use tine_store::{Budget, QueryError};

    #[test]
    fn moved_read_errors_keep_the_existing_wire_text() {
        assert_eq!(
            query_error(QueryError::RequestTooLarge {
                what: Budget::BacklinkFilterRoots,
                count: 20_001,
                limit: 20_000,
            }),
            "too many backlink filter roots: 20001 (limit: 20000)"
        );
        assert_eq!(
            query_error(QueryError::ExportRequestTooLarge {
                macros: 1_025,
                bytes: 12,
                macro_limit: 1_024,
                byte_limit: 65_536,
                processing_cap: 64,
            }),
            "query-export-request-too-large: 1025 macros / 12 bytes (request limits: 1024 macros / 65536 bytes; processing cap: 64 macros)"
        );
        assert_eq!(
            query_error(QueryError::ResultTooLarge {
                what: Budget::BridgeMatchingBlocks,
                count: 5,
                limit: 20_000,
                bytes: Some(33_554_433),
                byte_limit: 33_554_432,
            }),
            "result-too-large: 5 matching blocks (~33554433 bytes); narrow the query or add (sample N) (limits: 20000 blocks / 33554432 bytes)"
        );
        assert_eq!(
            query_error(QueryError::bridge_search_hits(20_001, 10).unwrap()),
            "result-too-large: 20001 search hits (~10 bytes); narrow the search (limits: 20000 hits / 33554432 bytes)"
        );
    }
}
mod asset_ingress;
pub(crate) mod asset_ranges;
pub(crate) use asset_ingress::decode_asset_b64;
/// The whole name inventory: physical pages and journals, aliases, and names
/// that are only referenced. A thin adapter over `WholeGraph::inventory`; the
/// frontend caches it in `pageIndex.ts` and keeps no other name map.
///
/// Graph-wide off-thread; unreadable files are listed, never fail the inventory.
#[tine_interface::command]
pub(crate) async fn page_inventory(
    state: GraphContext<'_>,
) -> Result<Served<PageInventoryWire>, String> {
    off_ui_graph_read(&state, |_, view| Ok(page_inventory_wire(&view))).await
}

/// Last-modified time of every page file, for the All pages view's Updated
/// column: a one-shot read of times the store already holds (no stat, no
/// persisted record). Graph-wide off-thread.
#[tine_interface::command]
pub(crate) async fn page_modified(state: GraphContext<'_>) -> Result<PageModifiedWire, String> {
    off_ui_graph_read(&state, |_, view| Ok(page_modified_wire(&view))).await
}

pub(crate) mod journals_feed;
mod rename;
pub(crate) mod written_create;
pub(crate) use rename::*;
#[tine_interface::command]
pub(crate) async fn get_page(
    name: String,
    kind: Option<PageKind>,
    state: GraphContext<'_>,
) -> Result<Option<PageWire>, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_interface::page_read_wire::get_page(PageSource::Live(&slot.store), &name, kind)
            .map_err(store_error)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The page header's alias group of `name` (D-20261019-AL1/AL2): its other
/// names with no file of their own and the other names a file claims.
/// O(component log P); waits for the initial load on the blocking pool.
#[tine_interface::command]
pub(crate) async fn page_alias_group(
    name: String,
    state: GraphContext<'_>,
) -> Result<AliasGroupWire, String> {
    off_ui_graph_read(&state, move |_, view| Ok(alias_group_wire(&view, &name))).await
}

/// Waits for the initial load, so it runs on the blocking pool.
#[tine_interface::command]
pub(crate) async fn resolve_page<R: tauri::Runtime>(
    name: String,
    kind: PageKind,
    state: GraphContext<'_, R>,
) -> Result<ResolvedWire, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let journal = kind == PageKind::Journal;
        match slot
            .store
            .absent_day_before_view(&page_address(&name, journal))
        {
            Some(id) => Ok(ResolvedWire::Absent { id: id.to_string() }),
            None => {
                graph_view(&slot, Purpose::Show).map(|view| resolve_name(&view, &name, journal))
            }
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod wire_family_tests {
    use super::*;

    #[test]
    fn failure_families_are_distinct() {
        const RULE: &str = "I-9: failure families stay fixed while recovery locations remain explicit; exemplar commands::sync_conflict_error";
        assert_eq!(
            asset_error(StoreError::TooLarge { limit: 12, len: 13 }),
            "asset-too-large",
            "{RULE}"
        );
        assert_eq!(
            read_asset_error(tine_ops::assets::AssetAccessError::Store(
                StoreError::NotFound(tine_store::PageReadSource::Disk)
            )),
            "not-found",
            "{RULE}"
        );
        assert_eq!(
            read_asset_error(tine_ops::assets::AssetAccessError::Store(
                StoreError::TooLarge { limit: 12, len: 13 }
            )),
            "asset-too-large",
            "L-1: a capped read keeps the UI's existing refusal token"
        );
        assert_eq!(
            sync_conflict_error(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "secret"
            )),
            "conflict",
            "{RULE}"
        );
        assert_eq!(
            sync_conflict_error(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "/secret/path"
            )),
            "io:PermissionDenied",
            "{RULE}"
        );
    }
    #[test]
    fn fail_read_concord_adapter_keeps_recovery_evidence() {
        let token = sync_conflict_error(std::io::Error::other(IncompleteTx::Rollback(
            "recovery: logseq/.tine-trash/a.md".into(),
        )));
        assert!(
            token.contains("rollback-incomplete"),
            "I-2/I-9: an adapter must retain incomplete transaction evidence"
        );
        assert!(token.contains("logseq/.tine-trash/a.md"));
    }
}

#[tine_interface::command]
pub(crate) fn guide_pages() -> Vec<tine_ops::guide::GuidePage> {
    tine_ops::guide::bundled_guide_pages()
}

#[tine_interface::command]
pub(crate) async fn copy_guide_into_graph(
    title: String,
    state: GraphContext<'_>,
) -> Result<tine_ops::guide::GuideCopyResult, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_ops::guide::copy_guide_into_graph(&slot.store, slot.host_slot()?.running()?, &title)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tine_interface::command]
pub(crate) async fn get_backlinks(
    name: String,
    state: GraphContext<'_>,
) -> Result<Served<Arc<Vec<RefGroup>>>, String> {
    off_ui_graph_read(&state, move |_, view| {
        graph_read_wire::backlinks(&view, &name).map_err(reference_error)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn get_backlink_filter_context(
    name: String,
    targets: Vec<BacklinkFilterTarget>,
    state: GraphContext<'_>,
) -> Result<BacklinkFilterContext, String> {
    off_ui_graph_read(&state, move |_, view| {
        graph_read_wire::backlink_filter_context(&view, &name, &targets)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn register_unlinked_reference(
    subscription: String,
    target: Option<String>,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || register_unlinked(&slot, subscription, target)).await
}

fn register_unlinked(slot: &GraphSlot, id: String, target: Option<String>) -> Result<(), String> {
    let request = target.map(|name| tine_store::QuerySubscription::Unlinked { name });
    slot.store
        .register_reader_while_live(id, request, &slot.background_cancelled)
        .map(|_| ())
        .map_err(|error| format!("reader subscription failed: {error:?}"))
}

#[tine_interface::command]
pub(crate) async fn get_unlinked_refs(
    name: String,
    state: GraphContext<'_>,
) -> Result<Served<Arc<Vec<RefGroup>>>, String> {
    off_ui_graph_read(&state, move |_, view| {
        graph_read_wire::unlinked_refs(&view, &name).map_err(reference_error)
    })
    .await
}

/// The blocks that reference block `uuid`, grouped by page (the badge's referrers
/// panel). Lazy: called only when a badge is clicked open.
#[tine_interface::command]
pub(crate) async fn block_referrers(
    uuid: String,
    state: GraphContext<'_>,
) -> Result<Served<Arc<Vec<RefGroup>>>, String> {
    off_ui_graph_read(&state, move |_, view| {
        graph_read_wire::block_referrers(&view, &uuid)
    })
    .await
}

#[cfg(test)]
mod graph_wide_command_boundary_tests {
    /// Production text: `#[cfg(test)]` items and modules removed.
    fn production(source: &str) -> String {
        let mut out = String::new();
        let mut rest = source;
        while let Some(at) = rest.find("#[cfg(test)]") {
            out.push_str(&rest[..at]);
            let item = &rest[at..];
            let open = item.find(['\u{7b}', ';']).unwrap();
            let end = if item.as_bytes()[open] == b';' {
                open + 1
            } else {
                let mut depth = 0;
                item[open..]
                    .char_indices()
                    .find_map(|(offset, c)| {
                        depth += match c {
                            '\u{7b}' => 1,
                            '\u{7d}' => -1,
                            _ => 0,
                        };
                        (depth == 0).then_some(open + offset + 1)
                    })
                    .unwrap()
            };
            rest = &item[end..];
        }
        out + rest
    }

    #[test]
    fn window_commands_take_their_graph_view_only_in_graph_view() {
        for source in [
            include_str!("commands.rs"),
            include_str!("commands/block_reference_counts.rs"),
            include_str!("commands/query_ir.rs"),
        ] {
            let source = production(source);
            let door = source
                .find("pub(crate) fn graph_view(")
                .map(|start| start..start + source[start..].find("\n\u{7d}\n").unwrap());
            let reads = source.match_indices(".whole_graph");
            for (at, _) in reads.chain(source.match_indices(".view(")) {
                assert!(
                    door.as_ref().is_some_and(|door| door.contains(&at)),
                    "a window command takes its graph view through graph_view: {}",
                    &source[at.saturating_sub(200)..at]
                );
            }
        }
        assert_eq!(
            production(include_str!("commands.rs"))
                .matches(".view(")
                .count(),
            1,
            "graph_view takes the caller's purpose"
        );
    }

    #[test]
    fn expensive_reference_and_rename_commands_cross_the_blocking_pool() {
        let source = [
            include_str!("commands.rs"),
            include_str!("commands/rename.rs"),
            include_str!("commands/file_merge.rs"),
        ]
        .concat();
        for name in [
            "get_backlinks",
            "get_unlinked_refs",
            "rename_offer",
            "rename_page<R: tauri::Runtime>",
            "merge_pages",
            "merge_duplicate_journal_day",
            "rename_file_to_page",
        ] {
            let signature = format!("pub(crate) async fn {name}(");
            let start = source.find(&signature).expect("command stays async");
            let tail = &source[start..];
            let open = tail.find('\u{7b}').expect("command body starts");
            let mut depth = 0usize;
            let end = tail.as_bytes()[open..]
                .iter()
                .enumerate()
                .find_map(|(offset, byte)| {
                    if *byte == b'\x7b' {
                        depth += 1;
                    } else if *byte == b'\x7d' {
                        depth -= 1;
                        if depth == 0 {
                            return Some(open + offset + 1);
                        }
                    }
                    None
                })
                .expect("command body closes");
            assert!(
                tail[..end].contains("tauri::async_runtime::spawn_blocking")
                    || tail[..end].contains("off_ui_graph_read("),
                "{name} must not run graph-wide work on the command/UI thread"
            );
        }
    }
}

/// Reveal an exported site using the shared desktop file-manager helper.
#[tine_interface::command]
pub(crate) async fn reveal_export(path: String) -> Result<(), String> {
    #[cfg(desktop)]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let path = std::path::Path::new(&path);
            if !path.is_absolute() || !path.is_dir() {
                return Err("export folder is unavailable".into());
            }
            reveal_page_source(path)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(desktop))]
    {
        let _ = path;
        Err("showing an export folder is available on desktop only".into())
    }
}

/// Render one page to a self-contained HTML document (assets inlined, no sidebar)
/// for the print-to-PDF export, with the dialog's options. `Err("no-page")` if the
/// page doesn't exist.
#[tine_interface::command]
pub(crate) async fn page_print_html(
    name: String,
    opts: tine_render::print::PrintOpts,
    sheets: Vec<tine_render::SheetExport>,
    state: GraphContext<'_>,
) -> Result<String, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_render::print::page_print_html_with_sheets(&slot.store, &name, opts, sheets)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "no-page".to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Resolve every query macro in one Copy / Export session under one cumulative
/// construction budget. Unlike `get_page`, this returns only selected subtrees;
/// unrelated page content is never cloned across IPC or retained by the WebView.
#[tine_interface::command]
pub(crate) async fn export_query_subtrees(
    specs: Vec<tine_index::query::QueryExportSpec>,
    state: GraphContext<'_>,
) -> Result<tine_index::query::QueryExportBatch, String> {
    off_ui_graph_read(&state, move |_, view| {
        view.export_query_subtrees(&specs).map_err(query_error)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn run_graph_search(
    source: String,
    page_limit: usize,
    block_limit: usize,
    lane: Option<String>,
    lane_seq: Option<u64>,
    explain: bool,
    scope: Option<graph_search::Scope>,
    page_match_scope: Option<tine_query::ir::FriendlyPageMatchScope>,
    page_view: Option<tine_query::ir::ViewSettings>,
    block_view: Option<tine_query::ir::ViewSettings>,
    transliteration: Option<bool>,
    state: GraphContext<'_>,
) -> Result<Served<tine_index::query_plan::QueryExecution>, String> {
    let slot = slot_for_context(&state)?;
    // A final on-screen answer needs pages added while Tine was closed.
    off_ui_slot_read(slot, Purpose::Lookup, move |slot, view| {
        graph_search::run_graph_search_sequenced(
            &view,
            &slot.block_search_lanes,
            source,
            page_limit,
            block_limit,
            lane.as_deref(),
            lane_seq,
            explain,
            scope,
            page_match_scope,
            page_view,
            block_view,
            transliteration.unwrap_or(false),
        )
        .map_err(query_error)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn query_facets(
    state: GraphContext<'_>,
    scope: AutocompleteFacetScope,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let policy = scope.into_policy()?;
    off_ui_graph_read(&state, move |_, view| {
        Ok(graph_read_wire::query_facets(&view, policy))
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn page_icons(
    names: Vec<String>,
    state: GraphContext<'_>,
) -> Result<std::collections::HashMap<String, String>, String> {
    off_ui_graph_read(&state, move |_, view| {
        Ok(graph_read_wire::page_icons(&view, &names))
    })
    .await
}

/// A config read or write on the bound graph's store, off the main thread: a
/// config write takes the store writer (R3). O(config) plus the writer wait.
async fn with_config_store<T: Send + 'static>(
    state: &GraphContext<'_>,
    f: impl FnOnce(&tine_store::Store) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let slot = slot_for_context(state)?;
    crate::state::off_ui(move || f(&slot.store)).await
}

#[tine_interface::command]
pub(crate) async fn set_preferred_workflow(
    workflow: String,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_preferred_workflow(store, &workflow).map_err(|e| e.to_string())
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn set_timetracking_enabled(
    enabled: bool,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_timetracking_enabled(store, enabled).map_err(|e| e.to_string())
    })
    .await?;
    Ok(())
}

#[tine_interface::command]
pub(crate) async fn set_show_brackets(
    enabled: bool,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_show_brackets(store, enabled).map_err(|e| e.to_string())
    })
    .await?;
    Ok(())
}

#[tine_interface::command]
pub(crate) async fn set_enable_tooltip(
    enabled: bool,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_enable_tooltip(store, enabled).map_err(|e| e.to_string())
    })
    .await?;
    Ok(())
}

#[tine_interface::command]
pub(crate) async fn set_doc_mode_enter_for_new_block(
    enabled: bool,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_doc_mode_enter_for_new_block(store, enabled)
            .map_err(|e| e.to_string())
    })
    .await?;
    Ok(())
}

#[tine_interface::command]
pub(crate) async fn set_logical_outdenting(
    enabled: bool,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_logical_outdenting(store, enabled).map_err(|e| e.to_string())
    })
    .await?;
    Ok(())
}

#[tine_interface::command]
pub(crate) async fn set_guide_announced(
    announced: bool,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_guide_announced(store, announced).map_err(|e| e.to_string())
    })
    .await?;
    Ok(())
}

#[tine_interface::command]
pub(crate) async fn set_default_journal_template(
    name: Option<String>,
    state: GraphContext<'_>,
) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_default_journal_template(store, name.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn set_start_of_week(n: u32, state: GraphContext<'_>) -> Result<(), String> {
    with_config_store(&state, move |store| {
        tine_ops::config::set_start_of_week(store, n).map_err(|e| e.to_string())
    })
    .await
}

/// Set the graph's `:preferred-format` for new pages/journals ("md" or "org").
#[tine_interface::command]
pub(crate) async fn set_preferred_format(
    format: String,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let fmt = if format.eq_ignore_ascii_case("org") {
        tine_base::format::Format::Org
    } else {
        tine_base::format::Format::Md
    };
    with_config_store(&state, move |store| {
        tine_ops::config::set_preferred_format(store, fmt).map_err(|e| e.to_string())
    })
    .await?;
    Ok(())
}

/// Write the authored title pattern through the config transaction and return
/// the effective setting. Journal filenames are left in place.
#[tine_interface::command]
pub(crate) async fn set_journal_title_format(
    format: String,
    state: GraphContext<'_>,
) -> Result<tine_ops::config::JournalTitleSetting, String> {
    with_config_store(&state, move |store| {
        tine_ops::config::store_journal_page_title_format(store, &format)
            .map_err(|error| error.to_string())
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn read_custom_css(state: GraphContext<'_>) -> Result<String, String> {
    with_config_store(&state, move |store| {
        tine_ops::custom_css::read_graph_stylesheet(store)
            .map(|(text, _)| text)
            .map_err(|error| error.to_string())
    })
    .await
}

/// Create `logseq/custom.css` when it is missing (one guarded no-replace write)
/// and open it in the OS default editor. Desktop only: the mobile builds have no
/// editor hand-off, so they refuse before touching the graph. Rust owns the path;
/// the WebView supplies none. Cost: O(path components) plus one small create.
#[tine_interface::command]
pub(crate) async fn edit_custom_css(
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), String> {
    #[cfg(not(desktop))]
    {
        let _ = (app, state);
        Err(
            "custom.css opens in a desktop editor; edit logseq/custom.css in the graph folder"
                .into(),
        )
    }
    #[cfg(desktop)]
    {
        let path = with_config_store(&state, move |store| {
            tine_ops::custom_css::ensure_custom_css(store).map_err(|error| error.to_string())
        })
        .await?;
        crate::css_files::open_css_with_os(app, path).await
    }
}

#[tine_interface::command]
pub(crate) async fn search(
    query: String,
    limit: usize,
    lane: Option<String>,
    lane_seq: Option<u64>,
    state: GraphContext<'_>,
) -> Result<Vec<RefGroup>, String> {
    let slot = slot_for_context(&state)?;
    off_ui_slot_read(slot, Purpose::Show, move |slot, view| {
        graph_search::find_blocks_sequenced(
            &view,
            &slot.block_search_lanes,
            &query,
            limit,
            lane.as_deref(),
            lane_seq,
        )
        .map_err(query_error)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn quick_switch(
    query: String,
    limit: usize,
    editor_block_id: Option<String>,
    editor_original_raw: Option<String>,
    editor_page_name: Option<String>,
    editor_session: Option<String>,
    transliteration: Option<bool>,
    state: GraphContext<'_>,
) -> Result<Vec<CompletionPageEntry>, String> {
    let slot = slot_for_context(&state)?;
    // Completions are final on screen: not from the launch checkpoint.
    off_ui_slot_read(slot, Purpose::Lookup, move |_, view| {
        let entries = match (editor_page_name, editor_block_id, editor_original_raw) {
            (Some(page), Some(id), Some(original)) => view.complete_page_names(
                &query,
                limit,
                Some((&page, &id, &original)),
                transliteration.unwrap_or(false),
                editor_session.as_deref(),
            ),
            _ => view.complete_page_names(
                &query,
                limit,
                None,
                transliteration.unwrap_or(false),
                None,
            ),
        };
        Ok(completion_entries(entries))
    })
    .await
}

#[cfg(test)]
fn capture_quick_switch_for(
    state: &AppState,
    caller: &str,
    binding_generation: Option<u64>,
    query: &str,
    limit: usize,
) -> Result<Vec<CompletionPageEntry>, String> {
    let slot = capture_quick_switch_slot(state, caller, binding_generation)?;
    let view = graph_view(&slot, Purpose::Show)?;
    Ok(capture_completion(&view, query, limit, false))
}

/// The sole graph-backed capability exposed to Quick Capture. It is deliberately
/// not a `GraphContext` command: capture may ask for bounded page/tag candidates
/// but cannot save, delete, trash, or invoke any other graph command.
#[tine_interface::command]
pub(crate) async fn capture_quick_switch(
    query: String,
    limit: usize,
    transliteration: Option<bool>,
    binding_generation: Option<u64>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Vec<CompletionPageEntry>, String> {
    let slot = capture_quick_switch_slot(&state, window.label(), binding_generation)?;
    off_ui_slot_read(slot, Purpose::Show, move |_, view| {
        Ok(capture_completion(
            &view,
            &query,
            limit,
            transliteration.unwrap_or(false),
        ))
    })
    .await
}

#[cfg(test)]
mod capture_quick_switch_tests {
    use super::*;
    use crate::state::{capture_asset_slot, slot_for_bound_window, GraphRegistry, GraphSlot};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::sync::{Mutex, RwLock};

    fn state_with_selected_graph() -> (AppState, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "tine-capture-quick-switch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let selected = base.join("selected");
        let other = base.join("other");
        for (root, page) in [
            (&selected, "Selected Capture Target"),
            (&other, "Other Target"),
        ] {
            std::fs::create_dir_all(root.join("pages")).unwrap();
            std::fs::create_dir_all(root.join("journals")).unwrap();
            std::fs::write(root.join("pages").join(format!("{page}.md")), "- fixture\n").unwrap();
        }
        let state = AppState {
            graphs: RwLock::new(GraphRegistry::default()),
            graph_load: Mutex::new(()),
            last_focused: Mutex::new(Some("main".into())),
            capture_graph: Mutex::new(Default::default()),
            #[cfg(desktop)]
            next_window: AtomicU64::new(2),
        };
        let (selected_store, _, _) =
            tine_store::Store::open(&selected, tine_store::OpenOptions::default()).unwrap();
        let selected_slot = Arc::new(GraphSlot::new(selected_store, selected.clone()));
        let generation = selected_slot.binding_generation;
        state
            .graphs
            .write()
            .unwrap()
            .bind("main".into(), selected_slot)
            .unwrap();
        state
            .graphs
            .write()
            .unwrap()
            .bind(
                "other".into(),
                Arc::new(GraphSlot::new(
                    tine_store::Store::open(&other, tine_store::OpenOptions::default())
                        .unwrap()
                        .0,
                    other,
                )),
            )
            .unwrap();
        state.bind_capture_graph("main".into(), generation);
        (state, base)
    }

    #[test]
    fn returns_candidates_from_the_selected_capture_graph() {
        let (state, base) = state_with_selected_graph();
        let generation = state.capture_graph_binding().unwrap().binding_generation;
        let result =
            capture_quick_switch_for(&state, "capture", Some(generation), "Selected Capture", 8)
                .unwrap();
        assert!(result
            .iter()
            .any(|entry| entry.page.name == "Selected Capture Target"));
        assert!(!result.iter().any(|entry| entry.page.name == "Other Target"));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn rejects_a_stale_capture_binding_generation() {
        let (state, base) = state_with_selected_graph();
        let generation = state.capture_graph_binding().unwrap().binding_generation;
        assert_eq!(
            capture_quick_switch_for(&state, "capture", Some(generation + 1), "Selected", 8)
                .unwrap_err(),
            "stale-graph-binding"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn rejects_non_capture_callers() {
        let (state, base) = state_with_selected_graph();
        let generation = state.capture_graph_binding().unwrap().binding_generation;
        assert_eq!(
            capture_quick_switch_for(&state, "main", Some(generation), "Selected", 8).unwrap_err(),
            "capture quick switch is only available to quick capture"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    // GH #835: pasting an image into Quick Capture failed with "no graph loaded
    // for window capture": the asset commands resolve the window's own graph slot,
    // and the capture window has none. Its narrow import resolves the graph the
    // show was bound to instead.
    #[test]
    fn capture_asset_import_lands_in_the_selected_capture_graph_only() {
        let (state, base) = state_with_selected_graph();
        let generation = state.capture_graph_binding().unwrap().binding_generation;
        let slot = capture_asset_slot(&state, "capture", Some(generation)).unwrap();
        use base64::Engine;
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG fixture bytes");
        let stored = save_asset_blocking(&slot, "pasted.png", &png).unwrap();
        assert!(base.join("selected").join("assets").join(&stored).is_file());
        assert!(!base.join("other").join("assets").exists());
        let source = base.join("clipboard-source.png");
        std::fs::write(&source, b"\x89PNG file on the clipboard").unwrap();
        let imported =
            import_asset_blocking(&slot, source.to_str().unwrap(), Some("copied.png")).unwrap();
        assert!(base
            .join("selected")
            .join("assets")
            .join(&imported)
            .is_file());
        assert!(!base.join("other").join("assets").exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn capture_asset_import_refuses_non_capture_callers_and_stale_generations() {
        let (state, base) = state_with_selected_graph();
        let generation = state.capture_graph_binding().unwrap().binding_generation;
        assert_eq!(
            capture_asset_slot(&state, "main", Some(generation))
                .err()
                .unwrap(),
            "capture asset import is only available to quick capture"
        );
        assert_eq!(
            capture_asset_slot(&state, "capture", Some(generation + 1))
                .err()
                .unwrap(),
            "stale-graph-binding"
        );
        assert_eq!(
            capture_asset_slot(&state, "capture", None).err().unwrap(),
            "missing-graph-binding"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn capture_binding_never_grants_generic_graphcontext_mutation_access() {
        let (state, base) = state_with_selected_graph();
        let generation = state.capture_graph_binding().unwrap().binding_generation;
        // `page_submit` and other mutations resolve through GraphContext, which
        // uses this normal window-slot path and therefore has no capture fallback.
        assert_eq!(
            slot_for_bound_window(&state, "capture", Some(generation))
                .err()
                .unwrap(),
            "no graph loaded for window capture"
        );
        std::fs::remove_dir_all(base).unwrap();
    }
}

/// The one place a window command takes a graph view, and its load error's text.
/// Blocks until that publication exists: call it off the UI thread.
pub(crate) fn graph_view(slot: &GraphSlot, at: Purpose) -> Result<WholeGraph, String> {
    slot.store.view(at).map_err(|e| e.to_string())
}

/// A read of `slot`'s graph on the blocking pool, through `graph_view`. The view
/// waits for the initial parse (seconds on a 10k-page graph); a synchronous Tauri
/// command runs on the main thread and would freeze the webview for that wait.
pub(crate) async fn off_ui_slot_read<T: Send + 'static>(
    slot: Arc<GraphSlot>,
    at: Purpose,
    read: impl FnOnce(&GraphSlot, WholeGraph) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    crate::state::off_ui(move || read(&slot, graph_view(&slot, at)?)).await
}

/// A read of the window's graph as served, on the blocking pool.
pub(crate) async fn off_ui_graph_read<T: Send + 'static, R: tauri::Runtime>(
    state: &GraphContext<'_, R>,
    read: impl FnOnce(&GraphSlot, WholeGraph) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    off_ui_slot_read(slot_for_context(state)?, Purpose::Show, read).await
}

#[cfg(test)]
mod graph_view_tests;

#[tine_interface::command]
pub(crate) async fn journal_content_days(state: GraphContext<'_>) -> Result<Vec<i64>, String> {
    off_ui_graph_read(&state, |_, view| {
        Ok(graph_read_wire::journal_content_days(&view))
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn resolve_block(
    uuid: String,
    state: GraphContext<'_>,
) -> Result<Option<RefGroup>, String> {
    off_ui_graph_read(&state, move |_, view| {
        Ok(graph_read_wire::resolve_blocks(&view, &[uuid])?
            .pop()
            .flatten())
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn resolve_blocks(
    uuids: Vec<String>,
    state: GraphContext<'_>,
) -> Result<Vec<Option<RefGroup>>, String> {
    off_ui_graph_read(&state, move |_, view| {
        graph_read_wire::resolve_blocks(&view, &uuids)
    })
    .await
}

/// Explicit, bounded subtree resolution for hover previews. Ordinary
/// `resolve_block(s)` stays shallow so a page containing nested references
/// cannot multiply the same descendants across the IPC bridge.
#[tine_interface::command]
pub(crate) async fn preview_block(
    uuid: String,
    max_nodes: usize,
    state: GraphContext<'_>,
) -> Result<Option<tine_index::BlockPreview>, String> {
    off_ui_graph_read(&state, move |_, view| {
        graph_read_wire::preview_block(&view, &uuid, max_nodes)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn read_asset(
    name: String,
    max_bytes: u64,
    state: GraphContext<'_>,
) -> Result<tauri::ipc::Response, String> {
    // L-1: a missing maxBytes fails IPC deserialization before any file read.
    // Return RAW bytes (not a JSON number[]), so a multi-MB PDF/image isn't
    // serialized element-by-element and re-parsed on the JS side — the frontend
    // receives an ArrayBuffer directly.
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        tine_ops::assets::read_asset(&slot.store, &name, max_bytes)
            .map(tauri::ipc::Response::new)
            .map_err(read_asset_error)
    })
    .await
}

/// Wire form of a failed `read_asset`. A missing file is the exact token
/// `not-found` (the frontend treats it as a normal state and shows the
/// broken-image placeholder); every other failure keeps its wire text and is
/// reported to the user.
fn read_asset_error(error: tine_ops::assets::AssetAccessError) -> String {
    match error {
        tine_ops::assets::AssetAccessError::Store(StoreError::NotFound(_)) => "not-found".into(),
        other => feature_asset_access_error(other),
    }
}

/// Validate one graph media file and return its top-level asset name for the
/// range-aware `tine-media:` protocol. The protocol revalidates against the
/// requesting window's current graph on every request.
#[tine_interface::command]
pub(crate) fn stream_asset_path(name: String, state: GraphContext<'_>) -> Result<String, String> {
    let slot = slot_for_context(&state)?;
    tine_ops::assets::validate_stream_asset(&slot.store, &name)
        .map_err(feature_asset_access_error)?;
    Ok(format!("{}/{}", slot.binding_generation, name))
}

/// Close only the calling graph window; the JS close handler calls this
/// after its own flush. While another graph window exists, the window is
/// destroyed and its `Destroyed` hook releases its graph. The last one
/// first unbinds its graph, which retires a running page host, and leaves
/// the exit to `exit_after_retirement` once the retirement is idle (G6: an
/// exit never skips a host's saves). It stays until the exit, so WebKit's
/// helpers are killed before its graceful teardown (GH #28, ADR 0029).
#[tine_interface::command]
pub(crate) fn close_graph_window(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    use tauri::Manager;
    let label = window.label();
    let others = app
        .webview_windows()
        .keys()
        .any(|other| other != label && crate::graph_window(other));
    if others {
        return window.destroy().map_err(|e| e.to_string());
    }
    crate::state::release_window_graph(&state.graphs, label);
    crate::exit_after_retirement(&app, label);
    Ok(())
}

/// Toggle the WebView developer tools (WebKit Web Inspector) for theme/CSS
/// debugging (GH #31). `open_devtools`/`close_devtools` are compiled in because
/// we enable tauri's `devtools` feature unconditionally (see Cargo.toml) — so
/// this works in shipped release builds, not just debug.
#[tine_interface::command]
pub(crate) fn tine_open_devtools(window: tauri::WebviewWindow) {
    if window.is_devtools_open() {
        window.close_devtools();
    } else {
        // #31 follow-up: on X11/XWayland, open the inspector as its OWN window
        // instead of docked into the app. Docked, WebKitGTK puts the window's resize
        // grip at the top of the inspector pane. Do not force this on native Wayland:
        // Fedora 44 / WebKitGTK 2.52 renders the detached inspector black, while its
        // docked inspector is correctly scaled and usable. Query the actual GDK
        // display rather than session environment variables because an AppImage in a
        // Wayland session deliberately runs GTK through XWayland.
        // WebKit creates/attaches the inspector asynchronously, so an immediate
        // is_attached()+detach() races and usually does nothing. Arm a one-shot hook
        // BEFORE opening instead. The attach signal is the event boundary; its idle
        // continuation runs after WebKit's default attach handler has finished, then
        // detaches. There is deliberately no guessed timeout. Disconnecting first
        // also lets the user attach the already-open inspector manually afterward.
        #[cfg(target_os = "linux")]
        {
            let _ = window.with_webview(|wv| {
                use gtk::{gdk::prelude::DisplayExtManual, prelude::WidgetExt};
                use std::{cell::RefCell, rc::Rc};
                use webkit2gtk::{glib, glib::prelude::ObjectExt, WebInspectorExt, WebViewExt};
                if wv.inner().display().backend().is_wayland() {
                    return;
                }
                if let Some(inspector) = wv.inner().inspector() {
                    let handler_slot = Rc::new(RefCell::new(None));
                    let callback_slot = Rc::clone(&handler_slot);
                    let handler_id = inspector.connect_attach(move |inspector| {
                        if let Some(handler_id) = callback_slot.borrow_mut().take() {
                            inspector.disconnect(handler_id);
                        }
                        let inspector = inspector.clone();
                        glib::idle_add_local_once(move || {
                            if inspector.is_attached() {
                                inspector.detach();
                            }
                        });
                        false
                    });
                    *handler_slot.borrow_mut() = Some(handler_id);
                }
            });
        }
        // Tauri queues UI-thread messages in order: with_webview installs the
        // hook above before this open request is dispatched.
        window.open_devtools();
    }
}

/// Read an opted-in local image by absolute path outside every bound graph.
/// Symlinks resolve before the graph-scope check; non-image extensions,
/// non-regular files and files over 64 MiB fail with a string error. The
/// bounded read also stops if a regular file grows after metadata was read.
#[tine_interface::command]
pub(crate) async fn read_local_image(
    path: String,
    app: tauri::AppHandle,
) -> Result<tauri::ipc::Response, String> {
    crate::state::off_ui(move || device_reads::read_local_image(&path, &app)).await
}

#[tine_interface::command]
pub(crate) async fn import_asset(
    path: String,
    name: Option<String>,
    state: GraphContext<'_>,
) -> Result<String, String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || import_asset_blocking(&slot, &path, name.as_deref())).await
}

/// Import a bounded Android photo or voice memo by native cache-file capability.
/// Media never crosses Kotlin/WebView/Rust as base64; Rust streams the open file
/// into the graph and removes the temp only after the durable asset commit.
#[tine_interface::command]
pub(crate) async fn import_native_capture(
    path: String,
    name: String,
    graph_root: Option<String>,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<String, String> {
    use cap_std::{ambient_authority, fs::Dir};
    use tauri::Manager;
    let slot = slot_for_context(&state)?;
    let window = state.window.label().to_owned();
    // The copy into the graph takes the store writer and fsyncs (R3): off the
    // main thread.
    crate::state::off_ui(move || {
        let state = app.state::<AppState>();
        // A move of the graph folder holds this lock from before it lists the
        // files: the capture is copied with them, or waits and is told that the
        // binding changed, never left behind in the old folder.
        let _load = state.graph_load.lock().unwrap();
        let slot = slot_for_bound_window(&state, &window, Some(slot.binding_generation))?;
        let target = crate::capture_target::pick(slot, graph_root, &app, &state)?;
        let source = std::path::Path::new(&path);
        let filename = source
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| "invalid native capture token".to_string())?;
        let (max_bytes, media_label) =
            if filename.starts_with("tine_memo_") && filename.ends_with(".m4a") {
                (MAX_RECORDING_BYTES, "recording")
            } else if filename.starts_with("tine_photo_") && filename.ends_with(".jpg") {
                (MAX_PHOTO_BYTES, "photo")
            } else {
                return Err("invalid native capture token".into());
            };
        let cache_path = app
            .path()
            .app_cache_dir()
            .map_err(|error| error.to_string())?;
        let token_parent = source
            .parent()
            .ok_or_else(|| "recording has no cache parent".to_string())?;
        let cache_dir = Dir::open_ambient_dir(&cache_path, ambient_authority())
            .map_err(|error| error.to_string())?;
        let token_dir = Dir::open_ambient_dir(token_parent, ambient_authority())
            .map_err(|error| error.to_string())?;
        let cache_identity = same_file::Handle::from_file(
            cache_dir
                .try_clone()
                .map_err(|error| error.to_string())?
                .into_std_file(),
        )
        .map_err(|error| error.to_string())?;
        let token_identity = same_file::Handle::from_file(
            token_dir
                .try_clone()
                .map_err(|error| error.to_string())?
                .into_std_file(),
        )
        .map_err(|error| error.to_string())?;
        if token_identity != cache_identity {
            return Err("capture is outside Tine's native cache".into());
        }

        let capture = token_dir
            .open(filename)
            .map_err(|error| error.to_string())?;
        let metadata = capture.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > max_bytes {
            return Err(format!(
                "{media_label} is empty or exceeds the {} MiB limit",
                max_bytes / (1024 * 1024)
            ));
        }
        let stored = tine_ops::assets::import_asset_file(
            target.store(),
            &name,
            tine_engine::Content::Stream {
                source: capture.into_std(),
                max_bytes,
            },
        )
        .map_err(|error| target.asset_error(error))?;
        // The graph asset is authoritative now. Cleanup failure is harmless cache
        // litter and must not make the frontend omit the already-durable reference.
        let _ = cache_dir.remove_file(filename);
        Ok(stored)
    })
    .await
}

/// Read a dropped delimited-text file for the CSV/TSV → grid drop path.
/// Deliberately narrow: this caller-chosen path is restricted to the drop
/// feature's delimited text types. `read_local_image` has a separate image gate.
#[tine_interface::command]
pub(crate) async fn read_text_file(path: String, app: tauri::AppHandle) -> Result<String, String> {
    crate::state::off_ui(move || {
        use tauri::Manager;
        read_text_file_from_path(std::path::Path::new(&path), &app.state::<AppState>())
    })
    .await
}

fn read_text_file_from_path(p: &std::path::Path, state: &AppState) -> Result<String, String> {
    fn delimited_ext(p: &std::path::Path) -> bool {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("csv") || e.eq_ignore_ascii_case("tsv"))
            .unwrap_or(false)
    }
    if !delimited_ext(p) {
        return Err("unsupported file type".into());
    }
    // Re-check on the RESOLVED path too — a symlink named x.csv pointing at an
    // arbitrary file must not pass the extension gate (review finding).
    let resolved = refuse_bound_graph_path(p, state)?;
    if !delimited_ext(&resolved) {
        return Err("unsupported file type".into());
    }
    const MAX_BYTES: u64 = 10 * 1024 * 1024;
    let bytes = device_reads::read_regular_file_bounded(&resolved, MAX_BYTES)?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// Open a graph-relative file or folder that a file link resolved to
/// (GH #457) in the OS default app. A lexical escape is refused; a path that
/// cannot be proven inside the graph without probing outside asks first
/// (tine#985, `outside_file::open_graph_relative`); after Open, a final target
/// outside the graph folder is still refused, and a missing one reported.
/// Read-only OS handoff on the blocking pool (I-21); iOS/Android refuse
/// before any lookup, as for `open_asset`.
#[tine_interface::command]
pub(crate) async fn open_graph_file(
    path: String,
    purpose: Option<crate::outside_file::Purpose>,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    #[cfg(desktop)]
    {
        let purpose = purpose.unwrap_or_default();
        crate::state::off_ui(move || {
            crate::outside_file::open_graph_relative(
                &slot.root_key,
                &slot.outside_files_granted,
                &path,
                purpose,
                &mut crate::outside_file::Fs,
                open_page_source,
            )
        })
        .await
    }
    #[cfg(not(desktop))]
    {
        let _ = (path, purpose, slot);
        Err("opening files from links is available on desktop only".to_string())
    }
}

/// Open an `assets/`-relative file, directory, or (empty name) the assets root (GH #367)
/// in the OS default app / file manager. Gated to the canonical assets dir.
///
/// The path check and the opener start (PATH search, exec) run on the blocking
/// pool, off the UI thread (GH #623, I-21).
#[tine_interface::command]
pub(crate) async fn open_asset(name: String, state: GraphContext<'_>) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let target = tine_ops::assets::path_for_os_open(&slot.store, &name)
            .map_err(feature_asset_access_error)?;
        open_asset_with_os(&name, &target, false)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn open_asset_with_os(name: &str, target: &std::path::Path, editing: bool) -> Result<(), String> {
    #[cfg(desktop)]
    {
        #[cfg(target_os = "linux")]
        let prog = "xdg-open";
        #[cfg(target_os = "macos")]
        let prog = "open";
        #[cfg(target_os = "windows")]
        let prog = "explorer";
        let (tag, action, q) = if editing {
            ("edit-asset", "edit_asset_external", "opener ")
        } else {
            ("open-asset", "open_asset", "")
        };
        let shown = target.display();
        diag_private(tag, format!("{action}: {name} -> {shown} ({q}{prog})"));
        spawn_reaped(opener_command(prog).arg(&target))
    }
    // Mobile: opening an asset in an external app uses a platform intent; stub for now (M1).
    #[cfg(not(desktop))]
    {
        let _ = (name, target, editing);
        Err("open asset externally is not supported on this platform".into())
    }
}

/// Open or reveal the exact source file recorded on a loaded page. Rust resolves
/// and canonicalizes the graph-relative identity; the WebView never supplies an
/// arbitrary absolute path.
#[tine_interface::command]
pub(crate) async fn open_page_file(
    name: String,
    kind: PageKind,
    path: Option<String>,
    reveal: bool,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let target =
            tine_ops::pages::source_path_for_os_handoff(&slot.store, &name, kind, path.as_deref())
                .map_err(feature_page_read_error)?;
        open_page_source_with_os(&target, reveal)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn open_page_source_with_os(target: &std::path::Path, reveal: bool) -> Result<(), String> {
    #[cfg(desktop)]
    {
        if reveal {
            reveal_page_source(&target)
        } else {
            open_page_source(&target)
        }
    }
    #[cfg(not(desktop))]
    {
        let _ = (target, reveal);
        Err("page file actions are available on desktop only".into())
    }
}

/// Open a graph asset in a SPECIFIC external editor (drawio/Excalidraw/…) so a
/// diagram can be edited in place. `command` is the user-configured command
/// template for that editor (from Settings → Files); empty falls back to the OS
/// opener, exactly like `open_asset`. The template is tokenised on whitespace:
/// token[0] is the program, a `{}` inside any token is replaced by the asset
/// path, and if no argument contains `{}` the path is appended as the final arg.
/// Spawned as an argv (no shell → no injection) through `opener_command`, which
/// scrubs the WebKitGTK/AppImage env and detaches the child (so a Flatpak drawio
/// doesn't inherit Tine's bundled `LD_LIBRARY_PATH`). Path-gated to `assets/`.
/// Double quotes group a program/argument containing whitespace; backslashes are
/// literal so Windows paths such as `"C:\Program Files\draw.io\draw.io.exe" {}`
/// survive unchanged.
/// The handoff check and the editor start run on the blocking pool, off the UI
/// thread (GH #623, I-21).
#[tine_interface::command]
pub(crate) async fn edit_asset_external(
    name: String,
    command: String,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let target = asset_handoff_target(&slot, &name)?;
        edit_asset_with_os(&name, &command, &target)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn edit_asset_with_os(name: &str, command: &str, target: &std::path::Path) -> Result<(), String> {
    #[cfg(desktop)]
    {
        let target_str = target.to_string_lossy().to_string();
        if command.trim().is_empty() {
            return open_asset_with_os(name, target, true);
        }
        let (prog, args) = build_editor_argv(command.trim(), &target_str)?;
        diag_private(
            "edit-asset",
            format!("edit_asset_external: {name} -> {prog} {args:?}"),
        );
        spawn_reaped(opener_command(&prog).args(&args))
    }
    #[cfg(not(desktop))]
    {
        let _ = (&name, &command, &target);
        Err("editing an asset externally is not supported on this platform".into())
    }
}

/// Best-effort autodetect of an installed external editor's launch command, by
/// PROBING known install locations on disk — never executing anything (so a
/// Flatpak wrapper can't leak its bundled env into the probe). Returns a command
/// template suitable for `edit_asset_external`, or an empty string if not found
/// (the caller then leaves the setting empty = OS opener). Currently knows
/// `drawio`; other ids return empty.
#[tine_interface::command]
pub(crate) fn detect_media_editor(id: String) -> Result<String, String> {
    #[cfg(desktop)]
    {
        if id == "drawio" {
            return Ok(detect_drawio());
        }
        Ok(String::new())
    }
    #[cfg(not(desktop))]
    {
        let _ = id;
        Ok(String::new())
    }
}

/// Probe common drawio install sites without executing. Order: Flatpak exported
/// launcher (checked as a FILE, per the reporter's note — not via `flatpak run`,
/// which would inherit our env), then snap, then a `drawio` on PATH, then the
/// platform app bundle. Returns a command template or "".
#[cfg(desktop)]
fn detect_drawio() -> String {
    #[cfg(target_os = "linux")]
    {
        // Flatpak: the exported bin is a plain wrapper file we can stat.
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let flatpak_bins = [
            home.as_ref()
                .map(|h| h.join(".local/share/flatpak/exports/bin/com.jgraph.drawio.desktop")),
            Some(std::path::PathBuf::from(
                "/var/lib/flatpak/exports/bin/com.jgraph.drawio.desktop",
            )),
        ];
        for b in flatpak_bins.into_iter().flatten() {
            if b.exists() {
                return "flatpak run com.jgraph.drawio.desktop {}".to_string();
            }
        }
        if std::path::Path::new("/snap/bin/drawio").exists() {
            return "/snap/bin/drawio {}".to_string();
        }
        if let Some(p) = which_on_path("drawio") {
            return format!("{} {{}}", p.display());
        }
        String::new()
    }
    #[cfg(target_os = "macos")]
    {
        if std::path::Path::new("/Applications/draw.io.app").exists() {
            return "open -a draw.io {}".to_string();
        }
        String::new()
    }
    #[cfg(target_os = "windows")]
    {
        detect_drawio_windows()
    }
}

#[cfg(any(target_os = "windows", test))]
fn detect_drawio_windows() -> String {
    detect_drawio_windows_with(
        |name: &'static str| std::env::var_os(name),
        |path| path.is_file(),
    )
}

/// Windows installers can be per-user (`LOCALAPPDATA`) or per-machine
/// (`ProgramFiles`, including 32-bit installs). Keep the environment/filesystem
/// inputs injectable so this platform-specific discovery policy is covered by
/// host tests without mutating the process environment.
#[cfg(any(target_os = "windows", test))]
fn detect_drawio_windows_with<V, F>(mut var: V, mut is_file: F) -> String
where
    // Every probed environment name below is a string literal. Expressing that
    // lifetime avoids passing the generic `std::env::var_os` function item
    // through a higher-ranked `FnMut(&str)` bound, which MSVC rejects as "not
    // general enough" even though host builds accept it.
    V: FnMut(&'static str) -> Option<std::ffi::OsString>,
    F: FnMut(&std::path::Path) -> bool,
{
    let locations = [
        ("LOCALAPPDATA", Some("Programs")),
        ("ProgramFiles", None),
        ("ProgramFiles(x86)", None),
    ];
    for (variable, extra) in locations {
        let Some(root) = var(variable) else {
            continue;
        };
        let mut exe = std::path::PathBuf::from(root);
        if let Some(component) = extra {
            exe.push(component);
        }
        exe.push("draw.io");
        exe.push("draw.io.exe");
        if is_file(&exe) {
            // Windows executable paths commonly contain spaces. The tokenizer
            // below strips these grouping quotes before direct argv spawning.
            return format!("\"{}\" {{}}", exe.display());
        }
    }
    String::new()
}

/// Find an executable by name on `$PATH` (stat only, no exec). Linux/macOS.
#[cfg(all(desktop, unix))]
fn which_on_path(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|cand| cand.is_file())
}

/// Split a user command template into (program, args) for an editor launch.
/// Double quotes group whitespace but are not passed to the child; backslashes
/// are always literal, which is required for ordinary Windows paths. This is a
/// deliberately small argv tokenizer, not a shell: there is no expansion,
/// interpolation, or escape syntax. Unmatched quotes and an empty program are
/// rejected. `{}` is substituted in arguments; otherwise the target path is
/// appended as the final argument.
#[cfg(any(desktop, test))]
fn build_editor_argv(command: &str, target: &str) -> Result<(String, Vec<String>), String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut token_started = false;
    let mut quoted = false;
    for ch in command.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                token_started = true;
            }
            ch if ch.is_whitespace() && !quoted => {
                if token_started {
                    tokens.push(std::mem::take(&mut token));
                    token_started = false;
                }
            }
            _ => {
                token.push(ch);
                token_started = true;
            }
        }
    }
    if quoted {
        return Err("unclosed double quote in editor command".to_string());
    }
    if token_started {
        tokens.push(token);
    }

    let (prog, rest) = tokens
        .split_first()
        .ok_or_else(|| "empty editor command".to_string())?;
    if prog.is_empty() {
        return Err("editor command program is empty".to_string());
    }
    let mut args: Vec<String> = Vec::new();
    let mut substituted = false;
    for tok in rest {
        if tok.contains("{}") {
            args.push(tok.replace("{}", target));
            substituted = true;
        } else {
            args.push((*tok).to_string());
        }
    }
    if !substituted {
        args.push(target.to_string());
    }
    Ok((prog.clone(), args))
}

#[cfg(test)]
mod editor_argv_tests {
    use super::{build_editor_argv, detect_drawio_windows, detect_drawio_windows_with};
    use std::{ffi::OsString, path::PathBuf};

    #[test]
    fn appends_path_when_no_placeholder() {
        let (p, a) = build_editor_argv("drawio", "/g/assets/x.drawio.svg").unwrap();
        assert_eq!(p, "drawio");
        assert_eq!(a, vec!["/g/assets/x.drawio.svg"]);
    }

    #[test]
    fn substitutes_a_placeholder_token() {
        let (p, a) =
            build_editor_argv("flatpak run com.jgraph.drawio.desktop {}", "/g/x.svg").unwrap();
        assert_eq!(p, "flatpak");
        assert_eq!(a, vec!["run", "com.jgraph.drawio.desktop", "/g/x.svg"]);
    }

    #[test]
    fn substitutes_inside_a_token() {
        let (p, a) = build_editor_argv("app --file={}", "/g/x.svg").unwrap();
        assert_eq!(p, "app");
        assert_eq!(a, vec!["--file=/g/x.svg"]);
    }

    #[test]
    fn quoted_windows_program_path_is_one_argv_token() {
        let (p, a) = build_editor_argv(
            r#""C:\Program Files\draw.io\draw.io.exe" {}"#,
            r#"C:\graph\assets\x.drawio.svg"#,
        )
        .unwrap();
        assert_eq!(p, r#"C:\Program Files\draw.io\draw.io.exe"#);
        assert_eq!(a, vec![r#"C:\graph\assets\x.drawio.svg"#]);
    }

    #[test]
    fn quoted_argument_with_spaces_is_one_argv_token() {
        let (p, a) = build_editor_argv(
            r#"drawio --profile "C:\Users\Me\Drawio Profile" {}"#,
            r#"C:\graph\assets\x.drawio.svg"#,
        )
        .unwrap();
        assert_eq!(p, "drawio");
        assert_eq!(
            a,
            vec![
                r#"--profile"#,
                r#"C:\Users\Me\Drawio Profile"#,
                r#"C:\graph\assets\x.drawio.svg"#,
            ]
        );
    }

    #[test]
    fn malformed_or_empty_commands_are_rejected() {
        assert_eq!(
            build_editor_argv("   ", "/g/x.svg").unwrap_err(),
            "empty editor command"
        );
        assert_eq!(
            build_editor_argv(r#""C:\Program Files\draw.io\draw.io.exe {}"#, "/g/x.svg")
                .unwrap_err(),
            "unclosed double quote in editor command"
        );
        assert_eq!(
            build_editor_argv(r#""" {}"#, "/g/x.svg").unwrap_err(),
            "editor command program is empty"
        );
    }

    #[test]
    fn windows_autodetect_checks_per_machine_install_locations() {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            let root = PathBuf::from(format!("/{variable}"));
            let expected = root.join("draw.io").join("draw.io.exe");
            let command = detect_drawio_windows_with(
                |key| (key == variable).then(|| OsString::from(&root)),
                |path| path == expected,
            );
            assert_eq!(command, format!("\"{}\" {{}}", expected.display()));
        }
    }

    #[test]
    fn windows_autodetect_keeps_per_user_install_first() {
        let local = PathBuf::from("/Local App Data");
        let machine = PathBuf::from("/Program Files");
        let expected = local.join("Programs").join("draw.io").join("draw.io.exe");
        let command = detect_drawio_windows_with(
            |key| match key {
                "LOCALAPPDATA" => Some(OsString::from(&local)),
                "ProgramFiles" => Some(OsString::from(&machine)),
                _ => None,
            },
            |path| path == expected || path == machine.join("draw.io").join("draw.io.exe"),
        );
        assert_eq!(command, format!("\"{}\" {{}}", expected.display()));
    }

    #[test]
    fn windows_autodetect_returns_empty_when_no_candidate_is_a_file() {
        let command = detect_drawio_windows_with(|_| Some(OsString::from("/missing")), |_| false);
        assert!(command.is_empty());
    }

    #[test]
    fn windows_autodetect_real_callbacks_compile_and_run() {
        // This wrapper is the exact Windows call site. Keeping it compiled in
        // host tests catches callback lifetime regressions even before the
        // Windows CI runner builds the cfg(target_os = "windows") branch.
        let _ = detect_drawio_windows();
    }
}

/// Orphaned `assets/` files (no block references them) for the cleanup UI.
#[tine_interface::command]
pub(crate) async fn list_orphan_assets(state: GraphContext<'_>) -> Result<Vec<AssetInfo>, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_ops::assets::orphan_assets(&slot.store).map_err(sync_conflict_error)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Result of [`trash_asset`]: `referenced` means the published graph still uses
/// the file, so it was kept (GH #623). A normal outcome, not an error.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub(crate) enum TrashAssetWire {
    Trashed,
    Referenced,
}

impl From<tine_ops::assets::TrashOutcome> for TrashAssetWire {
    fn from(outcome: tine_ops::assets::TrashOutcome) -> Self {
        match outcome {
            tine_ops::assets::TrashOutcome::Trashed => Self::Trashed,
            tine_ops::assets::TrashOutcome::Referenced => Self::Referenced,
        }
    }
}

/// Move an unreferenced asset to the recoverable trash; a file the published
/// graph still references is kept and reported as `referenced`.
#[tine_interface::command]
pub(crate) async fn trash_asset(
    name: String,
    state: GraphContext<'_>,
) -> Result<TrashAssetWire, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_ops::assets::trash_asset(&slot.store, &name)
            .map(TrashAssetWire::from)
            .map_err(|error| feature_asset_error(error, &slot))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Count + total bytes in the recoverable asset trash.
#[tine_interface::command]
pub(crate) async fn asset_trash_stats(
    state: GraphContext<'_>,
) -> Result<tine_index::model::TrashStats, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_ops::assets::asset_trash_stats(&slot.store).map_err(store_error)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Permanently delete everything in the asset trash; returns files removed.
#[tine_interface::command]
pub(crate) async fn empty_asset_trash(state: GraphContext<'_>) -> Result<u64, String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        slot.store
            .purge_asset_trash()
            .map(|(count, _)| count)
            .map_err(|(error, count, bytes)| {
                format!(
                    "{} ({count} entries, {bytes} bytes already removed)",
                    store_error(error)
                )
            })
    })
    .await
}

/// Journal days that resolve to more than one file (e.g. a date-stem file plus a
/// title-named one) — for the user to reconcile.
#[tine_interface::command]
pub(crate) async fn list_journal_conflicts(
    state: GraphContext<'_>,
) -> Result<Vec<tine_index::model::JournalConflict>, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_pagehost::journals::journal_conflicts(&slot.store).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Proposed journal date-name renames; opening a graph never performs them.
#[tine_interface::command]
pub(crate) async fn list_journal_filename_migrations(
    state: GraphContext<'_>,
) -> Result<Vec<JournalFilenameMigration>, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        journals::journal_filename_migrations(&slot.store).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Snapshot (O(graph bytes)), then rename only still-valid confirmed proposals, one file each.
#[tine_interface::command]
pub(crate) async fn apply_journal_filename_migrations(
    app: tauri::AppHandle,
    state: GraphContext<'_>,
    migrations: Vec<JournalFilenameMigration>,
) -> Result<journals::MigrationResult, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::backup::snapshot_before_rewrite(&app, &slot, "pre-journal-rename")?;
        let result = journals::migrate_journal_filenames(
            &slot.store,
            slot.host_slot()?.running()?,
            &migrations,
        )
        .map_err(|error| error.to_string())?;
        Ok(result)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Move one journal file (by exact filename) to the recoverable trash.
#[tine_interface::command]
pub(crate) async fn trash_journal_file(
    name: String,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        tine_ops::journals::trash_journal_file(&slot.store, slot.host_slot()?.running()?, &name)
            .map_err(|e| e.to_string())
    })
    .await
}

/// Raw contents of one journal file (by exact filename) — for inspecting a
/// duplicate day's files before reconciling.
#[tine_interface::command]
pub(crate) async fn read_journal_file(
    name: String,
    state: GraphContext<'_>,
) -> Result<String, String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        tine_ops::journals::read_journal_file(&slot.store, &name).map_err(|e| e.to_string())
    })
    .await
}

/// Load a page from a SPECIFIC file by its graph-root-relative path — lets the UI
/// navigate to a duplicate-day stray that shares a (kind,name) with the canonical
/// file and so is unreachable by name (#21). External-change reloads use it
/// too. A read waits for the store writer (a watcher cycle, a save), so it
/// runs on the blocking pool, never on the main thread (GH #623, I-21).
#[tine_interface::command]
pub(crate) async fn get_page_by_path(
    path: String,
    state: GraphContext<'_>,
) -> Result<PagePathAnswer, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_interface::page_read_wire::get_page_by_path(
            PageSource::Live(&slot.store),
            PageId::from(path),
        )
        .map_err(store_error)
    })
    .await
    .map_err(|error| error.to_string())?
}

mod file_merge;
pub(crate) use file_merge::*;

fn graph_write_error_to_wire(error: std::io::Error) -> String {
    error.to_string()
}

#[cfg(test)]
#[test]
fn graph_write_wire_keeps_rollback_incomplete_family() {
    let error = std::io::Error::other(
        "rollback-incomplete: undo failed for pages/A.md; recovery: logseq/.tine-trash/r/A.md",
    );
    let wire = graph_write_error_to_wire(error);
    assert!(
        wire.starts_with("rollback-incomplete:"),
        "I-9: graph command wire must preserve rollback-incomplete; exemplar merge_pages: {wire}"
    );
    assert!(
        wire.contains(".tine-trash/r/A.md"),
        "I-9: graph command wire must preserve recovery location; exemplar merge_pages: {wire}"
    );
}

/// Rescue a duplicate-day stray by moving it to a uniquely-named page
/// (`pages/<new_name>`), so it stops colliding and becomes normally navigable (#21).
#[tine_interface::command]
pub(crate) async fn rename_file_to_page(
    path: String,
    new_name: String,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), rename::RewriteError> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::git_settings::around(
            &slot.root_key,
            || format!("Rename \"{path}\" to page \"{new_name}\""),
            || {
                tine_ops::pages::rename_file_to_page(
                    &slot.store,
                    slot.host_slot()?.running()?,
                    &path,
                    &new_name,
                )
                .map_err(rename::RewriteError::of)
            },
        )
        .inspect(|()| crate::seen::page_gone(&app, &slot, None, &[path.as_str()]))
    })
    .await
    .map_err(|error| rename::RewriteError::from(error.to_string()))?
}

#[tine_interface::command]
pub(crate) async fn save_asset(
    name: String,
    bytes_b64: String,
    state: GraphContext<'_>,
) -> Result<String, String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || save_asset_blocking(&slot, &name, &bytes_b64)).await
}

mod read_highlights_worker;
#[tine_interface::command]
/// Bound-graph read; missing sidecar is empty, malformed EDN/I/O/join errors refuse.
pub(crate) async fn read_highlights(
    pdf: String,
    state: GraphContext<'_>,
) -> Result<Vec<tine_ops::pdf::Highlight>, String> {
    let slot = slot_for_context(&state)?;
    read_highlights_worker::read(slot, pdf).await
}

#[tine_interface::command]
pub(crate) async fn open_pdf(
    pdf: String,
    label: String,
    state: GraphContext<'_>,
) -> Result<tine_ops::pdf::PdfState, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_ops::pdf_graph::open_pdf(&slot.store, &pdf, &label).map_err(feature_pdf_error)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Require a current graph binding; run the guarded merge on a blocking worker.
/// Dropping the caller does not cancel a started write. WouldBlock returns the
/// fixed `conflict` token; other I/O and join errors stringify. Retain edits.
#[tine_interface::command]
pub(crate) async fn write_highlights(
    pdf: String,
    label: String,
    highlights: Vec<tine_ops::pdf::Highlight>,
    base_highlights: Vec<tine_ops::pdf::Highlight>,
    state: GraphContext<'_>,
) -> Result<Vec<tine_ops::pdf::Highlight>, String> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        tine_ops::pdf_graph::write_highlights(
            &slot.store,
            slot.host_slot()?.running()?,
            &pdf,
            &label,
            &highlights,
            &base_highlights,
        )
        .map_err(feature_pdf_error)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tine_interface::command]
pub(crate) async fn save_pdf_area_image(
    pdf: String,
    page: i64,
    id: String,
    stamp: i64,
    bytes_b64: String,
    state: GraphContext<'_>,
) -> Result<String, String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        let bytes = decode_asset_b64(&bytes_b64)?;
        tine_ops::pdf_graph::write_pdf_area_image(&slot.store, &pdf, page, &id, stamp, &bytes)
            .map_err(feature_pdf_error)
    })
    .await
}
