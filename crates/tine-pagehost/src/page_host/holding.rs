//! Where a held page's newest text lives, and whether the host may let it
//! go: the one reader of the facts behind the doors that drop a page, hand
//! its key back to the watcher, leave it to its draft at a stop or a
//! departure, report it unsaved or owed, or admit a change planned on its
//! bytes.
use super::*;

/// Whether a write typed on `typed` is current against `current`: the single
/// version-admission rule shared by browser preview writes (`BrowserGraph`).
pub fn admits_version(current: u64, typed: u64) -> bool {
    typed == current
}

/// A key's logical state (`Host::logical`).
#[derive(Clone, Copy, Debug)]
pub(super) enum Logical<'a> {
    /// No page held and no admitted input for it.
    Absent,
    /// The applied page; nothing admitted for it is still to apply.
    Settled(&'a Page),
    /// Admitted input not applied yet, at the version it carries; never
    /// clean or published. `conflict` is the in-flight page's.
    Admitted { version: u64, conflict: bool },
}

/// The publication consumer's index: each owned key's last indexed bytes,
/// watermark and revision (`Book::index`).
type Index<R> = BTreeMap<PageKey, (Text, u64, R)>;

/// What the host holds for one key ([`Host::holding`]). Outside the state
/// machine, its methods are the only reads, for the doors above, of the
/// key's applied page (clean, risk, conflict, version, buffer), its logical
/// state, its durable draft and whether that is an exact copy, a paired
/// draft's retention, busy, the requests naming it, vehicle debt and
/// `release_blocked`. Each method reads only the facts its formula names.
/// Each door keeps its own policy (close, retire, evict, switch, restore,
/// departure); they are side by side here, not merged.
///
/// Not its answer: the index beyond the entry a door hands in, block
/// witnesses, window subscriptions, custody, draft and save errors,
/// sessions and a stop's global gates stay with the doors. A clean page
/// whose index is behind owes publication, not input: [`Self::owed`] and
/// [`Self::published`] count it, [`Self::unsaved`] does not.
pub(super) struct Holding<'a, F: HostIo> {
    host: &'a Host<F>,
    key: &'a str,
}

impl<F: HostIo> Host<F> {
    /// `key`'s holding: a view, no work until a method asks.
    pub(super) fn holding<'a>(&'a self, key: &'a str) -> Holding<'a, F> {
        Holding { host: self, key }
    }

    /// Admitted requests in application order, including a dequeued request.
    fn pending_requests(&self) -> impl Iterator<Item = &Request> {
        self.applying.iter().chain(&self.queue)
    }

    /// One observation pass. Only an absent page needs a pending Open check.
    /// Borrow the Open keys once, even for a batch of forwarded reads.
    pub(super) fn awaiting_open(&self) -> impl Fn(&str) -> bool + '_ {
        let opening = std::cell::LazyCell::new(|| {
            self.pending_requests()
                .inspect(|_| work(Work::Candidates, 1))
                .filter(|r| matches!(r.kind, RequestKind::Open))
                .map(|r| r.page.as_str())
                .collect::<BTreeSet<_>>()
        });
        move |key| !self.pages.contains_key(key) && opening.contains(key)
    }

    /// The keys of the held pages.
    pub(super) fn held_keys(&self) -> impl Iterator<Item = &PageKey> {
        self.pages.keys()
    }

    /// `key`'s durable draft is exactly `page`: its buffer, base and version.
    /// The one answer to "does the next launch recover this page as it is",
    /// for the host's stop (`can_switch`) and for a window leaving the graph
    /// (`wait_departure`, tine#1041).
    pub(super) fn exact_copy(&self, key: &str, page: &Page) -> bool {
        self.draft_of(key).is_some_and(|r| r.holds(page))
    }

    /// A key's logical state (STEP3-DESIGN "Manager decisions on the P2b
    /// checkpoint questions", Q-P2b-4). Admitted input not applied yet wins
    /// over the applied page: the draft worker's in-flight operation (a
    /// deletion, rename or move, at the version it installs), else a queued
    /// or applying submit or move (at its version, at least the held one).
    /// A barrier that read `pages` alone vouched for a deletion before its
    /// file moved.
    pub(super) fn logical(&self, key: &str) -> Logical<'_> {
        let in_flight = self
            .worker
            .as_ref()
            .and_then(|worker| match &worker.application {
                Some(Application::Operation { pages, .. }) => pages.get(key),
                _ => None,
            });
        if let Some(page) = in_flight {
            return Logical::Admitted {
                version: page.version,
                conflict: page.conflict,
            };
        }
        let held = self.pages.get(key);
        let queued = self
            .pending_requests()
            .filter_map(|request| match &request.kind {
                RequestKind::Submit { version, .. } if request.page == key => Some(*version),
                RequestKind::Move {
                    receiver,
                    source_version,
                    receiver_version,
                    ..
                } => (request.page == key)
                    .then_some(*source_version)
                    .or((receiver == key).then_some(*receiver_version)),
                _ => None,
            })
            .max();
        match (queued, held) {
            (Some(version), held) => Logical::Admitted {
                version: version.max(held.map_or(0, |page| page.version)),
                conflict: false,
            },
            (None, Some(page)) => Logical::Settled(page),
            (None, None) => Logical::Absent,
        }
    }

    /// Every key whose logical state is not `Absent`: the held pages and
    /// the keys admitted input names. Bounded by those; no registry walk.
    pub(super) fn logical_keys(&self) -> BTreeSet<PageKey> {
        let mut keys: BTreeSet<PageKey> = self.pages.keys().cloned().collect();
        if let Some(Application::Operation { pages, .. }) =
            self.worker.as_ref().and_then(|w| w.application.as_ref())
        {
            keys.extend(pages.keys().cloned());
        }
        for request in self.pending_requests() {
            match &request.kind {
                RequestKind::Submit { .. } => {
                    keys.insert(request.page.clone());
                }
                RequestKind::Move { receiver, .. } => {
                    keys.extend([request.page.clone(), receiver.clone()]);
                }
                _ => {}
            }
        }
        keys
    }
}

