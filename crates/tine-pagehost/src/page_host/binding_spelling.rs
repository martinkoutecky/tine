//! Case-only moves on folding volumes (host-only-writer S3). Content is a
//! normal drafted HostOp, preceded by a byte-preserving driver command.
use super::driver::{Deadline, Unanswered, Wait};
use super::retained::OPERATION_WAIT;
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

impl PageHost {
    pub(super) fn apply_spellings(
        &self,
        mut op: HostOp,
        spellings: Vec<(PageId, PageId, PageKey, PageId)>,
        inputs: Option<HostInputs>,
    ) -> Result<(), ApplyRefusal> {
        let mut moves = Vec::new();
        let mut copies = Vec::new();
        let mut seen = BTreeSet::new();
        let mut planned = BTreeMap::new();
        for (page, effect, expected) in &op.pages {
            if planned
                .insert(page.clone(), (effect.clone(), expected.clone()))
                .is_some()
            {
                return Err(ApplyRefusal::Refused);
            }
        }
        let mut in_a_move = BTreeSet::new();
        for (dst, src) in &op.moves {
            if !matches!(planned.get(src), Some((Effect::Delete, Expected::Bytes(_))))
                || !matches!(planned.get(dst), Some((Effect::Write(_), _)))
                || !in_a_move.insert(src.clone())
                || !in_a_move.insert(dst.clone())
            {
                return Err(ApplyRefusal::Refused);
            }
        }
        let mut destinations = BTreeSet::new();
        // Collapse each folded move onto its single existing key. A
        // case-only namespace rename needs the same primitive per entry.
        // Duplicate pages and malformed move shapes refuse before either
        // content or entry changes. Content repeats its full admission later.
        for (dst, src, key, spelling) in spellings {
            if src != spelling || src == dst || !seen.insert(key.clone()) {
                return Err(ApplyRefusal::Changed);
            }
            let (
                Some((Effect::Delete, Expected::Bytes(old))),
                Some((Effect::Write(new), Expected::Absent)),
            ) = (planned.get(&src), planned.get(&dst))
            else {
                return Err(ApplyRefusal::Refused);
            };
            let (old, new) = (old.clone(), new.clone());
            if old != new {
                copies.push((src.clone(), old.clone()));
            }
            // Validate the actual directory alias before changing any text.
            // A separately listed symlink/hard link is never a spelling move.
            tine_engine::check_admission(&self.store, &dst.file(), None, Some(&src.file()), false)
                .map_err(|_| ApplyRefusal::Changed)?;
            planned.insert(
                src.clone(),
                (Effect::Write(new.clone()), Expected::Bytes(old.clone())),
            );
            planned.remove(&dst);
            destinations.insert(dst.clone());
            moves.push((src, dst, key, old));
        }
        op.pages = planned
            .into_iter()
            .map(|(page, (effect, expected))| (page, effect, expected))
            .collect();
        op.moves.retain(|(dst, _)| !destinations.contains(dst));
        op.retain_creation_checks(|p| !destinations.contains(p));
        // Keep the transaction rename's old-byte recovery copy before the
        // entry move or ordinary content operation can change live state.
        // This also checks clean input and every expected page, even when
        // no recovery copy is needed. Content still gets full admission.
        self.retain_spelling_bytes(&op, inputs, copies, destinations)?;
        let mut moved_pages = BTreeMap::new();
        for (src, dst, key, bytes) in moves {
            let unchanged = planned_bytes_equal(&op, &src, &bytes);
            let rev = self
                .move_spelling(
                    src.clone(),
                    dst.clone(),
                    key.clone(),
                    bytes,
                    op.view(),
                    op.publications.clone().map(|sink| (sink, unchanged)),
                )
                .map_err(|err| spelling_refusal(!moved_pages.is_empty(), err))?;
            // Only our own publication advances this view. A delivery
            // between commands still refuses at the next full view check.
            op.advance_view(rev);
            // The entry move already published unchanged destination bytes.
            // Do not submit them again: admission must exclude every path
            // already in this target's receipt set, including our own.
            if unchanged && op.publications.is_some() {
                self.report_spelling_kinds(&key, &op);
                op.pages.retain(|(page, ..)| page != &src);
            }
            moved_pages.insert(src, dst);
        }
        for (page, ..) in &mut op.pages {
            if let Some(dst) = moved_pages.get(page) {
                *page = dst.clone();
            }
        }
        if op.pages.is_empty() {
            Ok(())
        } else {
            self.apply(op)
                .map_err(|err| spelling_refusal(!moved_pages.is_empty(), err))
        }
    }

