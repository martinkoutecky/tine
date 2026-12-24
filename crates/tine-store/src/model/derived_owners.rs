//! The ownership transitions of [`super`]: attaching the host's spellings,
//! holds, releases, respellings and an owner's publication. Each moves the
//! held map and settles the rows whose authority it moves, in one cache
//! critical section ([`Graph::transition`], REVIEW-3a4). A child of
//! `derived.rs`, so the derived state's fields stay private to the two.

use super::*;

/// The transitions are verbs of a write section on its own store's graph,
/// so a section never moves another store's ownership.
impl crate::store::Writing<'_> {
    /// Mark `key` as held by the host with its current bytes.
    pub fn hold_current(&self, key: String) {
        self.graph().hold_current(key);
    }

    /// Mark `key` as held by the host with an observed byte snapshot.
    pub fn hold_observed(&self, key: String, observed: Option<Arc<[u8]>>) {
        self.graph().hold_observed(key, observed);
    }
}

impl Graph {
    /// The running host's spelling table becomes the held keys' (one table,
    /// owned by the host, B1). The caller holds the writer.
    pub(crate) fn attach_spellings(&self, spellings: Arc<Spellings>) {
        let _cache = self.derived.cache.write().unwrap();
        *self.held.spellings.write().unwrap() = spellings;
        self.held.bump();
    }

    /// The one ownership transition (module doc, REVIEW-3a4): in one cache
    /// critical section `change` moves the held map and returns the paths
    /// it released or respelled (None: no change). Every affected path
    /// is then settled:
    /// `spelled`, the keys' spellings before and after, and every installed
    /// row or error whose leaf collides with one of theirs. The caller is in
    /// a write section, which publishes the settled paths
    /// ([`crate::store::Writing::publish_retired`]).
    fn is_installed(&self, cache: &InstalledCache, path: &Path) -> bool {
        cache
            .pages
            .as_deref()
            .is_some_and(|pages| self.cached_page_index_for_path(pages, path).is_some())
    }

    fn transition(&self, change: impl FnOnce(&InstalledCache) -> Option<Vec<PathBuf>>) {
        let mut guard = self.derived.cache.write().unwrap();
        let Some(spelled) = change(&guard) else {
            return;
        };
        self.held.bump();
        let generation = self.cache_generation();
        let affected = self.affected(&guard, &spelled, generation);
        let mut memo = Memo::default();
        let mut settled = false;
        let mut renamed = false;
        for path in &affected {
            let authority = self.authority_in(&mut memo, path);
            let (rows, names) = self.settle(&mut guard, authority, path, generation);
            settled |= rows;
            renamed |= names;
        }
        // The generation-keyed listings named settled pages as before.
        if settled {
            let paths: Vec<&Path> = affected.iter().map(PathBuf::as_path).collect();
            self.move_generation(guard.pages.is_none(), &paths);
            if let Some((gen, _)) = guard
                .inventory
                .as_mut()
                .filter(|(gen, _)| *gen == generation)
            {
                *gen = generation + 1;
            }
        }
        if renamed {
            self.forget_name_memos();
        }
    }

    /// `spelled` and every cached row or recorded error whose leaf folds as
    /// one of theirs: the identity candidates a transition can move.
    fn affected(
        &self,
        cache: &InstalledCache,
        spelled: &[PathBuf],
        generation: u64,
    ) -> BTreeSet<PathBuf> {
        let folds: HashSet<String> = spelled
            .iter()
            .filter_map(|path| path.file_name())
            .map(fold_leaf)
            .collect();
        let mut paths: BTreeSet<PathBuf> = spelled.iter().cloned().collect();
        if let Some((_, inventory)) = cache
            .inventory
            .as_ref()
            .filter(|(gen, _)| *gen == generation)
        {
            for fold in &folds {
                paths.extend(inventory.affected(fold).cloned());
            }
        }
        if let Some(pages) = cache.pages.as_deref() {
            let mut index = self.derived.cache_index.write().unwrap();
            let index = index.get_or_insert_with(|| build_page_cache_index(pages));
            for fold in &folds {
                paths.extend(
                    index
                        .folded(fold)
                        .iter()
                        .filter_map(|slot| pages.get(*slot).map(|(entry, _)| entry.path.clone())),
                );
            }
        }
        let mut errors: Vec<String> = self.derived.page_index_failures.read().unwrap().clone();
        errors.extend(
            (self.derived.unreadable_pages.read().unwrap().iter())
                .map(|(id, _)| id.as_str().to_owned()),
        );
        errors.extend((cache.discovery.iter()).map(|(id, _)| id.as_str().to_owned()));
        paths.extend(
            errors
                .into_iter()
                .map(|rel| self.root.join(rel))
                .filter(|path| {
                    path.file_name()
                        .is_some_and(|leaf| folds.contains(&fold_leaf(leaf)))
                }),
        );
        paths
    }

