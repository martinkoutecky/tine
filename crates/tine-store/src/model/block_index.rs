//! The snapshot block index. The case of an id does not count.
use super::*;
use tine_text::authored::AuthoredId;

/// One key of [`SnapshotBlockIndex`]: binary when its text is a canonical UUID.
#[derive(Clone, Copy)]
pub(super) enum BlockKey<'a> {
    Uuid(u128),
    Text(&'a str),
}

impl<'a> BlockKey<'a> {
    pub(super) fn of(id: &'a str) -> Self {
        SnapshotBlockIndex::compact_uuid(id).map_or(Self::Text(id), Self::Uuid)
    }
}

impl PartialEq<&str> for BlockKey<'_> {
    fn eq(&self, other: &&str) -> bool {
        match (self, BlockKey::of(other)) {
            (Self::Uuid(a), BlockKey::Uuid(b)) => *a == b,
            (Self::Text(a), BlockKey::Text(b)) => AuthoredId::folded(a) == AuthoredId::folded(b),
            _ => false,
        }
    }
}

/// Block id (runtime uuid or persisted `id::`) → the pages that hold it.
/// Exact for the pages it was captured against: a full build walks every
/// page, and each publication swaps a changed path's previous ids for its
/// current ones, so an id the index lacks is held by no page (I-13: a lookup
/// never needs a whole-graph scan). Slots are `Pages` slots, which never move
/// for a live path, are never reused, and ascend in page order. This rests on
/// the same publication delta (`changed_paths` names every path whose
/// document changed) that the reference and explicit indexes rest on.
#[derive(Clone)]
pub(super) struct SnapshotBlockIndex {
    pub(super) uuids: inline_map::InlineMap<u128, BlockOwners>,
    pub(super) uuid_overlay: inline_map::InlineMap<u128, Option<BlockOwners>>,
    pub(super) base: Arc<SharedMap<String, BlockOwners>>,
    /// Ids changed since the last fold; `None`: no page holds it any more.
    pub(super) overlay: Arc<SharedMap<String, Option<BlockOwners>>>,
}

impl SnapshotBlockIndex {
    // Persistent roots share untouched ids; folding N/8 changed ids into the
    // base updates those tree paths without copying all N base entries.

    pub(super) fn for_each_block_id<'a>(doc: &'a Document, mut visit: impl FnMut(BlockKey<'a>)) {
        pub(super) fn walk<'a>(blocks: &'a [DocBlock], visit: &mut dyn FnMut(BlockKey<'a>)) {
            for block in blocks {
                if let Some(id) = block.uuid.as_uuid() {
                    visit(BlockKey::Uuid(id.as_u128()));
                } else if let Some(id) = block.uuid.unpacked_text() {
                    visit(BlockKey::of(id));
                }
                if let Some(id) = tine_text::authored::AuthoredId::of_doc_block(block) {
                    visit(BlockKey::of(id.as_str()));
                }
                walk(&block.children, visit);
            }
        }
        walk(&doc.roots, &mut visit);
    }

    #[cfg(test)]
    pub(super) fn block_ids(doc: &Document) -> std::collections::HashSet<String> {
        let mut ids = std::collections::HashSet::new();
        Self::for_each_block_id(doc, |id| {
            ids.insert(match id {
                BlockKey::Uuid(id) => uuid::Uuid::from_u128(id).to_string(),
                BlockKey::Text(id) => id.to_owned(),
            });
        });
        ids
    }

    pub(super) fn fold_limit(&self) -> usize {
        (self.len() / 8).max(1)
    }

    pub(super) fn len(&self) -> usize {
        self.uuids.len() + self.base.len()
    }

    // UUID parsing alone would collapse simple and URN spellings, which name
    // no block.
    pub(super) fn compact_uuid(id: &str) -> Option<u128> {
        if id.len() != 36 {
            return None;
        }
        uuid::Uuid::try_parse(id).ok().map(|id| id.as_u128())
    }

    pub(super) fn rows(&self) -> impl Iterator<Item = (String, &BlockOwners)> {
        let uuids = self
            .uuids
            .iter()
            .filter(|(id, _)| self.uuid_overlay.get(id).is_none())
            .chain(
                self.uuid_overlay
                    .iter()
                    .filter_map(|(id, owners)| owners.as_ref().map(|owners| (id, owners))),
            )
            .map(|(id, owners)| (uuid::Uuid::from_u128(*id).to_string(), owners));
        let strings = self
            .base
            .iter()
            .filter(|(id, _)| self.overlay.get(*id).is_none())
            .chain(
                self.overlay
                    .iter()
                    .filter_map(|(id, owners)| owners.as_ref().map(|owners| (id, owners))),
            )
            .map(|(id, owners)| (id.clone(), owners));
        uuids.chain(strings)
    }

    pub(super) fn owners(&self, id: &str) -> Option<&BlockOwners> {
        self.owners_of(BlockKey::of(id))
    }

    fn owners_of(&self, id: BlockKey<'_>) -> Option<&BlockOwners> {
        match id {
            BlockKey::Uuid(id) => match self.uuid_overlay.get(&id) {
                Some(changed) => changed.as_ref(),
                None => self.uuids.get(&id),
            },
            BlockKey::Text(id) => {
                let key = AuthoredId::folded(id);
                match self.overlay.get(&key) {
                    Some(changed) => changed.as_ref(),
                    None => self.base.get(&key),
                }
            }
        }
    }

