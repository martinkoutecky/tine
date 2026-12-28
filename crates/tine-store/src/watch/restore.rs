//! The restore baseline: what a graph restore compares before and after
//! (`Store` restore), hashing every graph file, asset sidecar and the config.

use std::fs;

use super::{byte_change, collect_with_revs, stamp, Core, RestoreBaseline, WatchHandle};
use crate::store::{LoadStatus, Origin};

fn collect_restore(core: &Core) -> RestoreBaseline {
    let mut files = collect_with_revs(&core.graph.root, &core.graph.current_config());
    let assets = core.graph.assets_path();
    let mut stack = vec![assets.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if tine_files::asset_watch::in_restore_recovery(
                    path.strip_prefix(&assets).unwrap_or(&path),
                ) {
                    continue;
                }
                stack.push(path);
            } else if kind.is_file() && tine_names::file_kind::is_asset_sidecar_path(&path) {
                if let Some(value) = stamp(&path) {
                    files.insert(path, value);
                }
            }
        }
    }
    files.extend(core.config_entry());
    files
}

impl WatchHandle {
    pub(crate) fn restore_baseline(&self) -> RestoreBaseline {
        collect_restore(&self.core)
    }

    /// Publish what changed since `before`; also gives what it observed.
    pub(crate) fn publish_restore(
        &self,
        before: &RestoreBaseline,
    ) -> (crate::store::GraphRev, RestoreBaseline) {
        let now = collect_restore(&self.core);
        let mut paths: Vec<_> = before.keys().chain(now.keys()).cloned().collect();
        paths.sort();
        paths.dedup();
        let mut files = Vec::new();
        let mut config_changed = false;
        for path in paths {
            let Some((kind, rev)) = byte_change(before.get(&path), now.get(&path)) else {
                continue;
            };
            config_changed |= self.core.restore_config(&path, rev.as_ref());
            if let Some(id) = self.core.file_id(&path) {
                if id.as_str().starts_with("assets/") {
                    self.core.assets.note_own(&path);
                }
                files.push((id, kind, rev));
            }
        }
        let observed = tine_base::clock::system_now();
        let baseline = collect_with_revs(&self.core.graph.root, &self.core.graph.current_config());
        // The restore's complete observation supersedes pre-restore read
        // uncertainty. Keep failures only where this observation still could
        // not read the file; rebuilt page parsing reports invalid content.
        let read_again = |path: &std::path::Path| match baseline.get(path) {
            Some(value) => value.rev.is_some(),
            // An omitted path can also be behind an unreadable directory.
            // Only confirmed absence retires that uncertainty.
            None => fs::symlink_metadata(path)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),
        };
        let mut read_state_changed = false;
        for path in self.core.graph.unsettled_read_paths() {
            if read_again(&path) {
                self.core.graph.note_unsettled_read(&path, None);
                read_state_changed = true;
            }
        }
        let mut refusals = self.core.read_refusals.lock().unwrap();
        let mut errors = self.core.unreadable_dirs.lock().unwrap();
        refusals.retain(|path, _| {
            if read_again(path) {
                errors.remove(path);
                read_state_changed = true;
                false
            } else {
                true
            }
        });
        drop(errors);
        drop(refusals);
        if read_state_changed {
            // Hashing proves byte identity, not parseability. Even a restore
            // of identical bytes must replace the old last-good/error view
            // before its previous uncertainty can stop guarding asset trash.
            self.core.graph.invalidate_cache();
        }
        *self.core.racy.lock().unwrap() = baseline
            .iter()
            .filter(|(_, value)| value.racy_at(observed))
            .map(|(path, _)| path.clone())
            .collect();
        *self.core.snapshot.lock().unwrap() = baseline;
        let rev = if files.is_empty() && !config_changed && !read_state_changed {
            self.core.changes.rev()
        } else if matches!(
            *self.core.load.status.lock().unwrap(),
            LoadStatus::Failed(_)
        ) {
            *self.core.journal_ids.lock().unwrap() = tine_names::DayIndex::from_entries(
                &self.core.graph.current_config().journals_dir,
                self.core.graph.list_pages_shared().as_ref(),
                false,
            );
            self.core.changes.rev()
        } else {
            self.core
                .changes
                .publish_rebuilt(Origin::Own, files, config_changed)
        };
        (rev, now)
    }
}