    /// Bring `path`'s installed state to its authority now ((G)): a disk
    /// row stays; an owner's row comes from its indexed bytes at the key's
    /// spelling (another spelling of it has none); a withheld path has no
    /// row and no errors. True when the installed state moved: the next
    /// capture renames the path from what it names now. An owner's row
    /// already derived from its bytes moves nothing (an open's hold).
    ///
    /// `cache` is copied on write only where a row moves: a settle that
    /// moves nothing leaves it the published generation's, which a launch
    /// checkpoint capture requires (else every capture is "unpublished"
    /// until the next publication).
    fn settle(
        &self,
        cache: &mut InstalledCache,
        authority: Authority,
        path: &Path,
        generation: u64,
    ) -> (bool, bool) {
        let (renamed, absent) = cache
            .inventory
            .as_mut()
            .filter(|(gen, _)| *gen == generation)
            .map_or((false, false), |(_, inventory)| {
                inventory.settle(path, &authority)
            });
        match authority {
            Authority::Disk if !absent => return (false, renamed),
            Authority::Disk | Authority::Withheld => {
                self.retire_row(cache, path, true);
            }
            Authority::Owner(key, bytes) => {
                let at = self.root.join(self.held.spellings().spelling(&key));
                if at != path {
                    self.retire_row(cache, path, true);
                } else if let Some(pages) = cache.pages.as_mut() {
                    let rev = std::str::from_utf8(&bytes).ok().map(content_rev);
                    // Undecodable bytes have no revision and no row: still settled.
                    if rev.is_some()
                        && self.derived.disk_revs.read().unwrap().get(path) == rev.as_ref()
                    {
                        return (false, renamed);
                    } else {
                        match self.owned_row(&key, &bytes, None) {
                            Ok(Some(row)) => self.put_row(Arc::make_mut(pages), row),
                            Ok(None) => {
                                self.retire_row(cache, path, true);
                            }
                            Err(error) => {
                                self.retire_row(cache, path, true);
                                self.list_held_row_failure(path, &error);
                            }
                        }
                    }
                }
            }
        }
        self.held.retired.lock().unwrap().insert(path.to_path_buf());
        (true, renamed)
    }

    /// Hand `key`'s index to its owner. A new hold settles the page and its
    /// colliding entries (R1, REVIEW-3a4 #3): until its owner publishes,
    /// nothing about them is installed. Holding it again keeps what that
    /// owner already indexed. In a write section. This is the hold for a
    /// page open (STEP3 §5, (G) as amended 2026-10-11):
    /// when the file holds the bytes the installed row was derived from, the
    /// hold starts with them indexed as the owner's. The row stays, nothing
    /// is published, and an Open read of the same bytes changes nothing. The
    /// Open read runs later, outside the writer: a file changed in between is
    /// published by that read, which replaces the kept row; until then the
    /// row is the file's previous state, as for any change not yet
    /// reconciled. A file that changed before the hold, or a page not
    /// installed, is held with nothing indexed. One read of the page file,
    /// under the writer, and none for a key already held.
    pub(in crate::model) fn hold_current(&self, key: String) {
        if self.held.indexed_of(&key).is_some() {
            return; // held already: holding again keeps what it has
        }
        let path = self.root.join(self.held.spellings().spelling(&key));
        let current = self.cached_rev(&path).and_then(|rev| {
            let bytes = std::fs::read(&path).ok()?;
            let text = std::str::from_utf8(&bytes).ok()?;
            (content_rev(text) == rev).then(|| Arc::<[u8]>::from(bytes))
        });
        self.hold_indexed(key, current);
    }

    /// The hold for a claim, the page an operation or a recovered draft
    /// takes on ((G) as amended 2026-10-11, extended from opens to claims):
    /// `observed` is the bytes the host read for the page, which its first
    /// publication carries. When they are the bytes the installed row was
    /// derived from, the hold starts with them indexed as the owner's, so the
    /// row stays and that publication changes nothing. Bytes that differ, no
    /// observation, or a page not installed hold with nothing indexed. No file
    /// read: the owner's own observation is the comparison.
    pub(in crate::model) fn hold_observed(&self, key: String, observed: Option<Arc<[u8]>>) {
        let path = self.root.join(self.held.spellings().spelling(&key));
        let current = observed.filter(|bytes| {
            let rev = self.cached_rev(&path);
            rev.is_some() && std::str::from_utf8(bytes).ok().map(content_rev) == rev
        });
        self.hold_indexed(key, current);
    }

