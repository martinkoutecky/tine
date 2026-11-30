//! Constrained page operations; rewrites reuse tine-core's pure boundary.
use super::*;
#[cfg(test)]
use tine_config::FileNameFormat;
#[cfg(test)]
use tine_core::model::Format;

impl<F: HostIo> Host<F> {
    fn operation_page(&mut self, key: &str) -> Result<Page, ()> {
        if let Some(page) = self.pages.get(key) {
            Ok(page.clone())
        } else {
            // s3.1: the read is a visible load before operation capture.
            if self.load_locked(key) == Disposition::Applied {
                Ok(self.pages[key].clone())
            } else {
                Err(())
            }
        }
    }

    #[cfg(test)]
    pub(super) fn delete(&mut self, key: &str) -> Disposition {
        self.delete_with(key, None, None)
    }

    /// `delete`, bound to the bytes the caller's identity check read
    /// (Q-P2b-5, GH #620): `Stale` when the page's bytes differ, `Refused`
    /// while it holds input not in its file ([`Holding::admits`]), so no gap
    /// separates the check from the deletion. In-scope scenario: an
    /// external editor or sync service changed the file after the check.
    /// `resolved` is the binding's checked-disk plan after preserving conflicted
    /// input; it is never installed before the operation's durable draft applies.
    pub(super) fn delete_checked(
        &mut self,
        key: &str,
        checked: &[u8],
        resolved: Option<Page>,
    ) -> Disposition {
        self.delete_with(key, Some(checked), resolved)
    }

    /// The s2 model's `opDelete`: a page the host does not hold is refused,
    /// not loaded.
    #[cfg(test)]
    pub(super) fn delete_loaded(&mut self, key: &str) -> Disposition {
        self.test.loaded_deletes = true;
        let result = self.delete_with(key, None, None);
        self.test.loaded_deletes = false;
        result
    }

    fn delete_with(
        &mut self,
        key: &str,
        checked: Option<&[u8]>,
        resolved: Option<Page>,
    ) -> Disposition {
        if !self.alive || !self.keys.contains(key) {
            return Disposition::Disabled;
        }
        let keys = BTreeSet::from([key.into()]);
        // D4 with no chaining: a running rename's pages wait for its end.
        if self.worker.is_some()
            || self.busy(key)
            || self.allocator_busy()
            || self.order.touches(&keys)
        {
            return Disposition::Waiting;
        }
        // Plan before any side effect (STEP3 §1): the caller takes the lock.
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        self.with_locks(&keys, |host| {
            #[cfg(test)]
            if host.test.loaded_deletes && !host.pages.contains_key(key) {
                return Disposition::Refused;
            }
            let unresolved = resolved.is_none();
            let Ok(mut page) = resolved.map(Ok).unwrap_or_else(|| host.operation_page(key)) else {
                return Disposition::Refused;
            };
            let refusal = match (checked, unresolved) {
                (Some(checked), true) => host.holding(key).admits(Some(checked)),
                // `prepare_delete`'s disk copy: its reread equals `checked`.
                (Some(_), false) => None,
                // The unchecked test entries: `opDelete`'s applied-page guard.
                (None, _) => (!page.clean() || page.buf.is_none()).then_some(Disposition::Refused),
            };
            if let Some(refusal) = refusal {
                return refusal;
            }
            page.buf = None;
            page.typed = true;
            page.risk = true;
            page.version = host.next_version();
            let record = host.record(key, &page);
            let version = page.version;
            let reply = Reply::Caller(host.order.allocate(host.incarnation));
            host.install_operation(
                BTreeMap::from([(key.into(), page)]),
                vec![record],
                reply,
                version,
                None,
            );
            Disposition::Pending
        })
    }

