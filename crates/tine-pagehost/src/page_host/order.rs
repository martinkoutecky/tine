//! A host operation's caller reply and a running rename's write order
//! (STEP3-DESIGN "Martin decision (2026-10-10 evening): rename ordering =
//! option 2"). Both live in memory only: a stop ends them.
//!
//! Order: while Tine runs, a host rename publishes its destination, then
//! its rewritten referrers, then its source's deletion. A page's witness is
//! its own save's `Published` at the operation's version or later (the save
//! completed its directory sync), never a rename step, an observation or a
//! version advance. A start puts the order of a cut-off rename back (`settle.rs`).
//!
//! Replies (Finding B): every operation a caller (not the window) admits
//! answers exactly once into its caller's slot; the caller owns the slot and
//! removes it on every exit, so a late answer creates nothing.
use super::*;
use tine_names::PageId;

/// A caller's reply slot, scoped to the host incarnation that admitted it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ReplyId {
    pub incarnation: u64,
    n: u64,
}

/// Who an operation answers: the window's request, or a caller's slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Reply {
    Window(Request),
    Caller(ReplyId),
}

/// The operation's terminal: applied at these page versions, or its draft
/// is durably absent, so nothing changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum OperationReply {
    Applied(BTreeMap<PageKey, u64>),
    DraftFailed,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Slot {
    pub reply: Option<OperationReply>,
    /// Answered pages with their witness.
    pub witnessed: BTreeSet<PageKey>,
    /// Answered pages whose own save also reached the live index. The disk
    /// witness alone cannot vouch for a deferred or failed consumer delivery.
    pub indexed: BTreeSet<PageKey>,
    /// The first answered page discarded or resurrected before its witness.
    pub superseded: Option<PageKey>,
}

/// One running operation's order over its moves `(dst, src)`: the pages
/// still unwitnessed (`open`) at the versions the operation installed
/// (DESIGN §3.1). A receiver (`dst`) never waits; a page that is neither
/// waits while any receiver is open; a source's deletion waits while any
/// non-source page is open. With one move: a referrer waits for `dst`, and
/// `src` for every other page. Text typed on a source ends its deletion, and
/// waits for nothing ([`Order::discarded`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Gates {
    moves: Vec<(PageKey, PageKey)>,
    versions: BTreeMap<PageKey, u64>,
    open: BTreeSet<PageKey>,
}

impl Gates {
    /// An operation's order over its pages at their installed versions.
    /// `moves` is non-empty, and no page is in two moves (`Host::apply`).
    pub fn new(moves: Vec<(PageKey, PageKey)>, versions: BTreeMap<PageKey, u64>) -> Self {
        debug_assert!(!moves.is_empty());
        Self {
            moves,
            open: versions.keys().cloned().collect(),
            versions,
        }
    }

    /// The same order after a restart: only `open` is still to be published.
    pub fn resumed(
        moves: Vec<(PageKey, PageKey)>,
        versions: BTreeMap<PageKey, u64>,
        open: BTreeSet<PageKey>,
    ) -> Self {
        Self {
            open,
            ..Self::new(moves, versions)
        }
    }

    pub fn moves(&self) -> &[(PageKey, PageKey)] {
        &self.moves
    }

    fn receiver(&self, key: &str) -> bool {
        self.moves.iter().any(|(dst, _)| dst == key)
    }

    fn source(&self, key: &str) -> bool {
        self.moves.iter().any(|(_, src)| src == key)
    }