impl<'a, F: HostIo> Holding<'a, F> {
    fn page(&self) -> Option<&'a Page> {
        self.host.pages.get(self.key)
    }

    /// A queued or applying request of any kind names the key as its page,
    /// or a Move names it as receiver: what the host does with the key next
    /// is still to come. One scan of the queue.
    fn requested(&self) -> bool {
        self.host.pending_requests().any(|r| {
            r.page == self.key
                || matches!(&r.kind, RequestKind::Move { receiver, .. } if receiver == self.key)
        })
    }

    /// The key's logical version and conflict while it holds input that is
    /// not in its file: admitted input not applied yet, or an applied page
    /// that is not clean or is in conflict. None otherwise.
    pub(super) fn reported(&self) -> Option<(u64, bool)> {
        match self.host.logical(self.key) {
            Logical::Settled(page) if !page.clean() || page.conflict => {
                Some((page.version, page.conflict))
            }
            Logical::Admitted { version, conflict } => Some((version, conflict)),
            _ => None,
        }
    }

    /// The key's applied text equals what its file was last seen to hold.
    pub(super) fn on_disk(&self) -> bool {
        self.page()
            .is_some_and(|page| !page.conflict && page.obs.as_ref() == Some(&page.buf))
    }

    /// The key's saved text once nothing more is to come for it: no input,
    /// no save or draft work, no running operation, no draft left to retire.
    pub(super) fn at_rest(&self) -> Option<&'a Text> {
        let page = self.page().filter(|page| page.clean() && !page.conflict)?;
        let running = self.host.busy(self.key)
            || self.requested()
            || self.host.draft_of(self.key).is_some()
            || self.host.order.touches(&BTreeSet::from([self.key.into()]));
        (!running).then_some(&page.buf)
    }

    /// [`Self::reported`]'s conflict bit, read from the flag: no buffer compare.
    pub(super) fn in_conflict(&self) -> bool {
        matches!(
            self.host.logical(self.key),
            Logical::Settled(Page { conflict: true, .. })
                | Logical::Admitted { conflict: true, .. }
        )
    }

    /// The key holds input that is not in its file ([`Self::reported`]).
    pub(super) fn unsaved(&self) -> bool {
        self.reported().is_some()
    }

    /// May a change planned on `base` (the page's full bytes, None for no
    /// file) be admitted now: None admits; `Refused` while the key holds
    /// input not in its file ([`Self::unsaved`], queued and applying
    /// requests included); `Stale` when the held page's bytes are not
    /// `base`. No I/O.
    pub(super) fn admits(&self, base: Option<&[u8]>) -> Option<Disposition> {
        if self.unsaved() {
            return Some(Disposition::Refused);
        }
        (self.page().map(|page| page.buf.as_deref()) != Some(base)).then_some(Disposition::Stale)
    }

    /// The version `page_owed` lists for the key: admitted input always, at
    /// its version; an applied page unless its index entry holds its clean
    /// bytes or its watermark reached the page's version. None when the
    /// host holds nothing for the key or it is published.
    pub(super) fn owed<R>(&self, index: &Index<R>) -> Option<u64> {
        match self.host.logical(self.key) {
            Logical::Settled(page) => {
                let published = index.get(self.key).is_some_and(|(bytes, watermark, _)| {
                    (page.clean() && *bytes == page.buf) || *watermark >= page.version
                });
                (!published).then_some(page.version)
            }
            Logical::Admitted { version, .. } => Some(version),
            Logical::Absent => None,
        }
    }

    /// A barrier's need at `version` (§4.4). None while it is not
    /// published: admitted input, or an applied page without an index
    /// entry, or whose entry neither holds its clean buffer at or past
    /// `version` nor has its watermark at `version`. `Some(None)`: the host
    /// holds nothing for the key (the door decides by witness and
    /// ownership). `Some(Some(bytes))`: published; the page's last indexed
    /// bytes, for a witness.
    pub(super) fn published<R>(
        &self,
        index: &'a Index<R>,
        version: u64,
    ) -> Option<Option<&'a Text>> {
        let page = match self.host.logical(self.key) {
            Logical::Admitted { .. } => return None,
            Logical::Absent => return Some(None),
            Logical::Settled(page) => page,
        };
        let (indexed, watermark, _) = index.get(self.key)?;
        let clean = page.clean() && page.version >= version && *indexed == page.buf;
        (clean || *watermark >= version).then_some(Some(indexed))
    }

    /// A window leaving the graph may leave a need at `version` to the
    /// key's draft (tine#1041): the applied page is in conflict at or past
    /// that version, nothing works on the key, no vehicle debt, then the door's
    /// `terms`, and its durable draft is exactly the page the next launch recovers.
    pub(super) fn leaves_to_draft(&self, version: u64, terms: impl FnOnce() -> bool) -> bool {
        let Logical::Settled(page) = self.host.logical(self.key) else {
            return false;
        };
        page.conflict
            && page.version >= version
            && !self.host.busy(self.key)
            && !self.host.vehicle_debt.contains(self.key)
            && terms()
            && self.host.exact_copy(self.key, page)
    }

    /// The host's stop may leave the key (`can_switch`): no page, a clean
    /// one or one at risk; one at risk only as its exact durable draft;
    /// otherwise no durable draft, unless a paired draft still owing a
    /// settlement keeps its records for the next launch, which reinstalls it.
    pub(super) fn switch_may_leave(&self) -> bool {
        let (host, key) = (self.host, self.key);
        let page = self.page();
        #[cfg(test)]
        assert_eq!(host.draft_of(key), host.logical_drafts().get(key));
        page.is_none_or(|p| p.clean() || p.risk)
            && match page.filter(|p| p.risk) {
                Some(p) => host.exact_copy(key, p),
                None => host.draft_of(key).is_none() || host.pair_retains(key),
            }
    }

    /// A restore aborts over the key: its applied page is in conflict.
    pub(super) fn restore_blocks(&self) -> bool {
        self.page().is_some_and(|page| page.conflict)
    }

    /// A restore is complete over the key: no applied page, or a clean one.
    pub(super) fn restore_complete(&self) -> bool {
        self.page().is_none_or(Page::clean)
    }

    /// A Close drops the applied page: it is clean and not a folded
    /// receiver whose source is still owned. Admitted input is not read: a
    /// Close can apply ahead of a later queued Submit or Move on the key.
    pub(super) fn close_drops(&self) -> bool {
        self.page().is_some_and(Page::clean) && !self.host.release_blocked(self.key)
    }

    /// The driver may retire the key's clean page: no durable draft,
    /// nothing works on it, not a folded receiver, no request names it.
    pub(super) fn retires(&self) -> bool {
        let (host, key) = (self.host, self.key);
        host.draft_of(key).is_none()
            && !host.busy(key)
            && !host.release_blocked(key)
            && !self.requested()
    }

    /// The host may hand the key's index back to the watcher: no applied
    /// page, not a folded receiver, nothing works on it, no vehicle debt
    /// (R2), and no request names it (an Open waiting for its lock: its
    /// admission owned the key; a Move installing text on it).
    pub(super) fn releases(&self) -> bool {
        let (host, key) = (self.host, self.key);
        !host.pages.contains_key(key)
            && !host.release_blocked(key)
            && !host.busy(key)
            && !host.vehicle_debt.contains(key)
            && !self.requested()
    }

    /// The applied page's buffer and version while it is in conflict: the
    /// held input a delete of its file copies first.
    pub(super) fn conflicted_input(&self) -> Option<(Text, u64)> {
        let page = self.page().filter(|page| page.conflict)?;
        Some((page.buf.clone(), page.version))
    }
}

#[cfg(test)]
mod admits_version_tests {
    use super::admits_version;

    #[test]
    fn admits_version_matches_only_current_version() {
        assert!(admits_version(0, 0));
        assert!(admits_version(3, 3));
        assert!(!admits_version(3, 2));
        assert!(!admits_version(3, 4));
    }
}