    /// An entry-only completion has no later content publication to deliver
    /// its kinds. Borrow the operation unchanged, and as the bridge does,
    /// call the sink outside driver/writer locks: it may query the store.
    fn report_spelling_kinds(&self, key: &PageKey, op: &HostOp) {
        (self.launch.kinds.lock().unwrap())(key, &op.kinds);
    }

    fn retain_spelling_bytes(
        &self,
        op: &HostOp,
        inputs: Option<HostInputs>,
        copies: Vec<(PageId, Arc<[u8]>)>,
        destinations: BTreeSet<PageId>,
    ) -> Result<(), ApplyRefusal> {
        let pages: Vec<_> = op.pages.iter().map(|(p, ..)| p.clone()).collect();
        if op.policy == Input::Flush {
            self.flush_input(&pages)?;
        }
        let mut participants = BTreeMap::new();
        for page in pages {
            let (key, spelling, _, proved) =
                self.try_identify(&page).ok_or(ApplyRefusal::Refused)?;
            if !self.store.host_seam().valid_page_spot(&spelling) {
                return Err(ApplyRefusal::Refused);
            }
            if !proved {
                return Err(ApplyRefusal::Changed);
            }
            self.try_register(&key, &spelling)
                .ok_or(ApplyRefusal::Refused)?;
            if participants.insert(key, page).is_some() {
                return Err(ApplyRefusal::Refused);
            }
        }
        let keys = participants.keys().cloned().collect();
        let view = op.view();
        let unsent = op.unsent.clone();
        let expected = op.pages.clone();
        let store = self.store.clone();
        let deadline = tine_base::clock::Instant::now() + OPERATION_WAIT;
        let retain = move |state: &mut State<ProductionIo, SystemClock>| {
            let Ok(writing) = store.host_seam().try_writing() else {
                return Wait::Until(Some(
                    tine_base::clock::Instant::now() + Duration::from_millis(10),
                ));
            };
            let host = &mut state.progress.host;
            if !host.alive || !host.admission_open {
                return Wait::Ready(Err(ApplyRefusal::Refused));
            }
            if inputs.as_ref().is_some_and(|inputs| !inputs.current(host)) {
                return Wait::Ready(Err(ApplyRefusal::Changed));
            }
            if !store.host_seam().view_current(&view) {
                return Wait::Ready(Err(ApplyRefusal::Changed));
            }
            if let Some(why) =
                super::retained::unsent(host, &unsent, &participants, destinations.iter())
            {
                return Wait::Ready(Err(why));
            }
            if let Some(key) = super::retained::unsaved(host, &keys).next() {
                return Wait::Ready(Err(ApplyRefusal::Unsaved {
                    participant: participants[key].clone(),
                    spelling: PageId::from(host.fs.spelling(key)),
                }));
            }
            if host.order.touches(&keys)
                || keys.iter().any(|key| host.busy(key))
                || host.lacks_locks(&keys)
            {
                return Wait::Until(Some(
                    tine_base::clock::Instant::now() + Duration::from_millis(10),
                ));
            }
            let checked: Vec<_> = expected
                .iter()
                .map(|(page, _, exp)| {
                    (
                        page.clone(),
                        match exp {
                            Expected::Bytes(bytes) => Some(bytes.as_ref()),
                            Expected::Absent => None,
                        },
                    )
                })
                .collect();
            if let Err(why) = tine_engine::retain_spelling_inputs(&writing, &checked, &copies) {
                return Wait::Ready(Err(match why {
                    Why::Conflict { .. } => ApplyRefusal::Changed,
                    _ => ApplyRefusal::Refused,
                }));
            }
            Wait::Ready(Ok(()))
        };
        match self
            .driver
            .shared
            .locked_wait(Deadline::At(deadline), retain)
        {
            Ok(result) => result,
            Err(Unanswered::Withdrawn) => Err(ApplyRefusal::Busy),
            Err(Unanswered::Late | Unanswered::Ended) => Err(ApplyRefusal::Uncertain),
        }
    }

