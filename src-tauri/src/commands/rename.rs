//! The page rename commands: the rename dialog's question (`rename_offer`)
//! and the rename itself (`rename_page`), both answered by
//! `tine_ops::pages` (one planner; the window never re-derives a
//! rename rule). Split out of `commands.rs` along this seam (CM step 2
//! batch 12, PARITY-CAMPAIGN §3).
use super::*;
#[path = "rewrite_error.rs"]
pub(crate) mod rewrite_error;
pub(super) use rewrite_error::RewriteError;

/// What renaming `old` to `new` asks of the user (the rename dialog's
/// question): a plain rename, a merge into the page holding `new`, the M-Q5
/// three-way choice when `new` is only an alias, or a refusal with its reason.
/// The rename's own planner answers (`pages::rename_offer`); the window never
/// re-derives it. Read-only.
#[tine_interface::command]
pub(crate) async fn rename_offer(
    old: String,
    new: String,
    expected_path: Option<String>,
    state: GraphContext<'_>,
) -> Result<tine_ops::pages::RenameOffer, RewriteError> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        window_offer(&slot.store, &old, &new, expected_path.as_deref())
    })
    .await
    .map_err(|error| RewriteError::from(error.to_string()))?
}

fn window_offer(
    store: &tine_store::Store,
    old: &str,
    new: &str,
    expected_path: Option<&str>,
) -> Result<tine_ops::pages::RenameOffer, RewriteError> {
    tine_ops::pages::rename_offer(store, old, new, expected_path).map_err(RewriteError::of)
}

/// Rename `old` to `new`. `merge_into`: the user confirmed a merge into that
/// page file (model r6 O3: confirm or cancel are the only answers).
/// `save_first`: explicitly save this exact page normally before the request;
/// failure stops the sequence. Cost: that one save, then the existing rename.
#[tine_interface::command]
pub(crate) async fn rename_page<R: tauri::Runtime>(
    old: String,
    new: String,
    expected_path: Option<String>,
    merge_into: Option<String>,
    unsaved_paths: Option<Vec<String>>,
    save_first: Option<String>,
    unsaved_keys: Option<Vec<String>>,
    app: tauri::AppHandle<R>,
    state: GraphContext<'_, R>,
) -> Result<tine_ops::pages::RenameReport, RewriteError> {
    let slot = slot_for_context(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        // A rename is the page host's (STEP3 §7): a revoked slot is the
        // stale-binding refusal, an off one refuses with no write. One
        // statement-temporary guard (A-K3, `host_slot_guard_tests.rs`).
        // On a git graph that autocommits, bracketed by commits (ADR 0078).
        crate::git_settings::around(
            &slot.root_key,
            || match &merge_into {
                Some(_) => format!("Merge page \"{old}\" into \"{new}\""),
                None => format!("Rename page \"{old}\" to \"{new}\""),
            },
            || {
                use tine_ops::pages::RenameChoice;
                if let Some(path) = save_first.as_deref() {
                    tine_ops::pages::save_page_unchanged(
                        &slot.store,
                        slot.host_slot()?.running()?,
                        path,
                    )
                    .map_err(RewriteError::of)?;
                }
                let choice = match merge_into.as_deref() {
                    Some(into) => RenameChoice::MergeInto(into),
                    None => RenameChoice::Rename,
                };
                window_answer(tine_ops::pages::rename_page_as(
                    &slot.store,
                    slot.host_slot()?.running()?,
                    &old,
                    &new,
                    expected_path.as_deref(),
                    choice,
                    unsaved_paths.as_deref().unwrap_or_default(),
                    unsaved_keys.as_deref().unwrap_or_default(),
                ))
            },
        )
        .inspect(|report| crate::seen::page_renamed(&app, &slot, &old, report))
    })
    .await
    .map_err(|error| RewriteError::from(error.to_string()))?
}

/// What the window is told about the rename `rename_page` ran. Page files
/// moved and the config.edn write then failed: the rename happened, so the
/// window gets the applied report with the cause in `config_skipped`, refreshes
/// and says that home and favorites did not follow, never "Rename failed"
/// (`RenameReport::with_config_failure`). Named refusals remain typed data;
/// ordinary I/O failures retain their existing wire messages.
fn window_answer(
    answer: std::io::Result<tine_ops::pages::RenameReport>,
) -> Result<tine_ops::pages::RenameReport, RewriteError> {
    answer
        .or_else(|e| tine_ops::pages::RenameReport::with_config_failure(&e).ok_or(e))
        .map_err(RewriteError::of)
}

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;
