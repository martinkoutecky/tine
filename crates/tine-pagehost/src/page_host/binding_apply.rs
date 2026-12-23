//! A feature's planned write as one host operation (host-only-writer P2,
//! DESIGN §3.1): the feature computes every page's new bytes from the bytes
//! it read, and the host admits the whole set at once only if each page
//! still holds those bytes, then drafts, versions and publishes it as a
//! rename's operation. Nothing is fenced while the feature plans.
use super::driver::{Deadline, State, Unanswered, Wait};
use super::retained::{self, ReplySlot, Settled, OPERATION_WAIT};
use super::*;

type HostState = State<ProductionIo, SystemClock>;

/// Held input used to select an operation's write set. Admission checks the
/// entire set again, including pages excluded because their input was unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostInputs(
    u64,
    BTreeMap<String, (PageId, Option<Arc<[u8]>>, u64, bool)>,
);

impl HostInputs {
    /// Each held page's current spelling, buffer and saved-input status.
    pub fn pages(&self) -> impl Iterator<Item = (&PageId, Option<&[u8]>, bool)> {
        self.1
            .values()
            .map(|(id, text, _, clean)| (id, text.as_deref(), *clean))
    }

    pub(super) fn current<F: HostIo>(&self, host: &Host<F>) -> bool {
        self.0 == host.incarnation
            && self.1.len() == host.pages.len()
            && self.1.iter().all(|(key, (id, text, version, clean))| {
                host.pages.get(key).is_some_and(|page| {
                    page.buf == *text
                        && page.version == *version
                        && page.clean() == *clean
                        && host.fs.spelling(key) == id.as_str()
                })
            })
    }
}

/// Why a host operation did not apply, or did not finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyRefusal {
    /// A page has unsaved input (`Input::Refuse`), or its save cannot
    /// complete (`Input::Flush`: a conflict or a persistent save error).
    Unsaved {
        /// The page ID of the refused operation participant.
        participant: PageId,
        /// The held page's current spelling for display.
        spelling: PageId,
    },
    /// A page no longer holds the content the operation was planned from,
    /// or could not be read: the feature replans. In-scope scenario: the
    /// window, an external editor or a sync service changed the file.
    Changed,
    /// Not admitted within `OPERATION_WAIT`: other work held its pages.
    Busy,
    /// Not an operation this host can run: a path that is not a page of
    /// this graph, a page named twice, a move that is not a move, no edit
    /// kind, or a host that stopped. Nothing changed.
    Refused,
    /// The operation's draft could not be written: nothing changed.
    /// In-scope scenario: a full disk or an app-data disk error.
    DraftFailed,
    /// Admitted, but this page could not be written (a conflict or a
    /// persistent save error); the operation completes once it can.
    Unwritten(PageId),
    /// Applied, but this page was discarded or edited back before it
    /// published: a later edit decides it.
    Superseded(PageId),
    /// No answer or no publication within `OPERATION_WAIT`, or the host
    /// stopped: the operation may still complete.
    Uncertain,
    /// A folded entry move may be live, but the whole rename did not
    /// confirm completion. Retry an ordinary rename to the intended name.
    SpellingIncomplete,
}

/// What one admission attempt came to.
enum Admitted {
    Slot(ReplySlot),
    /// These pages have unsaved input; with `Input::Flush`, wait for their
    /// saves holding nothing, then try again.
    Unsaved(BTreeSet<PageKey>),
}

impl PageHost {
    /// Capture held input without reading disk or saving typed text. A feature
    /// selecting from it attaches the snapshot to its resulting operation.
    pub fn inputs(&self) -> Result<HostInputs, ApplyRefusal> {
        self.driver
            .shared
            .read(|state: &HostState| {
                let host = &state.progress.host;
                HostInputs(
                    host.incarnation,
                    host.pages
                        .iter()
                        .map(|(key, page)| {
                            (
                                key.clone(),
                                (
                                    PageId::from(host.fs.spelling(key)),
                                    page.buf.clone(),
                                    page.version,
                                    page.clean(),
                                ),
                            )
                        })
                        .collect(),
                )
            })
            .map_err(|_| ApplyRefusal::Refused)
    }

