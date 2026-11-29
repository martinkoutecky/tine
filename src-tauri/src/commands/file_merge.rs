use super::rename::RewriteError;
use super::*;

/// Reconcile two graph-relative page files through the guarded merge path.
/// `save_first` is the user's explicit unchanged-save recovery step; failure
/// stops here, before the merge, while a successful save remains on disk.
#[tauri::command]
pub(crate) async fn merge_pages(
    src: String,
    dst: String,
    save_first: Option<String>,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), RewriteError> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        merge_files(&slot, &src, &dst, save_first.as_deref(), || {
            tine_graph_features::pages::merge_pages(
                &slot.store,
                slot.host_slot()?.running()?,
                &src,
                &dst,
            )
            .map_err(RewriteError::of)
        })
        .inspect(|()| crate::seen::page_gone(&app, &slot, None, &[src.as_str()]))
    })
    .await
    .map_err(|error| RewriteError::from(error.to_string()))?
}

/// Merge one stray of a duplicate journal day into the day's keeper through
/// the guarded merge path, refused (nothing written) when `canonical` does
/// not keep the day on disk when the merge is planned. `save_first` as in
/// [`merge_pages`].
#[tauri::command]
pub(crate) async fn merge_duplicate_journal_day(
    canonical: String,
    stray: String,
    save_first: Option<String>,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), RewriteError> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        merge_files(&slot, &stray, &canonical, save_first.as_deref(), || {
            tine_graph_features::conflicts::merge_duplicate_journal_day(
                &slot.store,
                slot.host_slot()?.running()?,
                &canonical,
                &stray,
            )
            .map_err(RewriteError::of)
        })
        .inspect(|()| crate::seen::page_gone(&app, &slot, None, &[stray.as_str()]))
    })
    .await
    .map_err(|error| RewriteError::from(error.to_string()))?
}

/// The one body around a window's whole-file merge of `src` into `dst`: the
/// history commit and the optional save first, then `merge`.
fn merge_files(
    slot: &crate::state::GraphSlot,
    src: &str,
    dst: &str,
    save_first: Option<&str>,
    merge: impl FnOnce() -> Result<(), RewriteError>,
) -> Result<(), RewriteError> {
    crate::git_settings::around(
        &slot.root_key,
        || format!("Merge \"{src}\" into \"{dst}\""),
        || {
            if let Some(path) = save_first {
                tine_graph_features::pages::save_page_unchanged(
                    &slot.store,
                    slot.host_slot()?.running()?,
                    path,
                )
                .map_err(RewriteError::of)?;
            }
            merge()
        },
    )
}
