//! On-demand discovery and removal of snapshots at earlier graph locations.
use super::*;

/// Backups the open graph does not use, and may be offered.
#[derive(Debug, PartialEq)]
pub(super) struct OldBackups {
    /// The key they are kept under.
    pub(super) graph: GraphKey,
    /// The folder of their graph, which is gone; or the open graph's own.
    pub(super) called: String,
    /// The user took that graph off the list of graphs.
    pub(super) deletable: bool,
}

/// On demand only. An archive's recorded root, rather than a basename guess,
/// authorizes each old namespace, and the register that they may be offered to `graph`,
/// in `folder` ([`tine_owner::register::Entry::is_offered`]); sealed bytes remain untouched.
pub(super) fn old_backup_roots(
    backups: &std::path::Path,
    settings: &serde_json::Value,
    graph: &GraphKey,
    folder: &Folder,
) -> Vec<OldBackups> {
    let current = graph.backups();
    // A Tine that could not ask the register named them by the folder's path.
    let by_path = folder.graph(&serde_json::Value::Null).0.backups();
    let labels = [&current, &by_path].map(|name| name.rsplit_once('-').map(|(label, _)| label));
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
            // A graph with this folder's id can have had another name.
            let known = || GraphKey::whose(settings, &[], |of| of.backups() == key);
            let same = || known().is_some_and(|(_, of)| of.id.is_some() && of.id == folder.id);
            (key != current
                && (labels.contains(&Some(old_label)) || same())
                && hash.len() == 32
                && hash.bytes().all(|c| c.is_ascii_hexdigit()))
            .then(|| key.to_owned())
        })
        .collect();
    keys.into_iter()
        .filter_map(|name| {
            let base = backups.join(&name);
            let scanned = scan(&base, &zip_base(&base)).ok()?;
            let latest = scanned.records.last()?;
            let root = match latest.namespace {
                naming::Namespace::Zip => zip_listing(&latest.path).ok()?.root,
                naming::Namespace::Legacy => read_manifest(&latest.path)?.root,
            };
            let folders = [folder.place.as_str(), root.as_str()];
            let owner = GraphKey::whose(settings, &folders, |key| key.backups() == name);
            let (graph, owner) = owner.filter(|(_, owner)| owner.is_offered(folder))?;
            Some(OldBackups {
                graph,
                called: owner.called(),
                deletable: owner.is_given_up(settings),
            })
        })
        .collect()
}

/// Revalidate the selected old namespace at every destructive action. The
/// wire id is not a path and cannot nominate a live graph or another label.
pub(super) fn old_backup_selection<'a>(
    backups: &std::path::Path,
    settings: &serde_json::Value,
    graph: &GraphKey,
    folder: &Folder,
    id: &'a str,
) -> Result<(OldBackups, &'a str), String> {
    let rest = id.strip_prefix("old:").ok_or("invalid old backup id")?;
    let (key, snapshot) = rest.split_once(':').ok_or("invalid old backup id")?;
    let old = old_backup_roots(backups, settings, graph, folder)
        .into_iter()
        .find(|old| old.graph.backups() == key)
        .ok_or("old backup location is no longer available")?;
    Ok((old, snapshot))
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
        let (backups, folder) = (base.parent().unwrap(), Folder::read(&slot.root_key));
        let selected = || {
            let settings = crate::settings::read_register(&app)?;
            let (old, _) = old_backup_selection(backups, &settings, &slot.key, &folder, &id)?;
            let refused = "the graph of these backups is still in the list of graphs";
            old.deletable
                .then(|| old.graph.backups())
                .ok_or(refused.to_owned())
        };
        delete_old_snapshots(&backups.join(selected()?), || selected().is_ok())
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