    fn gates(&self, key: &str) -> bool {
        self.open.contains(key)
            && !self.receiver(key)
            && (self.moves.iter().any(|(dst, _)| self.open.contains(dst))
                || (self.source(key) && self.open.iter().any(|k| !self.source(k))))
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Order {
    replies: BTreeMap<ReplyId, Slot>,
    next: u64,
    gates: Vec<Gates>,
    /// The versions each rename gave its pages, until its record is gone.
    pub(super) renames: BTreeSet<u64>,
    /// The old pages whose files Tine still has to take away, each with its new
    /// page and the text Tine last published there: a save checks that first.
    carried: BTreeMap<PageKey, (PageKey, Option<Text>)>,
    /// Applied moves' receivers, by source, until the source's actual
    /// eviction. Separate from disk ordering: cleanup can outlive its witnesses.
    release_receivers: BTreeMap<PageKey, PageKey>,
    publication_pending: BTreeMap<ReplyId, PublicationWatch>,
    publication_versions: BTreeMap<PageKey, (u64, Arc<PublicationWatch>)>,
}

#[derive(Clone, Debug)]
struct PublicationWatch {
    sink: Arc<Mutex<BTreeSet<PageId>>>,
    names: BTreeMap<PageKey, Vec<PageId>>,
    bytes: BTreeMap<PageKey, Text>,
}

impl Order {
    pub fn allocate(&mut self, incarnation: u64) -> ReplyId {
        self.next = self.next.checked_add(1).expect("reply ids exhausted");
        ReplyId {
            incarnation,
            n: self.next,
        }
    }

    pub fn register(&mut self, id: ReplyId) {
        self.replies.insert(id, Slot::default());
    }

    /// The caller's exit: false when the slot was already gone.
    pub fn remove(&mut self, id: ReplyId) -> bool {
        self.replies.remove(&id).is_some()
    }

    pub fn slot(&self, id: ReplyId) -> Option<&Slot> {
        self.replies.get(&id)
    }

    #[cfg(test)]
    pub fn slots(&self) -> usize {
        self.replies.len()
    }

    /// The running orders as (moves, versions, open), in install order:
    /// the conformance projection onto the model's `gates`.
    #[cfg(test)]
    pub fn view(
        &self,
    ) -> impl Iterator<
        Item = (
            &[(PageKey, PageKey)],
            &BTreeMap<PageKey, u64>,
            &BTreeSet<PageKey>,
        ),
    > {
        self.gates
            .iter()
            .map(|g| (g.moves.as_slice(), &g.versions, &g.open))
    }

    /// Answer `id`; false when its caller already left.
    pub fn answer(&mut self, id: ReplyId, reply: OperationReply) -> bool {
        if let Some(watch) = self.publication_pending.remove(&id) {
            if let OperationReply::Applied(pages) = &reply {
                let watch = Arc::new(watch);
                for (key, version) in pages {
                    self.publication_versions
                        .insert(key.clone(), (*version, watch.clone()));
                }
            }
        }
        match self.replies.get_mut(&id) {
            Some(slot) => {
                slot.reply = Some(reply);
                true
            }
            None => false,
        }
    }

    pub fn watch_publications(
        &mut self,
        id: ReplyId,
        sink: Arc<Mutex<BTreeSet<PageId>>>,
        names: BTreeMap<PageKey, Vec<PageId>>,
        bytes: BTreeMap<PageKey, Text>,
    ) {
        self.publication_pending
            .insert(id, PublicationWatch { sink, names, bytes });
    }

    /// The guarded rename actually published this version, even if a later
    /// sync fails. Independent of reply slots: a caller may already be gone.
    pub fn renamed(&mut self, key: &str, version: u64, bytes: Option<&[u8]>) {
        if self
            .publication_versions
            .get(key)
            .is_some_and(|(v, watch)| {
                *v <= version && watch.bytes.get(key).map(|bytes| bytes.as_deref()) == Some(bytes)
            })
        {
            let (_, watch) = self.publication_versions.remove(key).unwrap();
            let mut sink = watch.sink.lock().unwrap_or_else(|p| p.into_inner());
            sink.extend(watch.names.get(key).into_iter().flatten().cloned());
        }
    }

    /// Install a rename's order at its terminal. No chaining: its pages
    /// touch no other running order (`touches`).
    pub fn install(&mut self, gates: Option<Gates>) {
        if let Some(gates) = &gates {
            self.renames.extend(gates.versions.values());
            for (dst, src) in &gates.moves {
                // A later move back into an old source replaces that
                // handoff; do not retain a cycle between reused keys.
                self.release_receivers.remove(dst);
                self.release_receivers.insert(src.clone(), dst.clone());
                self.carried.insert(src.clone(), (dst.clone(), None));
            }
        }
        self.gates.extend(gates);
    }

    pub fn releases_to(&self, source: &str, receiver: &str) -> bool {
        self.release_receivers
            .get(source)
            .is_some_and(|dst| dst == receiver)
    }

    pub fn released(&mut self, key: &str) {
        self.release_receivers.remove(key);
        self.carried.remove(key);
    }

    /// Whether what gave `key` `version` still writes it: a rename only while it runs.
    pub fn runs(&self, key: &str, version: u64) -> bool {
        !self.renames.contains(&version) || self.gates.iter().any(|g| g.open.contains(key))
    }

    /// Whether `key`'s save waits for another page's witness.
    pub fn gated(&self, key: &str) -> bool {
        self.gates.iter().any(|g| g.gates(key))
    }

    /// D4 with no chaining: an operation over any page of a running order,
    /// witnessed or discarded ones included, waits until that order ends.
    pub fn touches(&self, keys: &BTreeSet<PageKey>) -> bool {
        keys.iter()
            .any(|key| self.gates.iter().any(|g| g.versions.contains_key(key)))
    }

    /// The new page, and its text, that taking `source`'s file away rests on.
    pub fn carrier(&self, source: &str) -> Option<&(PageKey, Option<Text>)> {
        self.carried.get(source)
    }

    /// The pages of the running rename whose unwritten new page is `key`, at
    /// the versions it gave them: giving that page up gives them all up.
    pub fn rename_of(&self, key: &str) -> Option<&BTreeMap<PageKey, u64>> {
        let unwritten = |g: &&Gates| g.receiver(key) && g.open.contains(key);
        Some(&self.gates.iter().find(unwritten)?.versions)
    }

    /// The old page of the running move whose unwritten new page is `key`.
    pub fn partner(&self, key: &str) -> Option<&PageKey> {
        self.gates
            .iter()
            .filter(|g| g.open.contains(key))
            .find_map(|g| g.moves.iter().find(|(dst, _)| dst == key))
            .map(|(_, src)| src)
    }

    /// `key` published `version` (its save's directory sync completed).
    pub fn published(&mut self, key: &str, version: u64, bytes: &Text) {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::host_publication_probes(self.replies.len() + self.gates.len());
        for slot in self.replies.values_mut() {
            if let Some(OperationReply::Applied(pages)) = &slot.reply {
                if pages.get(key).is_some_and(|v| version >= *v) {
                    slot.witnessed.insert(key.into());
                }
            }
        }
        self.written(key, version, bytes);
    }

    /// `key`'s file held what `version` gave it: the order goes on, also when
    /// another program has written that file since.
    fn written(&mut self, key: &str, version: u64, bytes: &Text) {
        self.carried.remove(key);
        for (_, text) in self.carried.values_mut().filter(|(dst, _)| dst == key) {
            *text = Some(bytes.clone());
        }
        for g in &mut self.gates {
            if g.versions.get(key).is_some_and(|v| version >= *v) {
                g.open.remove(key);
            }
        }
        self.gates.retain(|g| !g.open.is_empty());
    }

    /// `key`'s file has what `version` gave it, but by another program's write:
    /// that replaced Tine's own before it was read back, or needs none of
    /// Tine's. No success for its caller, and the order goes on.
    pub fn replaced(&mut self, key: &str, version: u64, bytes: &Text) {
        self.supersede(key);
        self.written(key, version, bytes);
    }

    /// The publication consumer successfully indexed an own save. Keep this
    /// separate from `published`: the rename's disk ordering uses that
    /// witness, while its caller waits for the live view as well.
    pub fn indexed(&mut self, key: &str, version: u64) {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::host_publication_probes(self.replies.len());
        for slot in self.replies.values_mut() {
            if let Some(OperationReply::Applied(pages)) = &slot.reply {
                if pages.get(key).is_some_and(|v| version >= *v) {
                    slot.indexed.insert(key.into());
                }
            }
        }
    }

    /// An answered, unwitnessed `key` changed under its caller: a Discard,
    /// or a submit resurrecting a deletion.
    pub fn supersede(&mut self, key: &str) {
        for slot in self.replies.values_mut() {
            if let Some(OperationReply::Applied(pages)) = &slot.reply {
                if pages.contains_key(key) && !slot.witnessed.contains(key) {
                    slot.superseded.get_or_insert_with(|| key.into());
                }
            }
        }
    }

    /// `key` no longer is what its rename made of it: discarded, kept beside
    /// a changed new page, or typed on again (its save still looks at the new
    /// page). An unwritten new page ends the whole order; any other leaves it.
    pub fn discarded(&mut self, key: &str, typed: bool) {
        self.supersede(key);
        self.carried.retain(|old, _| typed || old != key);
        for g in &mut self.gates {
            if g.receiver(key) && g.open.contains(key) {
                g.open.clear();
                for (_, src) in &g.moves {
                    self.carried.remove(src);
                }
            }
            g.open.remove(key);
        }
        self.gates.retain(|g| !g.open.is_empty());
    }

    /// A stop ends every order; slots stay with their callers, who see the
    /// stopped or relaunched host.
    pub fn stop(&mut self) {
        self.gates.clear();
        self.renames.clear();
        self.carried.clear();
        self.release_receivers.clear();
        self.publication_pending.clear();
        self.publication_versions.clear();
    }
}

impl<F: HostIo> Host<F> {
    /// Discard (SPEC read table): the page takes its disk bytes, held at risk
    /// only while those are the bytes it or its draft already had. A running
    /// rename's unwritten new page gives up the whole rename: each other page
    /// that still holds what the rename made of it takes its disk bytes too,
    /// but another new page only while its old page still has the text it came
    /// from (`keeps`). `version` names the text given up; an answer for another one
    /// decides nothing. Refused when a read fails (SPEC-s2 §4.11 "discard failed"),
    /// these pages' included. In-scope scenario: a disk error.
    /// `keep` answers for a text that waits without a file: only while it does.
    pub(super) fn discard(&mut self, request: &Request, version: u64, keep: Option<bool>) {
        let key = &request.page;
        if !self.pages.contains_key(key) {
            return self.refused(request, key, Refusal::NotHeld);
        }
        let Ok(bytes) = self.fs.read_page(key) else {
            return self.refused(request, key, Refusal::ReadFailed);
        };
        if keep.is_some() {
            self.adopt_read(key, bytes.clone());
        }
        let mut page = self.pages[key].clone();
        let waits = keep.is_none() || bytes.is_none() && page.conflict;
        if page.version != version || !waits {
            return self.refused(request, key, Refusal::Stale);
        }
        if keep == Some(true) {
            self.version = self.next_version();
            page.resolve(page.buf.clone(), None, self.version);
            self.set_submitted(key, page);
            return self.answer(request, key, true);
        }
        let mut given_up = vec![];
        let rename = self.order.rename_of(key).cloned().unwrap_or_default();
        for other in rename.keys().filter(|other| *other != key) {
            if !self.as_made(other, &rename) || self.pages[other].clean() {
                continue;
            }
            let old = self.order.partner(other).cloned();
            let gone = match old.map_or(Ok(true), |old| self.keeps(&old, &rename)) {
                Ok(false) => continue,
                Ok(true) => self.fs.read_page(other),
                Err(e) => Err(e),
            };
            let Ok(bytes) = gone else {
                return self.refused(request, key, Refusal::ReadFailed);
            };
            given_up.push((other, self.pages[other].clone(), bytes));
        }
        self.take_disk(key, page, bytes);
        // The discarded page first: a waiting caller hears the page the user
        // discarded, not one that went with it.
        self.order.discarded(key, false);
        for (other, page, bytes) in given_up {
            self.take_disk(other, page, bytes);
        }
        rename.keys().for_each(|other| self.reindex_owed(other));
        self.answer(request, key, false);
    }

    pub(super) fn take_disk(&mut self, key: &str, page: Page, bytes: Text) {
        let hold = page.risk
            && (page.buf == bytes || self.draft_of(key).is_some_and(|draft| draft.bytes == bytes));
        self.version = self.next_version();
        let mut page = Self::initial_page(bytes, self.version);
        if hold {
            page.hold();
        }
        self.set_page(key, Some(page));
    }

    /// Register the caller's slot for the operation this locked step just
    /// admitted (Finding B), before anything can answer it.
    pub(super) fn register_reply(&mut self) -> Option<ReplyId> {
        let worker = self.worker.as_ref()?;
        let Some(Application::Operation {
            reply: Reply::Caller(id),
            ..
        }) = &worker.application
        else {
            return None;
        };
        let id = *id;
        self.order.register(id);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publication_receipt_survives_a_late_draft_answer_and_removed_caller() {
        let mut order = Order::default();
        let id = order.allocate(1);
        let sink = Arc::new(Mutex::new(BTreeSet::new()));
        order.register(id);
        order.watch_publications(
            id,
            sink.clone(),
            BTreeMap::from([("p".into(), vec![PageId::from("pages/p.md")])]),
            BTreeMap::from([("p".into(), Some(Arc::from(&b"U"[..])))]),
        );
        // Uncertain/Late caller leaves before the draft worker completes.
        assert!(order.remove(id));
        assert!(!order.answer(
            id,
            OperationReply::Applied(BTreeMap::from([("p".into(), 7)]))
        ));
        assert!(sink.lock().unwrap().is_empty());
        order.renamed("p", 7, Some(b"U"));
        assert_eq!(
            *sink.lock().unwrap(),
            BTreeSet::from([PageId::from("pages/p.md")])
        );
        assert!(order.publication_pending.is_empty());
        assert!(order.publication_versions.is_empty());
        assert_eq!(order.slots(), 0);
    }

    #[test]
    fn a_newer_publication_is_not_a_receipt_for_unpublished_pull_bytes() {
        let mut order = Order::default();
        let id = order.allocate(1);
        let sink = Arc::new(Mutex::new(BTreeSet::new()));
        order.watch_publications(
            id,
            sink.clone(),
            BTreeMap::from([("p".into(), vec![PageId::from("pages/p.md")])]),
            BTreeMap::from([("p".into(), Some(Arc::from(&b"U"[..])))]),
        );
        order.answer(
            id,
            OperationReply::Applied(BTreeMap::from([("p".into(), 7)])),
        );
        order.renamed("p", 8, Some(b"H"));
        assert!(sink.lock().unwrap().is_empty());
        // A coalesced/newer save of U still counts as U's publication.
        order.renamed("p", 9, Some(b"U"));
        assert_eq!(
            *sink.lock().unwrap(),
            BTreeSet::from([PageId::from("pages/p.md")])
        );
        assert!(order.publication_versions.is_empty());
    }

    fn order(moves: &[(&str, &str)], pages: &[&str]) -> Order {
        let versions = pages.iter().map(|p| (p.to_string(), 1)).collect();
        let moves = moves
            .iter()
            .map(|(d, s)| (d.to_string(), s.to_string()))
            .collect();
        let mut order = Order::default();
        order.install(Some(Gates::new(moves, versions)));
        order
    }

    /// With one move the rule is the pre-S2 one exactly: a referrer waits
    /// for `dst`, `src` waits for every other page. Every subset of
    /// witnessed pages of a move with two referrers.
    #[test]
    fn one_move_gates_as_before() {
        let pages = ["d", "s", "r1", "r2"];
        for witnessed in 0..16u32 {
            let open: BTreeSet<PageKey> = pages
                .iter()
                .enumerate()
                .filter(|(i, _)| witnessed & (1 << i) == 0)
                .map(|(_, p)| p.to_string())
                .collect();
            let mut o = order(&[("d", "s")], &pages);
            o.gates[0].open = open.clone();
            for key in pages {
                let before = open.contains(key)
                    && key != "d"
                    && (open.contains("d") || (key == "s" && open.len() > 1));
                assert_eq!(o.gated(key), before, "{key} with open {open:?}");
            }
        }
    }

    /// Two moves and a referrer (a namespace rename): no receiver waits, the
    /// referrer waits while any receiver is open, a source while any
    /// non-source page is open.
    #[test]
    fn several_moves_order_receivers_then_others_then_sources() {
        let pages = ["d1", "d2", "s1", "s2", "r"];
        let mut o = order(&[("d1", "s1"), ("d2", "s2")], &pages);
        assert!(!o.gated("d1") && !o.gated("d2"));
        assert!(o.gated("r") && o.gated("s1") && o.gated("s2"));
        o.published("d1", 1, &None);
        assert!(o.gated("r"), "d2 is still open");
        o.published("d2", 1, &None);
        assert!(!o.gated("r") && o.gated("s1") && o.gated("s2"));
        o.published("r", 1, &None);
        assert!(!o.gated("s1") && !o.gated("s2"), "only sources are left");
        o.published("s1", 1, &None);
        o.published("s2", 1, &None);
        assert!(o.gates.is_empty());
    }

    /// A new page given up before it is written ends the whole order.
    #[test]
    fn a_discarded_receiver_ends_the_whole_rename() {
        let pages = ["d1", "d2", "s1", "s2", "r"];
        let mut o = order(&[("d1", "s1"), ("d2", "s2")], &pages);
        assert_eq!(o.partner("d2").map(String::as_str), Some("s2"));
        assert_eq!(o.partner("r"), None);
        assert_eq!(o.rename_of("d1").map(BTreeMap::len), Some(5));
        assert_eq!(o.rename_of("s1"), None);
        o.published("d2", 1, &None);
        assert_eq!(o.rename_of("d2"), None, "written: only itself");
        o.discarded("d1", false);
        assert!(o.gates.is_empty() && o.carried.is_empty());
    }

    /// Text typed on an old page waits for nothing, but its save still rests
    /// on the new page once that is written; the links still wait.
    #[test]
    fn a_source_typed_on_again_leaves_the_order() {
        let mut o = order(&[("d", "s")], &["d", "s", "r"]);
        o.discarded("s", true);
        assert!(!o.gated("s") && o.gated("r"));
        assert_eq!(o.carrier("s"), Some(&("d".into(), None)));
        o.published("d", 1, &None);
        assert!(!o.gated("r") && o.carrier("s") == Some(&("d".into(), Some(None))));
        o.published("s", 2, &None);
        assert!(o.carrier("s").is_none());
    }
}