    // The model deliberately abstracts the pure rewrite. Tests substitute
    // opaque labels here; all locks, guards, allocation and I/O remain shared.
    #[cfg(test)]
    pub(super) fn rename_with(
        &mut self,
        source: &str,
        target: &str,
        referrers: &BTreeSet<PageKey>,
        rewrite: impl Fn(&Text, &str, bool) -> Result<Text, ()>,
    ) -> Disposition {
        if !self.alive
            || source == target
            || !self.keys.contains(source)
            || !self.keys.contains(target)
            || !self.keys.includes(referrers)
            || referrers.contains(source)
            || referrers.contains(target)
        {
            return Disposition::Refused;
        }
        if self.worker.is_some() || self.allocator_busy() {
            return Disposition::Waiting;
        }
        let Ok(refs) = self.rename_refs(source, target, referrers, &rewrite) else {
            return Disposition::Refused;
        };
        // A known dirty referrer already disproves the operation guard;
        // refuse before loading any other path.
        if refs
            .iter()
            .any(|key| self.pages.get(key).is_some_and(|p| !p.clean()))
        {
            return Disposition::Refused;
        }
        // Acquire the possible operation paths before the first load. An
        // absent source may make source/target unchanged; no path read for the
        // unused target is required in that branch.
        let mut locks = refs.clone();
        locks.extend([source.into(), target.into()]);
        // D4 with no chaining: a running rename's pages wait for its end.
        if self.order.touches(&locks) {
            return Disposition::Waiting;
        }
        if self.lacks_locks(&locks) {
            return Disposition::Waiting;
        }
        self.with_locks(&locks, |host| {
            let Ok(src) = host.operation_page(source) else {
                return Disposition::Refused;
            };
            let full = src.buf.is_some();
            let mut keys = refs.clone();
            if full {
                keys.extend([source.into(), target.into()]);
            }
            if keys.is_empty() {
                return Disposition::Refused;
            }
            if keys.iter().any(|key| host.busy(key)) {
                return Disposition::Waiting;
            }
            let mut pages = BTreeMap::new();
            for key in &keys {
                let Ok(page) = host.operation_page(key) else {
                    return Disposition::Refused;
                };
                if !page.clean() {
                    return Disposition::Refused;
                }
                pages.insert(key.clone(), page);
            }
            if full && pages[target].buf.is_some() {
                return Disposition::Refused;
            }
            if full {
                let Ok(bytes) = rewrite(&src.buf, source, true) else {
                    return Disposition::Refused;
                };
                pages.get_mut(target).unwrap().buf = bytes;
                pages.get_mut(source).unwrap().buf = None;
            }
            for key in &refs {
                let page = pages.get_mut(key).unwrap();
                let Ok(bytes) = rewrite(&page.buf, key, false) else {
                    return Disposition::Refused;
                };
                page.buf = bytes;
            }
            // Quint L505 reserves PAGES.size() versions, each key at its rank
            // offset. The host allocates densely over the operation's pages in
            // key order: the conformance map compares order, not numbering
            // (STEP3-REVIEW-1 F8), and a rename visits no untouched registered
            // key (A-R5, D-10).
            let mut last_version = host.version;
            let mut records = vec![];
            for (key, page) in &mut pages {
                last_version = last_version.checked_add(1).expect("host version exhausted");
                page.version = last_version;
                page.typed = true;
                page.risk = true;
                records.push(host.record(key, page));
            }
            // While Tine runs: dst, then the referrers, then src's deletion.
            let versions = pages.iter().map(|(k, p)| (k.clone(), p.version)).collect();
            let gates = full.then(|| Gates::new(vec![(target.into(), source.into())], versions));
            let reply = Reply::Caller(host.order.allocate(host.incarnation));
            host.install_operation(pages, records, reply, last_version, gates);
            Disposition::Pending
        })
    }
}