    /// Run `op` as one host operation (DESIGN §3.1). Admission is one
    /// decision on the driver under the operation's path locks: unsaved
    /// input refuses (`Input::Refuse`) or is saved first (`Input::Flush`);
    /// a page busy in another operation waits, at most
    /// `OPERATION_WAIT` from entry (`Busy`), while a flush waits for the
    /// save as an operation's does (`bounded`: past the deadline
    /// only a page held by a rename refuses); a page whose content is not
    /// the operation's expected content refuses (`Changed`). Then waits
    /// for the operation's answer and every page's publication, as
    /// `rename` does.
    pub fn apply(&self, op: HostOp) -> Result<(), ApplyRefusal> {
        self.apply_with_inputs(op, None)
    }

    /// Run `op` guarded by an optional held-input snapshot (`HostInputs`).
    pub fn apply_with_inputs(
        &self,
        mut op: HostOp,
        inputs: Option<HostInputs>,
    ) -> Result<(), ApplyRefusal> {
        // The plan's knowledge of its pages is its caller's: not held through
        // the operation (a page's Document is as large as the page).
        drop(std::mem::take(&mut op.saved));
        // Validate kinds at their admission owner, including before a
        // folded wrapper can move an entry. The wrapper forwards them intact.
        if op.kinds.is_empty() {
            return Err(ApplyRefusal::Refused);
        }
        // A folding volume has one key for both spellings. Its content is
        // an ordinary operation; the byte-preserving entry move runs on the
        // driver before that operation is admitted (S3, no new draft record).
        let mut spellings = Vec::new();
        let mut distinct_case_entries = BTreeSet::new();
        for (dst, src) in &op.moves {
            let source = self.try_identify(src).ok_or(ApplyRefusal::Refused)?;
            let target = self.try_identify(dst).ok_or(ApplyRefusal::Refused)?;
            // Single-page policy keeps distinct entries on sensitive volumes,
            // including source-trash custody. Carry local absence through
            // registration; other operations retain their entry-first policy.
            let sensitive_case_move = tine_names::file_kind::case_only(&src.file(), &dst.file())
                && !target.2
                && tine_engine::check_admission(
                    &self.store,
                    &dst.file(),
                    None,
                    Some(&src.file()),
                    false,
                )
                .is_ok_and(|absent| absent);
            if op.separate_case_entries && sensitive_case_move && source.0 != target.0 {
                distinct_case_entries.extend([src.clone(), dst.clone()]);
            }
            if source.0 == target.0 || (sensitive_case_move && !op.separate_case_entries) {
                spellings.push((dst.clone(), src.clone(), source.0, source.1));
            }
        }
        if !spellings.is_empty() {
            return self.apply_spellings(op, spellings, inputs);
        }
        let ended = || ApplyRefusal::Refused;
        let mut effects = BTreeMap::new();
        let mut spellings = BTreeMap::new();
        for (page, effect, expected) in &op.pages {
            let (key, spelling, _, proved) = self.try_identify(page).ok_or_else(ended)?;
            // `open`'s invalid-target refusal: a path that is not a page file
            // of this graph, or reaches outside it through a symlink, writes
            // nothing. In-scope scenarios: a plugin or a frontend defect
            // passing a path; an imported graph holding a symlinked folder
            // (REVIEW P2 round 2, finding 1).
            if !self.store.host_seam().valid_page_spot(&spelling) {
                return Err(ApplyRefusal::Refused);
            }
            // A path that only collides with a registered entry, unproved,
            // is not the page the feature planned from (DESIGN §3.1).
            if !proved && !distinct_case_entries.contains(page) {
                return Err(ApplyRefusal::Changed);
            }
            self.try_register(&key, &spelling).ok_or_else(ended)?;
            let new = match effect {
                Effect::Write(bytes) => Some(bytes.clone()),
                Effect::Delete => None,
            };
            let old = match expected {
                Expected::Bytes(bytes) => Some(bytes.clone()),
                Expected::Absent => None,
            };
            // Two spellings of one entry (a case-folding volume) are one page.
            if effects.insert(key.clone(), (new, old)).is_some() {
                return Err(ApplyRefusal::Refused);
            }
            spellings.insert(page.clone(), key);
        }
        // A move deletes its source, planned from its bytes, and writes its
        // receiver; the host checks the same shape, so a refusal under its
        // state is only ever a changed page.
        let mut moved = Vec::new();
        let mut in_a_move = BTreeSet::new();
        for (dst, src) in &op.moves {
            match (spellings.get(dst), spellings.get(src)) {
                (Some(dst), Some(src))
                    if dst != src
                        && matches!(effects.get(src), Some((None, Some(_))))
                        && matches!(effects.get(dst), Some((Some(_), _)))
                        && in_a_move.insert(dst.clone())
                        && in_a_move.insert(src.clone()) =>
                {
                    moved.push((dst.clone(), src.clone()));
                }
                _ => return Err(ApplyRefusal::Refused),
            }
        }
        // OG-RULES Rule 8 (A-K1): an operation records the edit kinds it names.
        if effects.is_empty() || op.kinds.is_empty() {
            return Err(ApplyRefusal::Refused);
        }
        let op_view = op.view();
        let creations: Vec<_> = op
            .pages
            .iter()
            .filter_map(|(page, effect, expected)| {
                if !matches!((effect, expected), (Effect::Write(_), Expected::Absent)) {
                    return None;
                }
                let check = op.creation_check(page);
                let name = check.and_then(|(name, _)| name.map(str::to_owned));
                // Slot rules belong to the original transaction step. Move
                // ordering declared by a feature cannot replace a Save's rules.
                let source = check.and_then(|(_, source)| source.cloned());
                Some((page.file(), name, source))
            })
            .collect();
        let keys: BTreeSet<PageKey> = effects.keys().cloned().collect();
        let relink = op.relinker(&self.store).map(|rewrite| {
            Arc::new(Relink {
                rewrite: Box::new(rewrite),
                kinds: op.kinds.clone(),
            })
        });
        let (policy, kinds) = (op.policy, op.kinds);
        let mut deadline = tine_base::clock::Instant::now() + OPERATION_WAIT;
        let shared = Arc::downgrade(&self.driver.shared);
        let effects = Arc::new(effects);
        let store = self.store.clone();
        let publications = op.publications.clone();
        let save_rules: Vec<_> = creations
            .iter()
            .map(|(file, name, source)| {
                let key = spellings[&PageId::from(file.as_str())].clone();
                (
                    key.clone(),
                    effects[&key].0.clone(),
                    name.clone(),
                    source.clone(),
                )
            })
            .collect();
        let journal = op
            .journal_create
            .map(|(page, day)| (spellings[&page].clone(), page, day));
        let participants = Arc::new(
            spellings
                .into_iter()
                .map(|(page, key)| (key, page))
                .collect::<BTreeMap<_, _>>(),
        );
        let slot = loop {
            let (effects, admission_keys, moved) = (effects.clone(), keys.clone(), moved.clone());
            let kinds = kinds.clone();
            let shared = shared.clone();
            let store = store.clone();
            let creations = creations.clone();
            let view = op_view.clone();
            let save_rules = save_rules.clone();
            let publications = publications.clone();
            let admission_pages = participants.clone();
            let inputs = inputs.clone();
            let unsent = op.unsent.clone();
            let journal = journal.clone();
            let relink = relink.clone();
            let admit = move |state: &mut HostState| {
                let keys = &admission_keys;
                let host = &state.progress.host;
                if !host.alive {
                    return Wait::Ready(Err(ApplyRefusal::Refused));
                }
                if inputs.as_ref().is_some_and(|inputs| !inputs.current(host)) {
                    return Wait::Ready(Err(ApplyRefusal::Changed));
                }
                // The planner's receipt snapshot may predate an older
                // Uncertain operation's publication and a window undo.
                // Admission and guarded publication hold this same driver
                // state, so an overlapping retry cannot admit stale work.
                if publications.as_ref().is_some_and(|sink| {
                    let paths = sink.lock().unwrap_or_else(|p| p.into_inner());
                    admission_pages.values().any(|page| paths.contains(page))
                }) {
                    return Wait::Ready(Err(ApplyRefusal::Changed));
                }
                if !store.host_seam().view_current(&view) {
                    return Wait::Ready(Err(ApplyRefusal::Changed));
                }
                if let Some(why) =
                    retained::unsent(host, &unsent, &admission_pages, std::iter::empty())
                {
                    return Wait::Ready(Err(why));
                }
                {
                    let mut unsaved = retained::unsaved(host, keys);
                    if let Some(key) = unsaved.next() {
                        if policy == Input::Refuse {
                            return Wait::Ready(Err(ApplyRefusal::Unsaved {
                                participant: admission_pages[key].clone(),
                                spelling: PageId::from(host.fs.spelling(key)),
                            }));
                        }
                        return Wait::Ready(Ok(Admitted::Unsaved(
                            std::iter::once(key).chain(unsaved).cloned().collect(),
                        )));
                    }
                }
                // C3 is a binding pre-admission refusal (s33 stutter). Run
                // under the same path locks, before Host::apply can record it.
                if !creations.is_empty() {
                    if state.progress.host.lacks_locks(keys) {
                        return Wait::Until(None);
                    }
                    if let Some(refusal) = creation_refusal(&store, &creations) {
                        return Wait::Ready(Err(refusal));
                    }
                }
                let day_proposal = match journal.as_ref() {
                    Some((key, page, day)) => {
                        match store.host_seam().admit_journal_proposal(*day, page) {
                            Ok(Ok(proposal)) => Some((key, proposal)),
                            _ => return Wait::Ready(Err(ApplyRefusal::Changed)),
                        }
                    }
                    None => None,
                };
                let (disposition, reply) = state.progress.with_host(|host| {
                    let disposition = host.apply(&effects, &moved);
                    let pending = disposition == Disposition::Pending;
                    if pending {
                        if let Some((key, proposal)) = day_proposal {
                            host.fs.day_proposals.insert(key.clone(), proposal);
                        }
                        for (key, bytes, name, source) in &save_rules {
                            host.fs
                                .note_creation(key, bytes.clone(), name.clone(), source.clone());
                        }
                    }
                    let reply = pending.then(|| host.register_reply()).flatten();
                    if let (Some(id), Some(sink)) = (reply, publications.clone()) {
                        host.order.watch_publications(
                            id,
                            sink,
                            admission_pages
                                .iter()
                                .map(|(key, page)| (key.clone(), vec![page.clone()]))
                                .collect(),
                            effects
                                .iter()
                                .map(|(key, (bytes, _))| (key.clone(), bytes.clone()))
                                .collect(),
                        );
                    }
                    (disposition, reply)
                });
                if state.progress.host.lock_request.is_some() {
                    // It runs again under its path locks.
                    return Wait::Until(None);
                }
                match (disposition, reply) {
                    (Disposition::Pending, Some(id)) => {
                        // OG-RULES Rule 8 (A-K1): the feature's own kinds.
                        for kind in &kinds {
                            state.book.took(keys.iter().cloned(), *kind);
                        }
                        if let Some(relink) = &relink {
                            let linking = (effects.iter())
                                .filter(|(_, (new, old))| new.is_some() && old.is_some());
                            let linking = linking.map(|(key, _)| (key.clone(), relink.clone()));
                            state.book.relinks.extend(linking);
                        }
                        Wait::Ready(Ok(Admitted::Slot(ReplySlot::new(shared.clone(), id))))
                    }
                    (Disposition::Waiting | Disposition::Pending, _) => {
                        let now = tine_base::clock::Instant::now();
                        if now >= deadline {
                            return Wait::Ready(Err(ApplyRefusal::Busy));
                        }
                        let pause = now + std::time::Duration::from_millis(100);
                        Wait::Until(Some(pause.min(deadline)))
                    }
                    // Every key is registered and unsaved input was ruled out
                    // under this state: the host answers Stale for a page whose
                    // content is not the expected one, Refused for one it could
                    // not read.
                    _ => Wait::Ready(Err(ApplyRefusal::Changed)),
                }
            };
            let admitted = self
                .driver
                .shared
                .locked_wait(Deadline::At(deadline), admit);
            match admitted {
                Ok(Ok(Admitted::Slot(slot))) => break slot,
                Ok(Ok(Admitted::Unsaved(pages))) => {
                    match self.flush(&pages, &keys, deadline) {
                        // The flush waits for a save as long as it runs; the
                        // admission after it gets a whole budget again
                        // (REVIEW P2 round 2, finding 2).
                        Ok(()) => {
                            deadline = tine_base::clock::Instant::now() + OPERATION_WAIT;
                            continue;
                        }
                        Err(FlushRefusal::Unsaved(key, spelling)) => {
                            return Err(ApplyRefusal::Unsaved {
                                participant: participants[&key].clone(),
                                spelling,
                            });
                        }
                        Err(FlushRefusal::Busy) => return Err(ApplyRefusal::Busy),
                    }
                }
                Ok(Err(refusal)) => return Err(refusal),
                // Not admitted: other work held its pages, or a path lock.
                Err(Unanswered::Withdrawn) => return Err(ApplyRefusal::Busy),
                // Admission was under way: it may complete.
                Err(Unanswered::Late) => return Err(ApplyRefusal::Uncertain),
                Err(Unanswered::Ended) => return Err(ApplyRefusal::Refused),
            }
        };
        match self.settle(&slot, None, deadline) {
            Settled::Applied => Ok(()),
            Settled::DraftFailed => Err(ApplyRefusal::DraftFailed),
            Settled::Unwritten(page) => Err(ApplyRefusal::Unwritten(self.spelling(&page))),
            Settled::Superseded(page) => Err(ApplyRefusal::Superseded(self.spelling(&page))),
            Settled::Uncertain => Err(ApplyRefusal::Uncertain),
        }
    }