    /// Apply `change` to `id`'s ascending owner slots, recording only a change.
    pub(super) fn edit(&mut self, id: BlockKey<'_>, change: impl FnOnce(&mut Vec<usize>)) {
        let prior = self.owners_of(id);
        let mut slots = prior.map_or_else(Vec::new, |owners| owners.slots().to_vec());
        change(&mut slots);
        let next = BlockOwners::from_slots(slots);
        if next.as_ref() != prior {
            match id {
                BlockKey::Uuid(id) => self.uuid_overlay.insert(id, next),
                BlockKey::Text(id) => {
                    Arc::make_mut(&mut self.overlay).insert(AuthoredId::folded(id), next);
                }
            }
        }
    }

    /// Full build over `pages`, or `old` carried across a publication that
    /// changed `changed_paths`: one cold sort, changed blocks' tree paths live.
    pub(super) fn capture(
        old: Option<(&Self, &Arc<Pages>)>,
        pages: &Arc<Pages>,
        changed_paths: &[String],
    ) -> Self {
        let slot_page = |pages: &'_ Pages, rel: &str| {
            pages
                .positions
                .get(rel)
                .and_then(|&slot| pages.get(slot).map(|(_, doc)| (slot, Arc::clone(doc))))
        };
        if let Some((previous, previous_pages)) = old.filter(|(_, previous_pages)| {
            !changed_paths.is_empty() || Arc::ptr_eq(previous_pages, pages)
        }) {
            let mut index = previous.clone();
            for rel_path in changed_paths {
                if let Some((slot, doc)) = slot_page(previous_pages, rel_path) {
                    Self::for_each_block_id(&doc, |id| {
                        index.edit(id, |slots| slots.retain(|owner| *owner != slot));
                    });
                }
                if let Some((slot, doc)) = slot_page(pages, rel_path) {
                    Self::for_each_block_id(&doc, |id| {
                        index.edit(id, |slots| {
                            if let Err(at) = slots.binary_search(&slot) {
                                slots.insert(at, slot);
                            }
                        });
                    });
                }
            }
            if index.overlay.len() + index.uuid_overlay.len() >= index.fold_limit() {
                for (id, owners) in index.uuid_overlay.iter() {
                    match owners {
                        Some(owners) => index.uuids.insert(*id, owners.clone()),
                        None => index.uuids.remove(id),
                    }
                }
                index.uuid_overlay = inline_map::InlineMap::new();
                let base = Arc::make_mut(&mut index.base);
                for (id, owners) in index.overlay.iter() {
                    match owners {
                        Some(owners) => base.insert(id.clone(), owners.clone()),
                        None => base.remove(id),
                    };
                }
                index.overlay = Arc::new(SharedMap::new());
            }
            index
        } else {
            Self::build(pages)
        }
    }

    /// Borrow ids until sorting/deduplication is complete, then allocate each
    /// distinct key once and consume the sorted rows in one B+tree build.
    pub(super) fn build(pages: &Pages) -> Self {
        let mut uuids = Vec::new();
        let mut strings = Vec::new();
        for (slot, (_, doc)) in pages.slots() {
            Self::for_each_block_id(doc, |id| match id {
                BlockKey::Uuid(id) => uuids.push((id, slot)),
                BlockKey::Text(id) => strings.push((id, slot)),
            });
        }
        Self::from_rows(uuids, strings)
    }

    pub(super) fn from_rows<K: AsRef<str> + Ord + Into<String>>(
        mut uuids: Vec<(u128, usize)>,
        strings: Vec<(K, usize)>,
    ) -> Self {
        pub(super) fn merge<K: Eq>(rows: Vec<(K, usize)>) -> Vec<(K, BlockOwners)> {
            let mut entries: Vec<(K, BlockOwners)> = Vec::with_capacity(rows.len());
            for (id, slot) in rows {
                if let Some((_, owners)) = entries.last_mut().filter(|(key, _)| *key == id) {
                    if owners.slots().last() != Some(&slot) {
                        match owners {
                            BlockOwners::One(first) => {
                                *owners = BlockOwners::Many(Arc::new(vec![*first, slot]))
                            }
                            BlockOwners::Many(slots) => Arc::make_mut(slots).push(slot),
                        }
                    }
                } else {
                    entries.push((id, BlockOwners::One(slot)));
                }
            }
            entries
        }
        uuids.sort_unstable();
        let mut strings: Vec<_> = strings
            .into_iter()
            .map(|(id, slot)| (AuthoredId::folded(id.as_ref()), slot))
            .collect();
        strings.sort_unstable();
        Self {
            uuids: inline_map::InlineMap::from_sorted_unique(merge(uuids)),
            uuid_overlay: inline_map::InlineMap::new(),
            base: Arc::new(SharedMap::from_sorted_unique(merge(strings))),
            overlay: Arc::new(SharedMap::new()),
        }
    }

    #[cfg(test)]
    pub(super) fn first_owner(&self, id: &str) -> Option<usize> {
        self.owners(id).map(|owners| owners.slots()[0])
    }

    /// Candidate owner slots for `needle`. Callers verify each candidate
    /// against the current block row. Cost O(log I + candidate owner slots).
    pub(super) fn candidates(&self, needle: &tine_text::authored::IdOperand) -> Vec<usize> {
        self.owners(needle.raw())
            .map_or_else(Vec::new, |owners| owners.slots().to_vec())
    }
}
