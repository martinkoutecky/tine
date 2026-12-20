//! Orphan-asset safety inventory: parsed pages plus set-aside duplicate-day files (audit L8-03).
use super::*;
use std::io;

impl Snapshot {
    /// Carry the previous generation's set-aside files by the paths this
    /// publication changed: each changed path is set aside when it is named
    /// but holds no parsed page. Unset when the previous generation had none
    /// built, or its change list cannot describe the move (a whole-table
    /// replacement); the next orphan check builds it. Cost O(changed x log P).
    pub(super) fn carry_unparsed(&self, graph: &Graph, old: Option<&Snapshot>, changed: &[String]) {
        let Some((old, previous)) = old.and_then(|old| Some((old, old.unparsed.get()?))) else {
            return;
        };
        if changed.is_empty() && !self.graph.same_pages(&old.graph) {
            return;
        }
        let mut unparsed = Arc::clone(previous);
        for rel in changed {
            let path = graph.root.join(rel);
            let set_aside = self.names.physical().contains_path(&path)
                && !self.graph.asset_cache_covers(rel, &path);
            if set_aside != unparsed.contains_key(&path) {
                let map = Arc::make_mut(&mut unparsed);
                if set_aside {
                    map.insert(path, ());
                } else {
                    map.remove(&path);
                }
            }
        }
        let _ = self.unparsed.set(unparsed);
    }

    /// Named page files without a parsed page; one walk of the name table on
    /// a generation's first use. Cost O(P log P) then, O(1) after.
    fn unparsed(&self, graph: &Graph) -> &Arc<SharedMap<PathBuf, ()>> {
        let unparsed = self.unparsed.get_or_init(|| {
            Arc::new(
                self.names
                    .physical()
                    .all_paths()
                    .filter(|path| !self.graph.asset_cache_covers(&graph.rel_path(path), path))
                    .map(|path| (path.clone(), ()))
                    .collect(),
            )
        });
        #[cfg(test)]
        {
            // Oracle: the carried set is the full comparison's answer.
            let parsed: HashSet<_> = self
                .graph
                .physical_pages
                .iter()
                .filter(|(entry, _)| {
                    entry.kind != PageKind::Journal
                        || entry.date_key.is_none()
                        || self
                            .graph
                            .pages
                            .positions
                            .contains_key(entry.rel_path_str())
                })
                .map(|(entry, _)| &entry.path)
                .collect();
            let scanned: Vec<_> = (self.names.physical().all_paths())
                .filter(|path| !parsed.contains(*path))
                .cloned()
                .collect();
            let carried: Vec<_> = unparsed.iter().map(|(path, _)| path.clone()).collect();
            assert_eq!(
                carried, scanned,
                "set-aside file set drifted from a full comparison"
            );
        }
        unparsed
    }
}

impl Store {
    /// Asset references from every published physical page file, including
    /// duplicate-day journals omitted from queries: a file is referenced when
    /// [`tine_names::asset_refs::is_live`] finds it in the set. Waits for launch reconciliation.
    /// An unreadable or unanalyzable file fails the inventory, naming that file.
    /// No writes and nothing persisted; only set-aside files are read and
    /// parsed. Cost O(referenced names) plus those set-aside files' bytes,
    /// after a one-time O(P + B + text bytes) walk per session.
    pub fn referenced_assets(&self) -> io::Result<Arc<HashSet<String>>> {
        let view = self
            .view(crate::Purpose::Lookup)
            .map_err(crate::io_error::load_error)?;
        let mut names = self.set_aside_asset_refs(&view)?;
        names.extend(view.graph.asset_refs().names().cloned());
        Ok(Arc::new(names))
    }

    /// Build the latest view's asset index and set-aside file set if it
    /// inherited none, so the orphan check that follows under the writer
    /// finds them built. A publication captured while a build runs does not
    /// inherit it, so recheck the latest view, a bounded number of times
    /// (a save during every build would leave the check to build under the
    /// writer, as before this index). No file reads.
    pub(crate) fn warm_asset_refs(&self) {
        for _ in 0..3 {
            let Ok(view) = self.view(crate::Purpose::Lookup) else {
                return;
            };
            if view.graph.asset_refs_built() && view._snapshot.unparsed.get().is_some() {
                return;
            }
            view.graph.asset_refs();
            view._snapshot.unparsed(&self.graph);
        }
    }

    /// Asset references of the files set aside from `view`'s parsed pages,
    /// after refusing any unreadable file in the view or the live graph.
    fn set_aside_asset_refs(&self, view: &WholeGraph) -> io::Result<HashSet<String>> {
        // A quiet in-flux read is still an incomplete reference inventory.
        // Never use delayed automatic notices as proof that trash is safe.
        let current_failures = self.graph.unreadable_pages();
        if let Some((file, reason)) = current_failures
            .first()
            .or_else(|| view.unreadable_files().first())
        {
            return Err(io::Error::other(format!("{}: {reason}", file.as_str())));
        }
        let mut names = HashSet::new();
        for (path, _) in view._snapshot.unparsed(&self.graph).iter() {
            let id = PageId::from(self.graph.rel_path(path));
            let result = self
                .page_spot(&id)
                .map_err(|error| io::Error::other(format!("{error:?}")))
                .and_then(|(_, path)| crate::model::collect_file_asset_refs(&path, &mut names));
            result.map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", id.as_str()))
            })?;
        }
        Ok(names)
    }
}

impl Writing<'_> {
    // The orphan-trash guard holds this section through the check and the move.
    // A listing uses its captured view; the guard rechecks the latest view.
    /// Whether any published page file references asset `name`, as
    /// [`tine_names::asset_refs::is_live`] compares it. Cost O(log A) on
    /// the view's asset index plus the set-aside files' bytes; the index is
    /// built here only if no earlier reader warmed it.
    pub fn asset_referenced_in(&self, view: &WholeGraph, name: &str) -> io::Result<bool> {
        let set_aside = self.store.set_aside_asset_refs(view)?;
        Ok(tine_names::asset_refs::is_live(name, |name| {
            set_aside.contains(name) || view.graph.asset_refs().references(name)
        }))
    }
}
