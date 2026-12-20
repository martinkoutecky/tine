//! The cold-move ledger (BqbeQ): each `cache_gen` move made while no cache
//! is installed, with the paths whose rows it moved. A build that read the
//! files before such moves re-derives just those paths instead of being
//! discarded (`launch_patch.rs`). A move that names no paths is never
//! recorded, nor is any move made elsewhere (a discarded cache, an install):
//! the gap it leaves in the ledger makes the build decline, as every move
//! did before. A child of `derived.rs`, so the derived state stays private.

use super::*;
use std::collections::BTreeMap;

/// Moves kept before the ledger starts over (a store whose cache is never
/// installed, after a failed load); a forgotten move only costs a decline.
const KEPT_MOVES: usize = 4096;

/// Per generation a recorded move left, the paths it moved.
#[derive(Default)]
pub(super) struct ColdMoves {
    paths: BTreeMap<u64, Vec<PathBuf>>,
    pub(super) ids: RebuildIds,
}

/// Identity evidence only. A second invalidation keeps the last installed
/// generation, and later cold saves take priority until a build succeeds.
#[derive(Clone, Default)]
pub(super) struct RebuildIds {
    pub(super) previous: Option<Arc<Pages>>,
    pub(super) pending: SharedMap<PathBuf, Arc<Document>>,
}

impl RebuildIds {
    fn reference(&self, path: &Path, rel: &str) -> Option<&Arc<Document>> {
        self.pending.get(path).or_else(|| {
            let pages = self.previous.as_ref()?;
            let slot = *pages.positions.get(rel)?;
            Some(&pages.get(slot)?.1)
        })
    }
}

impl Graph {
    /// Move `cache_gen` for `paths`, recorded when `cold` (no cache is
    /// installed: the caller holds the cache lock or reads it as `None`).
    /// Returns the generation before the move.
    pub(super) fn move_generation(&self, cold: bool, paths: &[&Path]) -> u64 {
        let mut ledger = self.derived.cold_moves.lock().unwrap();
        let before = self.cache_gen.fetch_add(1, Ordering::Release);
        if cold && !paths.is_empty() {
            if ledger.paths.len() >= KEPT_MOVES {
                ledger.paths.clear();
            }
            let paths = paths.iter().map(|path| path.to_path_buf()).collect();
            ledger.paths.insert(before, paths);
        }
        before
    }

    /// The current generation and every path the moves since `from` named;
    /// None when one of those moves is not in the ledger.
    pub(crate) fn cold_moves_since(&self, from: u64) -> Option<(u64, BTreeSet<PathBuf>)> {
        let ledger = self.derived.cold_moves.lock().unwrap();
        let now = self.cache_gen.load(Ordering::Acquire);
        let mut paths = BTreeSet::new();
        for gen in from..now {
            paths.extend(ledger.paths.get(&gen)?.iter().cloned());
        }
        Some((now, paths))
    }

    /// A cache was installed: the moves before it concern no build.
    pub(super) fn forget_cold_moves(&self) -> ColdMoves {
        std::mem::take(&mut *self.derived.cold_moves.lock().unwrap())
    }

    pub(super) fn keep_owner_ids(&self, key: &str, doc: &mut Document, saved: Option<&Document>) {
        if saved.is_some() {
            keep_ids(doc, saved);
        } else {
            keep_ids(doc, self.held.document(key).as_deref());
        }
    }

    /// Take the identity reference before the hold can withhold the row.
    /// Only an installed row can supply reusable observations.
    pub(super) fn hold_document(&self, path: &Path) -> Option<HeldDocument> {
        let guard = self.derived.cache.read().unwrap();
        if let Some(pages) = guard.as_deref() {
            let slot = self.cached_page_index_for_path(pages, path)?;
            let (entry, doc) = pages.get(slot)?.clone();
            let rev = self.derived.disk_revs.read().unwrap().get(path)?.clone();
            let anchored = self.derived.vcs_anchored.read().unwrap().contains(path);
            let disk = DiskObs { rev, anchored };
            return Some(HeldDocument {
                doc,
                claim: Some((entry, disk)),
            });
        }
        let gap = self.derived.cold_moves.lock().unwrap();
        let doc = gap.ids.reference(path, &self.rel_path(path))?.clone();
        Some(HeldDocument { doc, claim: None })
    }

    /// Identity reference for `path` from the installed cache or its cold gap,
    /// observed under the cache lock. Identity only; never expose retired content.
    pub(in crate::model) fn kept_doc(&self, path: &Path) -> Option<Arc<Document>> {
        let guard = self.derived.cache.read().unwrap();
        if let Some(pages) = guard.as_ref() {
            let slot = self.cached_page_index_for_path(pages, path);
            return slot
                .and_then(|i| pages.get(i))
                .map(|(_, doc)| Arc::clone(doc));
        }
        let gap = self.derived.cold_moves.lock().unwrap();
        gap.ids.reference(path, &self.rel_path(path)).cloned()
    }

    /// The cache and its gap must be observed under the same lock. A cold
    /// reconcile still reports None so the launch pass rechecks the path.
    pub(in crate::model) fn kept_row(&self, path: &Path, parsed: &mut Document) {
        keep_ids(parsed, self.kept_doc(path).as_deref());
    }

    /// Off the install lock. Rebind held evidence to the newly parsed Arcs,
    /// so the previous generation can be dropped on a successful install.
    pub(super) fn rebuild_ids(
        &self,
        disk: &mut [(PageEntry, Document, DiskObs)],
        owners: &[Owned],
    ) -> HashMap<String, HeldDocument> {
        let mut ids = self.derived.cold_moves.lock().unwrap().ids.clone();
        if let Some(previous) = self.peek_pages() {
            ids.previous = Some(previous);
        }
        if ids.previous.is_some() || !ids.pending.is_empty() {
            for (entry, doc, _) in disk {
                if let Some(reference) = ids.reference(&entry.path, entry.rel_path_str()) {
                    keep_ids(doc, Some(reference));
                }
            }
        }
        // A hold without bytes has no row in either half of the build.
        let keys = self.held.keys.read().unwrap();
        let unpublished = keys
            .iter()
            .filter(|(_, indexed)| indexed.is_none())
            .filter_map(|(key, _)| Some((key, self.held.document(key)?)));
        let published = owners
            .iter()
            .filter_map(|owner| Some((&owner.key, Arc::clone(&owner.row.as_ref()?.1))));
        unpublished
            .chain(published)
            .map(|(key, doc)| (key.clone(), HeldDocument { doc, claim: None }))
            .collect()
    }
}