    fn hold_indexed(&self, key: String, current: Option<Arc<[u8]>>) {
        let path = self.root.join(self.held.spellings().spelling(&key));
        let reference = self.hold_document(&path);
        self.transition(|_| {
            let mut keys = self.held.keys.write().unwrap();
            if keys.contains_key(&key) {
                return None;
            }
            if let Some(reference) = reference {
                self.held
                    .references
                    .lock()
                    .unwrap()
                    .insert(key.clone(), reference);
            }
            keys.insert(key, current.map(Some));
            Some(vec![path])
        });
    }

    /// Hold `key` at its own spelling with no host running (test stores).
    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn hold_unhosted(&self, key: &str) {
        self.held.spellings().spell(key, key);
        self.hold_observed(key.into(), None);
    }

    /// Return `key` to the watcher (a transition): the paths its watcher
    /// reconcile rereads, its page file and the entries withheld as
    /// colliding with it, when it was held. Its rows stay the owner's until
    /// then. The caller holds the writer.
    pub(crate) fn release(&self, key: &str) -> Vec<PathBuf> {
        let path = self.root.join(self.held.spellings().spelling(key));
        let retain = {
            let guard = self.derived.cache.read().unwrap();
            (!self.is_installed(&guard, &path))
                .then(|| self.held.document(key))
                .flatten()
        }
        .filter(|doc| non_positional(&self.rel_path(&path), doc));
        let mut reread = Vec::new();
        self.transition(|cache| {
            self.held.keys.write().unwrap().remove(key)?;
            let had_ref = self.held.references.lock().unwrap().remove(key).is_some();
            if had_ref && !self.is_installed(cache, &path) {
                if let Some(doc) = retain {
                    self.derived
                        .cold_moves
                        .lock()
                        .unwrap()
                        .ids
                        .retained
                        .insert(path.clone(), doc);
                }
            }
            let withheld = self.held.withheld.lock().unwrap().remove(key);
            reread.push(path.clone());
            reread.extend(withheld.into_iter().flatten());
            Some(vec![path])
        });
        reread
    }

    /// Return every held key to the watcher and detach the host's spelling
    /// table (a transition): the paths the watcher rereads. The caller
    /// holds the writer.
    pub(crate) fn release_all(&self) -> Vec<PathBuf> {
        let candidates: Vec<(PathBuf, Arc<Document>)> = {
            let spellings = self.held.spellings();
            let guard = self.derived.cache.read().unwrap();
            let refs = self.held.references.lock().unwrap();
            refs.iter()
                .filter_map(|(key, held)| {
                    let path = self.root.join(spellings.spelling(key));
                    (!self.is_installed(&guard, &path)).then(|| (path, Arc::clone(&held.doc)))
                })
                .collect()
        };
        let to_retain: Vec<(PathBuf, Arc<Document>)> = candidates
            .into_iter()
            .filter(|(path, doc)| non_positional(&self.rel_path(path), doc))
            .collect();
        let mut reread = Vec::new();
        self.transition(|cache| {
            let keys: Vec<String> = (self.held.keys.write().unwrap().drain())
                .map(|(key, _)| key)
                .collect();
            self.held.references.lock().unwrap().clear();
            let spellings = std::mem::take(&mut *self.held.spellings.write().unwrap());
            if !to_retain.is_empty() {
                let mut gap = self.derived.cold_moves.lock().unwrap();
                for (path, doc) in to_retain {
                    if !self.is_installed(cache, &path) {
                        gap.ids.retained.insert(path, doc);
                    }
                }
            }
            reread.extend(
                keys.iter()
                    .map(|key| self.root.join(spellings.spelling(key))),
            );
            reread.extend(
                self.held
                    .withheld
                    .lock()
                    .unwrap()
                    .drain()
                    .flat_map(|(_, paths)| paths),
            );
            Some(reread.clone())
        });
        reread
    }

    /// The alias spelling move gave held `key` a new spelling (Q4), a
    /// transition: the rows at `from` go and the owner's bytes are
    /// installed at the new spelling. The caller holds the writer.
    pub(crate) fn respelled(&self, key: &str, from: &Path) {
        let to = self.root.join(self.held.spellings().spelling(key));
        self.transition(|_| {
            self.held
                .indexed_of(key)
                .map(|_| vec![from.to_path_buf(), to])
        });
    }