    /// Save `pages`' unsaved input now, waiting as `apply`'s
    /// `Input::Flush` does: a feature planning an operation from the store
    /// first makes every page it reads hold its saved bytes, because a page
    /// that exists only as typed input reads as absent (REVIEW P2). Then the
    /// plan's expected bytes are the page's, and input typed after this is
    /// `apply`'s to flush. `Unsaved` names a page whose save cannot
    /// complete (a conflict or a persistent save error).
    pub fn flush_input(&self, pages: &[PageId]) -> Result<(), ApplyRefusal> {
        // `apply`'s invalid-target refusal, as `open`'s.
        if pages
            .iter()
            .any(|page| !self.store.host_seam().valid_page_spot(page))
        {
            return Err(ApplyRefusal::Refused);
        }
        let participants = self.register_all(pages).ok_or(ApplyRefusal::Refused)?;
        let keys = participants.keys().cloned().collect();
        let deadline = tine_base::clock::Instant::now() + OPERATION_WAIT;
        self.flush(&keys, &keys, deadline)
            .map_err(|refusal| match refusal {
                FlushRefusal::Unsaved(key, spelling) => ApplyRefusal::Unsaved {
                    participant: participants[&key].clone(),
                    spelling,
                },
                FlushRefusal::Busy => ApplyRefusal::Busy,
            })
    }
}

