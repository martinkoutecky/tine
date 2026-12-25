//! On-demand discovery and removal of snapshots at earlier graph locations.
use super::*;

/// On demand only. An archive's recorded root, rather than a basename guess,
/// authorizes each old namespace, and the register that no graph in reach has
/// it; sealed bytes remain untouched.
pub(super) fn old_backup_roots(
    backups: &std::path::Path,
    settings: &serde_json::Value,
    graph: &GraphKey,
) -> Vec<(String, String)> {
    let current = graph.backups();
    let label = current
        .rsplit_once('-')
        .map(|(label, _)| label)
        .unwrap_or("");
    let Ok(entries) = std::fs::read_dir(backups) else {
        return vec![];
    };
    let keys: std::collections::BTreeSet<_> = entries
        .flatten()
        .filter_map(|entry| {
            if !entry.file_type().ok()?.is_dir() {
                return None;
            }
            let name = entry.file_name().into_string().ok()?;
            let key = name.strip_suffix(".zips").unwrap_or(&name);
            let (old_label, hash) = key.rsplit_once('-')?;
            (key != current
                && old_label == label
                && hash.len() == 32
                && hash.bytes().all(|c| c.is_ascii_hexdigit()))
            .then(|| key.to_owned())
        })
        .collect();
    keys.into_iter()
        .filter_map(|key| {
            let base = backups.join(&key);
            let scanned = scan(&base, &zip_base(&base)).ok()?;
            let latest = scanned.records.last()?;
            let old = match latest.namespace {
                naming::Namespace::Zip => zip_listing(&latest.path).ok()?.root,
                naming::Namespace::Legacy => read_manifest(&latest.path)?.root,
            };
            let owner =
                register::entries(settings, Some(&old)).find(|graph| graph.key().backups() == key);
            owner?.is_gone().then_some((key, old))
        })
        .collect()
}

/// Revalidate the selected old namespace at every destructive action. The
/// wire id is not a path and cannot nominate a live graph or another label.
pub(super) fn old_backup_selection<'a>(
    backups: &std::path::Path,
    settings: &serde_json::Value,
    graph: &GraphKey,
    id: &'a str,
) -> Result<(PathBuf, String, &'a str), String> {
    let rest = id.strip_prefix("old:").ok_or("invalid old backup id")?;
    let (key, snapshot) = rest.split_once(':').ok_or("invalid old backup id")?;
    let (_, old) = old_backup_roots(backups, settings, graph)
        .into_iter()
        .find(|(candidate, _)| candidate == key)
        .ok_or("old backup location is no longer available")?;
    Ok((backups.join(key), old, snapshot))
}

#[tine_interface::command]
pub(crate) async fn delete_old_backups(
    id: String,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        let base = backup_base(&app, &slot.key).ok_or("no app-data dir")?;
        let selected = || {
            let settings = crate::settings::read_settings_value(&app).unwrap_or_default();
            old_backup_selection(base.parent().unwrap(), &settings, &slot.key, &id)
        };
        delete_old_snapshots(&selected()?.0, || selected().is_ok())
    })
    .await
}

pub(super) fn delete_old_snapshots(
    base: &std::path::Path,
    still_old: impl FnOnce() -> bool,
) -> Result<(), String> {
    restore::under_namespace_lock(base, || {
        if !still_old() {
            return Err("old backup location is available again; reopen Backups".into());
        }
        let scanned = scan(&base, &zip_base(&base)).map_err(|e| e.to_string())?;
        for record in scanned.records {
            match record.namespace {
                naming::Namespace::Zip => std::fs::remove_file(record.path),
                naming::Namespace::Legacy => std::fs::remove_dir_all(record.path),
            }
            .map_err(|e| e.to_string())?;
        }
        // Keep the lock inode: waiters may already have it open.
        tine_files::directory_durability::sync_private_directory(&zip_base(&base))
            .map_err(|e| e.to_string())?;
        if base.exists() {
            tine_files::directory_durability::sync_private_directory(&base)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}