    /// The owner's publication of held `key` (R1): its bytes (None: no
    /// file) become the page's index, and its row is derived from them, in
    /// one critical section. `own`: the owner wrote them, and which blocks
    /// are in them (R8, E104). Returns the entry
    /// named from the bytes (the derived row's, when one was derived), None
    /// when the page has no row. `Err` when no host holds `key`: the caller
    /// publishes as for disk.
    #[allow(clippy::result_unit_err)]
    pub(crate) fn publish_owned(
        &self,
        key: &str,
        bytes: Option<Arc<[u8]>>,
        own: Option<Own<'_>>,
    ) -> Result<Option<PageEntry>, ()> {
        let doc = match own {
            Some(Own::Saved(doc)) => Some(doc),
            _ => None,
        };
        let path = self.root.join(self.held.spellings().spelling(key));
        let rev = bytes
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(content_rev);
        // Bytes the installed row was already derived from change nothing
        // but the index (an owner's observation of its own save).
        let mut row = None;
        let mut named = None;
        let mut claim = {
            let mut refs = self.held.references.lock().unwrap();
            refs.get_mut(key).and_then(|held| {
                let (entry, disk) = held.claim.take()?;
                Some((entry, Arc::clone(&held.doc), disk))
            })
        };
        if self.cache_built() && self.cached_rev(&path) != rev {
            row = (bytes.as_deref())
                .and_then(|bytes| self.claimed_row(key, bytes, own, claim.take()));
        }
        if doc.is_some() {
            self.note_homes(&path, doc);
        }
        let mut guard = self.derived.cache.write().unwrap();
        #[cfg(any(test, feature = "test-faults"))]
        crate::store::pause_at_hook(&self.cache_publish_pause);
        {
            let mut keys = self.held.keys.write().unwrap();
            let Some(indexed) = keys.get_mut(key) else {
                return Err(());
            };
            let same = match (indexed.as_ref(), &bytes) {
                (Some(Some(before)), Some(after)) => Arc::ptr_eq(before, after),
                (Some(None), None) => true,
                _ => false,
            };
            if !same {
                self.held.bump();
            }
            *indexed = Some(bytes.clone());
        }
        // Bytes with no revision (undecodable) have no row to be unchanged from.
        let unchanged = (rev.is_some() || bytes.is_none())
            && self.derived.disk_revs.read().unwrap().get(&path).cloned() == rev;
        if !unchanged || guard.pages.is_none() {
            let before = self.cache_gen.load(Ordering::Acquire);
            let mut renamed = true;
            if let Some(cache) = guard.pages.as_mut() {
                // Derived before the lock unless the installed row changed
                // since (the writer excludes that; this keeps it exact).
                if row.is_none() {
                    row = (bytes.as_deref())
                        .and_then(|bytes| self.claimed_row(key, bytes, own, claim.take()));
                }
                match row.take() {
                    Some(row) => {
                        named = Some(row.0.clone());
                        let pages = Arc::make_mut(cache);
                        let slot = self.cached_page_index_for_path(pages, &path);
                        renamed = !slot
                            .and_then(|slot| pages.get(slot))
                            .is_some_and(|(old, _)| {
                                old.kind == row.0.kind && old.name == row.0.name
                            });
                        self.held.remember(key, &row.1);
                        self.put_row(pages, row);
                    }
                    // The owner's absence or withheld row: settled like a transition.
                    None => {
                        self.settle(&mut guard, self.authority(&path), &path, before);
                        if bytes.is_some() {
                            if let Some(doc) = doc {
                                self.held.remember(key, &Arc::new(doc.clone()));
                            }
                        }
                    }
                }
            } else if bytes.is_some() {
                let reference = match doc {
                    Some(doc) => {
                        let saved = Arc::new(doc.clone());
                        self.held.remember(key, &saved);
                        Some(saved)
                    }
                    None => self.held.document(key),
                };
                if let Some(reference) = reference {
                    let mut gap = self.derived.cold_moves.lock().unwrap();
                    gap.ids.pending.insert(path.clone(), reference);
                }
            }
            self.move_generation(guard.pages.is_none(), &[&path]);
            // The memos list the page's earlier name: still valid only when
            // this publication named it as before.
            if !renamed {
                self.retag_name_memos(before, before + 1);
            }
        }
        if bytes.is_none() {
            self.held.references.lock().unwrap().remove(key);
            self.forget_identity(&path);
        }
        drop(guard);
        self.recent_writes.lock().unwrap().remove(&path);
        // A derived row's entry is these bytes' naming: not named again.
        let named = named.or_else(|| row.map(|(entry, _, _)| entry));
        Ok(bytes.and_then(|bytes| named.or_else(|| self.owned_entry(key, &bytes))))
    }
}

impl HeldPages {
    pub(super) fn document(&self, key: &str) -> Option<Arc<Document>> {
        self.references
            .lock()
            .unwrap()
            .get(key)
            .map(|h| Arc::clone(&h.doc))
    }

    fn remember(&self, key: &str, doc: &Arc<Document>) {
        self.references.lock().unwrap().insert(
            key.to_owned(),
            HeldDocument {
                doc: Arc::clone(doc),
                claim: None,
            },
        );
    }
}