/// A rename's rewrite of a linking page, kept in memory while the rename
/// runs. A page that is in conflict then does not take it, so it is applied
/// to whatever text the user keeps.
pub(super) struct Relink {
    rewrite: Rewriter,
    kinds: Vec<EditKind>,
}

type Rewriter =
    Box<dyn Fn(&PageId, &[u8], &BTreeMap<String, bool>) -> Option<Arc<[u8]>> + Send + Sync>;

impl<F: BindingIo, C: Clock> State<F, C> {
    /// Give one linking page whose conflict was answered the rewrite its
    /// rename meant for it, as an operation of its own, once the text the
    /// user kept is saved and the rename has ended. None: nothing to do now.
    pub(in crate::page_host) fn relink(&mut self) -> Option<Disposition> {
        let host = &self.progress.host;
        if host.worker.is_some() || self.progress.stopping.is_some() {
            return None;
        }
        let (key, old) = (self.book.unlinked.iter())
            .find_map(|key| Some((key.clone(), host.holding(key).at_rest()?.clone())))?;
        let relink = self.book.relinks.get(&key).cloned();
        let new = (relink.as_ref().zip(old.as_deref())).and_then(|(relink, old)| {
            let held = (host.pages.iter())
                .map(|(key, page)| (host.fs.spelling(key), page.buf.is_some()))
                .collect();
            (relink.rewrite)(&PageId::from(host.fs.spelling(&key)), old, &held)
        });
        let mut result = Disposition::Disabled;
        if new.is_some() && new != old {
            let effects = BTreeMap::from([(key.clone(), (new, old))]);
            result = self.progress.with_host(|host| host.apply(&effects, &[]));
            if result == Disposition::Waiting {
                return self.progress.host.lock_request.is_some().then_some(result);
            }
        }
        self.book.unlinked.remove(&key);
        match relink.filter(|_| result == Disposition::Pending) {
            // The entry stays until this is saved: a new conflict with it is
            // answered the same way.
            Some(relink) => {
                let kinds = relink.kinds.clone();
                for kind in &kinds {
                    self.book.took([key.clone()], *kind);
                }
            }
            None => drop(self.book.relinks.remove(&key)),
        }
        Some(Disposition::Applied)
    }
}

/// Binding C3: a creation whose name slot another file claims is refused.
/// The real binding and lockstep conformance both call this one predicate
/// before the inner host can draft or version an operation.
pub(in crate::page_host) fn creation_refusal(
    store: &tine_store::Store,
    creations: &[(
        tine_names::FileId,
        Option<String>,
        Option<tine_names::FileId>,
    )],
) -> Option<ApplyRefusal> {
    creations
        .iter()
        .any(|(file, name, source)| {
            tine_engine::check_admission(store, file, name.as_deref(), source.as_ref(), false)
                .is_err()
        })
        .then_some(ApplyRefusal::Changed)
}