    pub(super) fn move_spelling(
        &self,
        src: PageId,
        dst: PageId,
        key: PageKey,
        bytes: Arc<[u8]>,
        view: tine_store::host_seam::HostView,
        publications: Option<(Arc<Mutex<BTreeSet<PageId>>>, bool)>,
    ) -> Result<tine_store::GraphRev, ApplyRefusal> {
        // No buffer/lock handover to a caller: the driver checks clean and
        // expected bytes again under the key's path lock. A later window
        // edit, external editor or sync delivery is never overwritten.
        let store = self.store.clone();
        let lock = store.host_seam().page_lock(&dst);
        let deadline = tine_base::clock::Instant::now() + OPERATION_WAIT;
        let started = Arc::new(AtomicBool::new(false));
        let started_move = started.clone();
        let moved = move |state: &mut State<ProductionIo, SystemClock>| {
            // Never stall the driver on another thread's writer. The path
            // loop releases its locks on Until and tries again later.
            let Ok(writing) = store.host_seam().try_writing() else {
                return Wait::Until(Some(
                    tine_base::clock::Instant::now() + Duration::from_millis(10),
                ));
            };
            let host = &mut state.progress.host;
            if !host.alive || !host.admission_open {
                return Wait::Ready(Err(ApplyRefusal::Uncertain));
            }
            // Entry publication precedes content admission. Apply the same
            // retry exclusion here, under the publication-owning state,
            // before this command can move either spelling.
            if publications.as_ref().is_some_and(|(sink, _)| {
                let paths = sink.lock().unwrap_or_else(|p| p.into_inner());
                paths.contains(&src) || paths.contains(&dst)
            }) {
                return Wait::Ready(Err(ApplyRefusal::Changed));
            }
            if !store.host_seam().view_current(&view) || host.fs.spelling(&key) != src.as_str() {
                return Wait::Ready(Err(ApplyRefusal::Changed));
            }
            let keys = BTreeSet::from([key.clone()]);
            if super::retained::unsaved(host, &keys).next().is_some() {
                return Wait::Ready(Err(ApplyRefusal::Unsaved {
                    participant: src.clone(),
                    spelling: src.clone(),
                }));
            }
            if host.busy(&key) || host.order.touches(&keys) || host.lacks_locks(&keys) {
                return Wait::Until(Some(
                    tine_base::clock::Instant::now() + Duration::from_millis(10),
                ));
            }
            started_move.store(true, Ordering::Release);
            let result = tine_engine::respell_page(&writing, &key, &src, &dst, &bytes, || {
                if let Some((sink, unchanged)) = &publications {
                    let mut paths = sink.lock().unwrap_or_else(|p| p.into_inner());
                    paths.insert(src.clone());
                    if *unchanged {
                        paths.insert(dst.clone());
                    }
                }
                host.fs.spell(&key, dst.as_str());
                host.locks.insert(key.clone(), lock.clone());
            });
            Wait::Ready(result.map_err(|why| match why {
                Why::Conflict { .. } => ApplyRefusal::Changed,
                _ => ApplyRefusal::Uncertain,
            }))
        };
        match self
            .driver
            .shared
            .locked_wait(Deadline::At(deadline), moved)
        {
            Ok(result) => result,
            // Explicit withdrawal before the rename started is clean Busy; a dropped
            // reply after the rename started, or a late/ended wait, is Uncertain (R5).
            Err(Unanswered::Withdrawn) if !started.load(Ordering::Acquire) => {
                Err(ApplyRefusal::Busy)
            }
            Err(Unanswered::Withdrawn | Unanswered::Late | Unanswered::Ended) => {
                Err(ApplyRefusal::Uncertain)
            }
        }
    }
}

/// Single refusal answerer for case-only spelling operations (`docs/storage-contract.md`):
/// before any directory entry has moved (`!moved`), clean pre-move refusals return as
/// themselves; once any entry has moved, or on an unconfirmed move failure, return
/// `SpellingIncomplete`.
pub(super) fn spelling_refusal(moved: bool, err: ApplyRefusal) -> ApplyRefusal {
    if moved {
        return ApplyRefusal::SpellingIncomplete;
    }
    match err {
        ApplyRefusal::Changed
        | ApplyRefusal::Unsaved { .. }
        | ApplyRefusal::Busy
        | ApplyRefusal::Refused => err,
        _ => ApplyRefusal::SpellingIncomplete,
    }
}

fn planned_bytes_equal(op: &HostOp, src: &PageId, bytes: &[u8]) -> bool {
    op.pages.iter().any(|(page, effect, _)| {
        page == src && matches!(effect, Effect::Write(new) if new.as_ref() == bytes)
    })
}
