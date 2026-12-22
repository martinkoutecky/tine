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
/// generation, later cold saves take priority, `retained` keeps at most one
/// latest non-positional document per path with no installed row (excluded,
/// retired, or released while excluded) until a new row installs, and
/// `forgotten` records cold-deleted paths so `previous` cannot resurrect them.
#[derive(Clone, Default)]
pub(super) struct RebuildIds {
    pub(super) previous: Option<Arc<Pages>>,
    pub(super) pending: SharedMap<PathBuf, Arc<Document>>,
    pub(super) retained: SharedMap<PathBuf, Arc<Document>>,
    pub(super) forgotten: HashSet<PathBuf>,
}

impl RebuildIds {
    fn reference(&self, path: &Path, rel: &str) -> Option<&Arc<Document>> {
        self.pending
            .get(path)
            .or_else(|| {
                if self.forgotten.contains(path) {
                    return None;
                }
                let pages = self.previous.as_ref()?;
                let slot = *pages.positions.get(rel)?;
                Some(&pages.get(slot)?.1)
            })
            .or_else(|| self.retained.get(path))
    }
}

/// Whether any block in `doc` carries a runtime id different from the
/// positional id a fresh parse at `rel` would assign.
pub(in crate::model) fn non_positional(rel: &str, doc: &Document) -> bool {
    !tine_index::projection::visit_doc_runtime_ids(&doc.roots, rel, |block, id| {
        block.uuid.as_uuid() == Some(id)
    })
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

    /// A cache was installed: the moves before it concern no build, keeping
    /// only non-positional identity references for omitted paths.
    pub(super) fn install_cold_moves(
        &self,
        retained: SharedMap<PathBuf, Arc<Document>>,
    ) -> ColdMoves {
        let next = ColdMoves {
            ids: RebuildIds {
                retained,
                ..Default::default()
            },
            ..Default::default()
        };
        std::mem::replace(&mut *self.derived.cold_moves.lock().unwrap(), next)
    }

    pub(super) fn retain_non_positional(&self, path: &Path, doc: &Arc<Document>) {
        if non_positional(&self.rel_path(path), doc) {
            let mut gap = self.derived.cold_moves.lock().unwrap();
            gap.ids.retained.insert(path.to_path_buf(), Arc::clone(doc));
        }
    }

    pub(super) fn forget_retained(&self, path: &Path) {
        let mut gap = self.derived.cold_moves.lock().unwrap();
        if !gap.ids.retained.is_empty() {
            gap.ids.retained.remove(path);
        }
    }

    pub(super) fn forget_identity(&self, path: &Path) {
        let mut gap = self.derived.cold_moves.lock().unwrap();
        gap.ids.pending.remove(path);
        gap.ids.retained.remove(path);
        if gap.ids.previous.is_some() {
            gap.ids.forgotten.insert(path.to_path_buf());
        }
    }

    /// Take the identity reference before the hold can withhold the row.
    /// Only an installed row can supply reusable observations.
    pub(super) fn hold_document(&self, path: &Path) -> Option<HeldDocument> {
        let guard = self.derived.cache.read().unwrap();
        if let Some(pages) = guard.pages.as_deref() {
            if let Some((entry, doc, disk)) = self.observation(pages, path) {
                return Some(HeldDocument {
                    doc,
                    claim: Some((entry, disk)),
                });
            }
            let gap = self.derived.cold_moves.lock().unwrap();
            let doc = gap.ids.retained.get(path)?.clone();
            return Some(HeldDocument { doc, claim: None });
        }
        let gap = self.derived.cold_moves.lock().unwrap();
        let doc = gap.ids.reference(path, &self.rel_path(path))?.clone();
        Some(HeldDocument { doc, claim: None })
    }

    /// The cache and its gap must be observed under the same lock. A cold
    /// reconcile still reports None so the launch pass rechecks the path.
    pub(crate) fn kept_row(&self, path: &Path, parsed: &mut Document) -> Option<bool> {
        let guard = self.derived.cache.read().unwrap();
        if let Some(pages) = guard.pages.as_ref() {
            let slot = self.cached_page_index_for_path(pages, path);
            if let Some((_, doc)) = slot.and_then(|i| pages.get(i)) {
                return Some(keep_ids(parsed, Some(&**doc)));
            }
            if let Some(key) = self.held_key(path) {
                return Some(keep_ids(parsed, self.held.document(&key).as_deref()));
            }
            let gap = self.derived.cold_moves.lock().unwrap();
            return Some(keep_ids(
                parsed,
                gap.ids.retained.get(path).map(AsRef::as_ref),
            ));
        }
        if let Some(key) = self.held_key(path) {
            keep_ids(parsed, self.held.document(&key).as_deref());
            return None;
        }
        let gap = self.derived.cold_moves.lock().unwrap();
        let reference = gap.ids.reference(path, &self.rel_path(path));
        keep_ids(parsed, reference.map(AsRef::as_ref));
        None
    }

    /// Off the install lock. Rebind held evidence to the newly parsed Arcs and
    /// carry omitted non-positional paths forward so the previous generation
    /// can be dropped on a successful install.
    pub(super) fn rebuild_ids(
        &self,
        disk: &mut [Row],
        kept: &[bool],
        owners: &[Owned],
    ) -> (
        HashMap<String, HeldDocument>,
        SharedMap<PathBuf, Arc<Document>>,
    ) {
        let mut ids = self.derived.cold_moves.lock().unwrap().ids.clone();
        if let Some(previous) = self.peek_pages() {
            ids.previous = Some(previous);
        }
        let has_ids = ids.previous.is_some() || !ids.pending.is_empty() || !ids.retained.is_empty();
        if has_ids {
            for (entry, doc, _) in disk.iter_mut() {
                if let Some(reference) = ids.reference(&entry.path, entry.rel_path_str()) {
                    keep_ids(Arc::make_mut(doc), Some(reference));
                }
            }
        }
        // A hold without bytes has no row in either half of the build; a
        // published hold whose row was withheld keeps its prior reference.
        let keys = self.held.keys.read().unwrap();
        let unpublished = keys
            .iter()
            .filter(|(_, indexed)| indexed.is_none())
            .filter_map(|(key, _)| Some((key, self.held.document(key)?)));
        let published = owners.iter().filter_map(|owner| {
            let doc = owner
                .row
                .as_ref()
                .map(|(_, doc, _)| Arc::clone(doc))
                .or_else(|| self.held.document(&owner.key))?;
            Some((&owner.key, doc))
        });
        let references: HashMap<String, HeldDocument> = unpublished
            .chain(published)
            .map(|(key, doc)| (key.clone(), HeldDocument { doc, claim: None }))
            .collect();
        let mut retained = ids.retained;
        if has_ids {
            let spellings = self.held.spellings();
            let held_paths: Vec<PathBuf> = references
                .keys()
                .map(|k| self.root.join(spellings.spelling(k)))
                .collect();
            let live: HashSet<&Path> = disk
                .iter()
                .enumerate()
                .filter(|(at, _)| kept.get(*at) != Some(&false))
                .map(|(_, (e, _, _))| e.path.as_path())
                .chain(
                    owners
                        .iter()
                        .filter_map(|o| Some(o.row.as_ref()?.0.path.as_path())),
                )
                .chain(held_paths.iter().map(PathBuf::as_path))
                .collect();
            let mut carry = |path: &Path, rel: &str, doc: &Arc<Document>| {
                if !live.contains(path) && non_positional(rel, doc) {
                    retained.insert(path.to_path_buf(), Arc::clone(doc));
                }
            };
            if let Some(prev) = &ids.previous {
                prev.iter()
                    .filter(|(e, _)| !ids.forgotten.contains(&e.path))
                    .for_each(|(e, d)| carry(&e.path, e.rel_path_str(), d));
            }
            ids.pending
                .iter()
                .for_each(|(p, d)| carry(p, &self.rel_path(p), d));
            if !retained.is_empty() {
                live.into_iter().for_each(|p| {
                    retained.remove(p);
                });
            }
        }
        (references, retained)
    }
}
