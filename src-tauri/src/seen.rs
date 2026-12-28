//! The seen baseline's IPC (ADR 0079), on all five shipped targets.
use tine_owner::seen::{self as imp, SeenChanges};

pub(crate) fn bound(app: &tauri::AppHandle, slot: &crate::state::GraphSlot) {
    if let Some(data) = crate::graph::checkpoint_app_data(app) {
        // Binding already runs off the UI thread. Failure never refuses a graph.
        if let Err(error) = imp::initialize(&data, &slot.key, &slot.root_key) {
            crate::debug::diag_private("seen-initialize", error);
        }
    }
}

#[tine_interface::command]
pub(crate) async fn get_page_last_changed(
    path: String,
    current_text: String,
    state: crate::state::GraphContext<'_>,
) -> Result<Vec<imp::last_changed::BlockChanged>, String> {
    let slot = crate::state::slot_for_context(&state)?;
    crate::state::off_ui(move || {
        slot.block_dates
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .read_page_dates(&slot.root_key, &path, &current_text)
            .map(|blocks| blocks.as_ref().clone())
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn get_page_changes(
    page_key: String,
    path: String,
    current_text: String,
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<SeenChanges, String> {
    let slot = crate::state::slot_for_context(&state)?;
    crate::state::off_ui(move || {
        let Some(data) = crate::graph::checkpoint_app_data(&app) else {
            return Ok(SeenChanges::unavailable(
                "No app-data directory is available.",
            ));
        };
        // The same "Your name" the git writers read (ADR 0078 identity).
        imp::changes(
            &data,
            &slot.key,
            &slot.root_key,
            &page_key,
            &path,
            &current_text,
            &crate::settings::your_name(),
        )
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn mark_page_seen(
    page_key: String,
    path: String,
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<(), String> {
    let slot = crate::state::slot_for_context(&state)?;
    crate::state::off_ui(move || {
        let data =
            crate::graph::checkpoint_app_data(&app).ok_or("No app-data directory is available.")?;
        imp::mark(&data, &slot.key, &slot.root_key, Some((&page_key, &path)))
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn mark_graph_seen(
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<(), String> {
    let slot = crate::state::slot_for_context(&state)?;
    crate::state::off_ui(move || {
        let data =
            crate::graph::checkpoint_app_data(&app).ok_or("No app-data directory is available.")?;
        imp::mark(&data, &slot.key, &slot.root_key, None)
    })
    .await
}

/// Tine's own rename, merge or delete of a page drops that page's seen
/// override (D-20261017-SB1 call 6). Called on the blocking thread that ran
/// the operation, after it. The record is device-local and disposable: a
/// failure is logged and never fails or blocks the page operation.
pub(crate) fn page_gone(
    app: &tauri::AppHandle<impl tauri::Runtime>,
    slot: &crate::state::GraphSlot,
    name: Option<&str>,
    paths: &[&str],
) {
    let Some(data) = crate::graph::checkpoint_app_data(app) else {
        return;
    };
    let key = name.map(tine_names::page_key);
    let paths: Vec<Option<&str>> = if paths.is_empty() {
        vec![None]
    } else {
        paths.iter().map(|p| Some(*p)).collect()
    };
    for path in paths {
        if let Err(error) = imp::forget_page(
            &data,
            &slot.key,
            &slot.root_key,
            key.as_ref().map(tine_names::PageKey::as_str),
            path,
        ) {
            crate::debug::diag_private("seen-forget-page", error);
        }
    }
}

/// [`page_gone`] for a rename: the old name, and every file the rename moved.
pub(crate) fn page_renamed(
    app: &tauri::AppHandle<impl tauri::Runtime>,
    slot: &crate::state::GraphSlot,
    old: &str,
    report: &tine_ops::pages::RenameReport,
) {
    let moved: Vec<&str> = report
        .touched
        .iter()
        .filter(|page| page.moved)
        .map(|page| page.path.as_str())
        .collect();
    page_gone(app, slot, Some(old), &moved);
}

#[tine_interface::command]
pub(crate) async fn forget_seen_state(
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<(), String> {
    let slot = crate::state::slot_for_context(&state)?;
    crate::state::off_ui(move || {
        let data =
            crate::graph::checkpoint_app_data(&app).ok_or("No app-data directory is available.")?;
        imp::forget(&data, &slot.key, &slot.root_key)
    })
    .await
}

#[cfg(test)]
mod tests {
    /// D-20261017-SB1 call 6: Tine's own rename, merge and delete drop the
    /// page's seen record, after the operation and without failing it.
    #[test]
    fn seen_record_is_dropped_by_tine_rename_merge_and_delete() {
        let commands = concat!(
            include_str!("commands.rs"),
            include_str!("commands/file_merge.rs")
        );
        let rename = include_str!("commands/rename.rs");
        let pages = include_str!("page_commands.rs");
        let body = |source: &'static str, name: &str| {
            let start = source
                .find(&format!("pub(crate) async fn {name}("))
                .unwrap();
            let tail = &source[start..];
            &tail[..tail.find("\n}\n").unwrap()]
        };
        assert!(body(rename, "rename_page<R: tauri::Runtime>")
            .contains("crate::seen::page_renamed(&app, &slot"));
        let renamed = &include_str!("seen.rs")[include_str!("seen.rs")
            .find("pub(crate) fn page_renamed")
            .unwrap()..];
        assert!(
            renamed[..renamed.find("\n}\n").unwrap()].contains("page_gone(app, slot, Some(old)")
        );
        for name in [
            "merge_pages",
            "merge_duplicate_journal_day",
            "rename_file_to_page",
        ] {
            assert!(
                body(commands, name).contains("crate::seen::page_gone(&app, &slot"),
                "{name}"
            );
        }
        assert!(body(pages, "page_delete").contains("crate::seen::page_gone(&app, &slot"));
        let gone = &include_str!("seen.rs")[include_str!("seen.rs")
            .find("pub(crate) fn page_gone")
            .unwrap()..];
        let gone = &gone[..gone.find("\n}\n").unwrap()];
        assert!(
            gone.contains("diag_private") && !gone.contains('?'),
            "never fails the page operation"
        );
    }
}