impl<F: HostIo> Host<F> {
    /// The s3.3 model's `opApply` (host-only-writer P2, DESIGN §3.1): one
    /// operation writing a feature's planned bytes to `effects`' pages,
    /// each `(new, expected)`: `new` None deletes the page; `expected` is
    /// the bytes the feature planned from (None: no file), checked against
    /// the host's current bytes under the path locks. `moves`, each
    /// `(dst, src)` with no page in two, order the writes as a rename's (the
    /// dsts, then the others, then the srcs' deletions; `Gates`). Drafted, versioned and published like a rename; the host
    /// never computes the bytes. Refused when a page is dirty or its bytes
    /// moved since the plan (in-scope scenario: the window edited it, or an
    /// external editor or sync service changed the file); the caller
    /// replans.
    pub(super) fn apply(
        &mut self,
        effects: &BTreeMap<PageKey, (Text, Text)>,
        moves: &[(PageKey, PageKey)],
    ) -> Disposition {
        let keys: BTreeSet<PageKey> = effects.keys().cloned().collect();
        let mut in_a_move = BTreeSet::new();
        let shape = moves.iter().all(|(dst, src)| {
            dst != src
                && effects
                    .get(src)
                    .is_some_and(|(new, old)| new.is_none() && old.is_some())
                && effects.get(dst).is_some_and(|(new, _)| new.is_some())
                && in_a_move.insert(dst)
                && in_a_move.insert(src)
        });
        if !self.alive || keys.is_empty() || !self.keys.includes(&keys) || !shape {
            return Disposition::Refused;
        }
        if self.worker.is_some() || self.allocator_busy() {
            return Disposition::Waiting;
        }
        // D4 with no chaining: a running order's pages wait
        // for its end.
        if self.order.touches(&keys) {
            return Disposition::Waiting;
        }
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        self.with_locks(&keys, |host| {
            if keys.iter().any(|key| host.busy(key)) {
                return Disposition::Waiting;
            }
            let mut pages = BTreeMap::new();
            for (key, (new, expected)) in effects {
                let Ok(mut page) = host.operation_page(key) else {
                    return Disposition::Refused;
                };
                if let Some(refusal) = host.holding(key).admits(expected.as_deref()) {
                    return refusal;
                }
                page.buf = new.clone();
                pages.insert(key.clone(), page);
            }
            // Dense versions in key order, as a rename's (A-R5).
            let mut last_version = host.version;
            let mut records = vec![];
            for (key, page) in &mut pages {
                last_version = last_version.checked_add(1).expect("host version exhausted");
                page.version = last_version;
                page.typed = true;
                page.risk = true;
                records.push(host.record(key, page));
            }
            let versions = pages.iter().map(|(k, p)| (k.clone(), p.version)).collect();
            let gates = (!moves.is_empty()).then(|| Gates::new(moves.to_vec(), versions));
            let reply = Reply::Caller(host.order.allocate(host.incarnation));
            host.install_operation(pages, records, reply, last_version, gates);
            Disposition::Pending
        })
    }
}

/// The model scheduler's rename policy: rewrite references, rebind the
/// moved page's title. Production supplies planned HostOp effects.
#[cfg(test)]
impl<F: HostIo> Host<F> {
    fn rewrite(
        bytes: &Text,
        key: &str,
        from: &str,
        to: &str,
        format: FileNameFormat,
    ) -> Result<Text, ()> {
        let Some(bytes) = bytes else { return Ok(None) };
        let text = std::str::from_utf8(bytes).map_err(|_| ())?;
        Ok(Some(Arc::from(
            tine_core::refs::rename_rewrite(
                text,
                tine_core::model::Format::from_path(std::path::Path::new(key))
                    == tine_core::model::Format::Org,
                &[(from.into(), to.into())],
                format,
            )
            .into_bytes(),
        )))
    }

    /// Referrer discovery's index portion belongs to the caller; held buffers
    /// are checked here so an unindexed held reference is never missed.
    pub(super) fn rename(
        &mut self,
        source: &str,
        target: &str,
        referrers: &BTreeSet<PageKey>,
        from: &str,
        to: &str,
        format: FileNameFormat,
    ) -> Disposition {
        self.rename_with(source, target, referrers, |bytes, key, moving| {
            if !moving {
                return Self::rewrite(bytes, key, from, to, format);
            }
            let Some(raw) = bytes else { return Ok(None) };
            let text = std::str::from_utf8(raw).map_err(|_| ())?;
            let syntax = Format::from_path(std::path::Path::new(source));
            if tine_core::model::own_title_span(text, syntax, from).is_none() {
                return Ok(bytes.clone());
            }
            // The title's one producer, with no reference edits: the title
            // only, as a move rebinds it.
            let org = syntax == Format::Org;
            let none = std::collections::HashMap::new();
            let mut proposal =
                tine_core::refs::rename_proposal(text, org, &none, format).map_err(drop)?;
            proposal.rebind_title(org, to).map_err(drop)?;
            Ok(Some(Arc::from(proposal.text.into_bytes())))
        })
    }
}
