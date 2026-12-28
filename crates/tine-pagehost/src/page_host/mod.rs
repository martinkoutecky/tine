//! The page host (storage s3), started per graph binding by
//! `src-tauri/src/graph.rs` `start_host`: it owns open pages and writes their
//! saves, renames and deletions. Feature writers plan HostOps, including
//! multi-page renames; folded spelling moves finish on the driver.
//! Runtime code is independent of the page_state oracle.

mod binding;
pub use binding::{
    admits_version, Admission, ApplyRefusal, DiskToken, DraftOwnership, HostInputs, HostRead,
    HostReadError, Opened, PageHost, PageMail, PageOperation, PublishedRevision, Reloaded,
    StopMode, StopState, Stopped, UnsavedPage,
};
pub use {io::DraftStatus, production::drafts_dir_empty};
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod conformance;
mod draft_worker;
mod drafts;
mod driver;
#[cfg(test)]
mod driver_tests;
#[cfg(feature = "test-faults")]
pub mod faults;
mod holding;
mod io;
mod logical;
#[cfg(test)]
mod m4_environment_tests;
mod mailbox;
#[cfg(test)]
mod model_entries;
#[cfg(test)]
mod model_fs;
#[cfg(test)]
mod native_cost;
mod operations;
mod order;
mod production;
#[cfg(test)]
mod production_tests;
mod progress;
#[cfg(test)]
mod recovery_tests;
mod save;
mod settle;
#[cfg(test)]
mod state_census_tests;
#[cfg(test)]
mod tests;
// The name is historical: this is now an edit-kind census of host operations.
#[cfg(test)]
mod writer_census_tests;

#[cfg(test)]
use drafts::Dated;
use drafts::{Record, Stage, Vehicle};
#[cfg(test)]
use holding::Logical;
use io::{ErrorKind, HostIo, IoFailure, Witness};
use logical::LiveOp;
use mailbox::{Joined, Named, Twice, Typed};
use order::{Gates, OperationReply, Reply, ReplyId};
use save::SaveJob;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};
use tine_files::storage_diag::StorageCounters;

use tine_text::Document;

type Text = Option<Arc<[u8]>>;
type PageKey = String;
/// The page-host step primitives the cost counters split host work into
/// (M4, REVIEW-progress-plan R5).
#[derive(Clone, Copy)]
pub(crate) enum Work {
    Reconcile,
    DraftRecords,
    Candidates,
    WorkerKeys,
    Book,
}

/// Count `count` elements of host-step work of `kind` (M4,
/// REVIEW-progress-plan R5); free without `test-faults`.
#[inline]
#[cfg_attr(not(feature = "test-faults"), allow(unused_variables))]
fn work(kind: Work, count: usize) {
    #[cfg(feature = "test-faults")]
    {
        use tine_base::cost_counters as c;
        let counter = match kind {
            Work::Reconcile => &c::HOST_RECONCILE_VISITS,
            Work::DraftRecords => &c::HOST_DRAFT_RECORD_VISITS,
            Work::Candidates => &c::HOST_CANDIDATE_VISITS,
            Work::WorkerKeys => &c::HOST_WORKER_KEY_VISITS,
            Work::Book => &c::HOST_BOOK_VISITS,
        };
        counter.fetch_add(count as u64, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The registered keys (STEP3 §2). Every visit goes through `iter`, which a
/// cost test counts: an operation visits no registered key it does not touch
/// (A-R5, D-10). Membership is a lookup, not a visit.
#[derive(Clone, Default)]
struct Keys(BTreeSet<PageKey>);

// `Keys::iter` visits on this thread (A-R5's counting test).
#[cfg(test)]
thread_local! {
    static KEY_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Keys {
    fn contains(&self, key: &str) -> bool {
        self.0.contains(key)
    }

    fn insert(&mut self, key: PageKey) -> bool {
        self.0.insert(key)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether every key of `set` is registered, by lookup.
    fn includes(&self, set: &BTreeSet<PageKey>) -> bool {
        set.iter().all(|key| self.0.contains(key))
    }

    fn iter(&self) -> impl Iterator<Item = &PageKey> {
        self.0.iter().inspect(|_| {
            #[cfg(test)]
            KEY_VISITS.with(|n| n.set(n.get() + 1));
        })
    }
}

/// A4 trash custody one page owes: its markers on disk (name → payload
/// basename) whose custody (`HostIo::trash_sync`) has not completed in this incarnation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Debt {
    markers: BTreeMap<String, String>,
    /// Consecutive filesystem-reported custody failures before a save.
    failures: u32,
}

/// REVIEW-2b-r2 V2: a marker whose custody completed but whose unlink and
/// directory sync failed. Only retirement is owed; it never blocks a save.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Retire {
    page: PageKey,
    payload: String,
    /// Filesystem-reported retirement failures.
    failures: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Base {
    Known(Text),
    Unknown,
}

impl Base {
    /// `text` on this base is for a page that has no file.
    fn makes_page(&self, text: &Text) -> bool {
        *self == Base::Known(None) && text.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Page {
    buf: Text,
    base: Base,
    version: u64,
    typed: bool,
    risk: bool,
    conflict: bool,
    /// Outer None means no observation; inner None means observed no file.
    obs: Option<Text>,
    /// Typed while the page's deletion was unfinished: what its conflict is
    /// about. Held in memory only; a start no longer knows it.
    unremoved: bool,
}

impl Page {
    fn clean(&self) -> bool {
        !self.typed && !self.risk && self.base == Base::Known(self.buf.clone())
    }

    /// Take the window's `bytes`, typed on `base_version`. A page shown empty
    /// while its file still waits to be removed has no file to type on; a
    /// rename's old page (`carried`) keeps its base, since that text stands on
    /// the new page.
    fn submit(&mut self, bytes: Text, base_version: u64, version: u64, carried: bool) {
        if !carried && self.buf.is_none() && matches!(self.base, Base::Known(Some(_))) {
            self.unremoved = !self.conflict;
            self.base = Base::Known(None);
            // The deleted text was seen in the file: ask now, also while the
            // save that would find it cannot even start.
            self.conflict |= matches!(self.obs, Some(Some(_)));
            self.risk |= self.conflict;
        }
        if self.version != base_version {
            self.base = Base::Unknown;
            self.conflict = true;
            self.risk = true;
        }
        self.buf = bytes;
        self.typed = true;
        self.version = version;
    }

    /// Keep mine, leaving a conflict unless the disk observation matches `base`.
    fn resolve(&mut self, bytes: Text, base: Text, version: u64) {
        self.buf = bytes;
        self.typed = true;
        self.version = version;
        self.conflict = self.obs != Some(base.clone());
        self.base = Base::Known(base);
        self.risk |= self.conflict;
        self.unremoved = false;
    }

    /// Take the page's buffer at `version` and mark it at risk.
    fn take(&mut self, version: u64) {
        self.version = version;
        self.typed = true;
        self.risk = true;
    }

    /// The page holds text that is not safely on disk: it keeps a draft.
    fn hold(&mut self) {
        self.risk = true;
    }

    /// Its save of `bytes` published: they are the base, nothing is owed.
    fn published(&mut self, bytes: Text) {
        self.base = Base::Known(bytes);
        self.typed = false;
        self.risk = false;
        self.unremoved = false;
    }

    /// SPEC read table: compare base, cleanliness, then buffer, in that order.
    fn observe(&mut self, bytes: Text, version: u64) {
        self.obs = Some(bytes.clone());
        if self.base == Base::Known(bytes.clone()) {
            self.conflict = false;
        } else if self.clean() {
            self.buf = bytes.clone();
            self.base = Base::Known(bytes);
            self.version = version;
            self.conflict = false;
            self.typed = false;
        } else if self.buf == bytes {
            self.base = Base::Known(bytes);
            self.conflict = false;
        } else {
            self.conflict = true;
            self.risk = true;
        }
        self.unremoved &= self.conflict;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RequestKind {
    Open,
    Close,
    Submit {
        bytes: Text,
        version: u64,
        resolve: Option<Text>,
        typed_on: Option<Typed>,
    },
    /// The version of the text it gives up, or keeps as a page without a file.
    Discard(u64, Option<bool>),
    Move {
        receiver: PageKey,
        source_text: Text,
        receiver_text: Text,
        source_version: u64,
        receiver_version: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Request {
    id: u64,
    generation: u64,
    page: PageKey,
    kind: RequestKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    id: u64,
    generation: u64,
    version: u64,
    took: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Mail {
    page: Option<Page>,
    answer: Option<Answer>,
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SavePhase {
    /// A4 rule 4: the page's earlier trash custody, before anything else.
    Custody,
    Temp,
    /// An edit save's base comparison and rename, one step.
    Publish,
    Check,
    /// A4 rule 2: a deletion's custody marker, after the guard and before the move.
    Marker,
    Rename,
    TrashSync,
    DirectorySync,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Published,
    Uncertain,
    Failed,
}

/// Events originate here, never from an oracle's expected successor.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    #[cfg(test)]
    Loaded {
        page: PageKey,
        version: u64,
    },
    Answer {
        page: PageKey,
        answer: Answer,
    },
    #[cfg(test)]
    Draft(Record),
    #[cfg(test)]
    DraftRemoved(PageKey),
    Published {
        page: PageKey,
        bytes: Text,
        version: u64,
        #[cfg(test)]
        epoch: u64,
    },
    #[cfg(test)]
    Renamed {
        page: PageKey,
        bytes: Text,
        version: u64,
    },
    SaveOutcome {
        page: PageKey,
        outcome: Outcome,
        /// A failed step's I/O diagnosis, for the notice (Q-P2b-3).
        cause: Option<IoFailure>,
    },
    #[cfg(test)]
    Removed {
        page: PageKey,
        bytes: Text,
    },
    #[cfg(test)]
    DeleteDurable {
        page: PageKey,
        bytes: Text,
    },
    #[cfg(test)]
    OperationRead {
        page: PageKey,
        base: Base,
    },
    DraftError {
        effect: String,
        pages: BTreeSet<PageKey>,
        refresh: Option<PageKey>,
        failures: u32,
    },
    DraftFinished {
        effect: String,
        pages: BTreeSet<PageKey>,
        refresh: Option<PageKey>,
        recovered: bool,
    },
    #[cfg(test)]
    Unreadable(String),
    /// A4 escape: a save goes ahead past this trash file's unfinished custody.
    #[cfg(test)]
    CustodyError {
        page: PageKey,
        payload: String,
    },
    /// A driver observation (a watcher read) failed a
    /// third time; it keeps retrying with the save backoff (STEP3 §7).
    ObserveError(PageKey),
    /// The page's observed disk state changed (an Open read, an adopted or
    /// recorded external change): the publication consumer indexes it (§5).
    Observed {
        page: PageKey,
        bytes: Text,
    },
    /// A disk read found the bytes the page already holds: nothing to
    /// index, but that read is the owner's latest observation, so the
    /// publication consumer aligns the watcher's stamp with it (A-H1).
    Confirmed(PageKey),
    /// An operation whose caller stopped waiting (Uncertain) ended with its
    /// draft durably absent: it did not happen (PLAN-P2b-AB v2 Q2).
    OperationDropped(BTreeSet<PageKey>),
    /// What the window sent, joined with the text its page had got meanwhile (`HostIo::join`).
    Joined {
        page: PageKey,
        /// The version of what the window sent.
        sent: u64,
        version: u64,
        bytes: Text,
        document: Arc<Document>,
        twice: Vec<Twice>,
    },
    /// A read brought another text than the one last seen in the page's file; `other`: not one of Tine's.
    Read {
        page: PageKey,
        other: bool,
    },
    /// Why request `id` was answered without taking it (STEP3 §3.3).
    Refused {
        page: PageKey,
        id: u64,
        reason: Refusal,
    },
    /// Another page file claims this page's name (the alternate-extension
    /// twin, STEP3 §3.2): before the rename it failed the save; after it, a
    /// notice beside the save's own outcome (Q9).
    Twin {
        page: PageKey,
        existing: String,
        /// The save's version.
        version: u64,
        /// False: the twin failed the save; true: found after the rename.
        saved: bool,
    },
}

/// Typed reasons for an answer that did not take its request (STEP3 §3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "AnswerRefusal"))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Refusal {
    /// A submit or discard for a page the host does not hold.
    NotHeld,
    /// A discard whose disk read failed (SPEC-s2 §4.11 "discard failed").
    ReadFailed,
    /// A move whose versions were no longer current.
    Stale,
    /// A move whose receiver draft could not be written.
    DraftFailed,
}

#[cfg_attr(test, derive(Clone))]
enum Application {
    Refresh(Record),
    /// The worker's one page's drafts leave.
    Removal,
    Operation {
        pages: BTreeMap<PageKey, Page>,
        records: Vec<Record>,
        reply: Reply,
        last_version: u64,
        #[cfg(test)]
        reads: BTreeMap<PageKey, Base>,
        gates: Option<Gates>,
    },
    Representation,
    /// RENAME-COST L1: an operation vehicle retired whole, removing each of
    /// the worker's pages' drafts.
    Retire,
}

#[cfg_attr(test, derive(Clone))]
struct DraftWorker {
    /// The initial vehicle names this obligation, even when copies are replaced.
    effect: String,
    refresh: Option<PageKey>,
    pages: BTreeSet<PageKey>,
    before: BTreeMap<PageKey, Record>,
    application: Option<Application>,
    task: Vehicle,
    remaining: VecDeque<Vehicle>,
    allocator: bool,
    /// Representation writes that fail must retry, never count as copies.
    retry_copy: bool,
    records: Vec<Record>,
    tidied: bool,
    /// Pending-effect failures outlive replacement representation vehicles.
    failures: u32,
    recover_notice: bool,
    /// A caller's rename, full or references-only (a deletion writes no
    /// page): another host operation waits for it at most `OPERATION_WAIT` (M6).
    rename: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Disposition {
    Applied,
    Pending,
    Waiting,
    Refused,
    /// The base the request names is no longer the page's.
    Stale,
    Disabled,
}

#[cfg_attr(test, derive(Clone))]
struct Host<F: HostIo> {
    fs: F,
    storage_diag: Arc<StorageCounters>,
    keys: Keys,
    /// Handles supplied from Graph::page_lock; this is not another registry.
    locks: BTreeMap<PageKey, Arc<Mutex<()>>>,
    lock_ownership: BTreeSet<PageKey>,
    /// Path locks the driver holds for this step (STEP3 §1: plan, lock,
    /// revalidate). None only under test, where each step takes its own.
    held: Option<BTreeSet<PageKey>>,
    /// The key set a step needs and the driver does not hold: recorded, never
    /// acquired here. The step returned before any side effect.
    lock_request: Option<BTreeSet<PageKey>>,
    /// Keys whose path lock another thread held when the driver last tried
    /// it, until its retry (A4, REVIEW-3a): a step needing one waits without
    /// a lock request, so the driver plans other work. Set only for a
    /// driver step; empty otherwise.
    contended: BTreeSet<PageKey>,
    /// D-10: decoded durable draft vehicles, kept in step with the adapter's
    /// durable census through `draft_changes`, never rescanned per call.
    drafts: BTreeMap<String, Vec<Record>>,
    /// M4: each page's vehicles in `drafts`, and its highest-sequence
    /// record among them (`drafts::logical` of `drafts`), kept in step with
    /// `drafts` by `index_vehicle`, never rebuilt per call (D-10).
    vehicles_of: BTreeMap<PageKey, BTreeSet<String>>,
    durable: BTreeMap<PageKey, Record>,
    /// RENAME-COST L1: every operation vehicle in `drafts`, kept in step with
    /// `drafts` and `pages` by `index_vehicle` and `set_page`.
    live_ops: BTreeMap<String, LiveOp>,
    /// M4: keys whose page or live logical draft changed since `Progress`
    /// last reconciled, `true` for a page an operation's caller applied or a
    /// window Submit changed (its saves skip the edit debounce). Drained by
    /// `Progress::reconcile` only.
    changed: BTreeMap<PageKey, bool>,
    /// REVIEW-3b-P1 R2: pages named by draft vehicles on disk whose census
    /// launch could not make durable (M2). Cleanup debt, never recovery
    /// evidence: no stop finishes and no key is evicted over it until a
    /// re-probe syncs the census (`drafts_retry`); a stop aborts naming
    /// them meanwhile, so the next host never recovers a copy the stop
    /// should have retired (a restore's in particular).
    vehicle_debt: BTreeSet<PageKey>,
    /// Old pages a cut-off rename or merge left standing at the launch.
    left: BTreeSet<PageKey>,
    pages: BTreeMap<PageKey, Page>,
    custody: BTreeMap<PageKey, Debt>,
    retire: BTreeMap<String, Retire>,
    /// Markers with a sticky custody error (the escape, or a third failed
    /// retirement); each clears only when that marker is retired (V3).
    custody_errors: BTreeSet<String>,
    /// REVIEW-2b-r2 V1: the custody listing failed with this error. Never an
    /// empty listing: it clears only when a later listing succeeds.
    custody_unknown: Option<String>,
    queue: VecDeque<Request>,
    applying: Option<Request>,
    outbox: BTreeMap<PageKey, Mail>,
    subscriptions: BTreeSet<PageKey>,
    /// The subscribed pages' texts the window can name.
    named: BTreeMap<PageKey, Named>,
    events: Vec<Event>,
    job: Option<SaveJob>,
    worker: Option<DraftWorker>,
    order: order::Order,
    version: u64,
    wseq: u64,
    incarnation: u64,
    generation: u64,
    last_admitted: u64,
    last_applied: u64,
    admission_open: bool,
    switch_confirmation: Option<u64>,
    alive: bool,
    /// Test schedules (`logical::TestKnobs`); none exists in production.
    #[cfg(test)]
    test: logical::TestKnobs,
    #[cfg(any(test, feature = "test-faults"))]
    paused_for_tests: BTreeSet<PageKey>,
}

impl<F: HostIo> Host<F> {
    fn new(mut fs: F, locks: BTreeMap<PageKey, Arc<Mutex<()>>>) -> Self {
        let scan = drafts::scan(fs.draft_files(true));
        fs.draft_changes();
        let mut host = Self {
            storage_diag: Arc::new(StorageCounters::default()),
            keys: Keys(locks.keys().cloned().collect()),
            fs,
            locks,
            lock_ownership: BTreeSet::new(),
            held: None,
            lock_request: None,
            contended: BTreeSet::new(),
            drafts: scan.files,
            vehicles_of: BTreeMap::new(),
            durable: BTreeMap::new(),
            live_ops: BTreeMap::new(),
            changed: BTreeMap::new(),
            vehicle_debt: BTreeSet::new(),
            left: BTreeSet::new(),
            pages: BTreeMap::new(),
            custody: BTreeMap::new(),
            retire: BTreeMap::new(),
            custody_errors: BTreeSet::new(),
            custody_unknown: None,
            queue: VecDeque::new(),
            applying: None,
            outbox: BTreeMap::new(),
            subscriptions: BTreeSet::new(),
            named: BTreeMap::new(),
            events: vec![],
            job: None,
            worker: None,
            order: Default::default(),
            version: 0,
            wseq: 0,
            incarnation: 1,
            generation: 1,
            last_admitted: 0,
            last_applied: 0,
            admission_open: true,
            switch_confirmation: None,
            alive: true,
            #[cfg(test)]
            test: Default::default(),
            #[cfg(any(test, feature = "test-faults"))]
            paused_for_tests: BTreeSet::new(),
        };
        host.index_drafts();
        host
    }

    /// Plan step: true when the caller does not hold `keys`. The set is
    /// recorded for the driver, which takes those path locks (writer → paths
    /// → state) and polls again; the caller returns before any side effect.
    fn lacks_locks(&mut self, keys: &BTreeSet<PageKey>) -> bool {
        work(Work::WorkerKeys, keys.len());
        match &self.held {
            Some(held) if !keys.is_subset(held) => {
                let contended = keys
                    .iter()
                    .any(|key| !held.contains(key) && self.contended.contains(key));
                if !contended {
                    self.lock_request = Some(keys.clone());
                }
                true
            }
            _ => false,
        }
    }

    /// Runs `apply` with page-buffer ownership of `keys`. The driver holds
    /// the path locks already (asserted); only tests let a step take its own.
    fn with_locks<R>(&mut self, keys: &BTreeSet<PageKey>, apply: impl FnOnce(&mut Self) -> R) -> R {
        assert!(self.lock_ownership.is_empty());
        let handles: Vec<Arc<Mutex<()>>> = match &self.held {
            Some(held) => {
                assert!(keys.is_subset(held), "path locks not held by the driver");
                vec![]
            }
            #[cfg(test)]
            None => keys.iter().map(|key| self.locks[key].clone()).collect(),
            #[cfg(not(test))]
            None => panic!("the page host runs only under its driver"),
        };
        let guards: Vec<_> = handles.iter().map(|lock| lock.lock().unwrap()).collect();
        work(Work::WorkerKeys, 2 * keys.len());
        self.lock_ownership = keys.clone();
        self.sync_drafts();
        let result = apply(self);
        self.lock_ownership.clear();
        drop(guards);
        result
    }

    /// `key` changed for `Progress` (M4): its page, or its live logical draft.
    fn mark(&mut self, key: &str) {
        if !self.changed.contains_key(key) {
            self.changed.insert(key.into(), false);
        }
    }

    fn set_page(&mut self, key: &str, page: Option<Page>) {
        assert!(
            self.lock_ownership.contains(key),
            "buffer application without page lock"
        );
        self.mark(key);
        let previous = self.pages.get(key).cloned();
        // Progress keeps only the version (M4): a new buffer has a new one,
        // except the same text in the file's layout (`adopt_read`).
        #[cfg(test)]
        if let (Some(previous), Some(page)) = (&previous, &page) {
            assert!(
                previous.buf == page.buf
                    || previous.version != page.version
                    || (page.obs == Some(page.buf.clone())
                        && page.base == Base::Known(page.buf.clone())),
                "{key}: the buffer changed at version {}",
                page.version
            );
        }
        if let Some(page) = page {
            self.pages.insert(key.into(), page);
        } else {
            self.pages.remove(key);
        }
        self.reindex_owed(key);
        let current = self.pages.get(key).cloned();
        if let Some(obs) = current.as_ref().and_then(|p| p.obs.clone()) {
            if previous.as_ref().and_then(|p| p.obs.as_ref()) != Some(&obs) {
                self.events.push(Event::Observed {
                    page: key.into(),
                    bytes: obs,
                });
            }
        }
        // The model pushes only fields visible to the client, not risk/base.
        let visible = |p: &Option<Page>| {
            p.as_ref()
                .map(|p| (p.buf.clone(), p.version, p.obs.clone(), p.conflict))
        };
        if visible(&previous) != visible(&current) && self.subscriptions.contains(key) {
            let answer = self.outbox.get(key).and_then(|m| m.answer.clone());
            self.outbox.insert(
                key.into(),
                Mail {
                    page: current,
                    answer,
                    generation: self.generation,
                },
            );
        }
    }

    fn next_version(&self) -> u64 {
        self.version.checked_add(1).expect("host version exhausted")
    }

    fn record(&mut self, key: &str, page: &Page) -> Record {
        self.wseq = self.wseq.checked_add(1).expect("draft sequence exhausted");
        Record {
            page: key.into(),
            wseq: self.wseq,
            version: page.version,
            base: page.base.clone(),
            bytes: page.buf.clone(),
        }
    }

    /// Trash custody (`HostIo::trash_sync`) for every marker the page owes; each
    /// completed marker is retired. True when nothing is owed.
    fn settle(&mut self, key: &str) -> bool {
        let markers = self.custody.get(key).map(|d| d.markers.clone());
        for (marker, payload) in markers.unwrap_or_default() {
            if self.fs.trash_sync(key, &payload).is_ok() {
                self.retire_marker(key, &marker, payload);
            }
        }
        !self.custody.contains_key(key)
    }

    /// A4 rule 2.5, once no custody is owed for `marker`: unlink it and sync
    /// the custody directory. A failure keeps it as retire-only debt that
    /// progress retries (REVIEW-2b-r2 V2); the page owes nothing more.
    fn retire_marker(&mut self, key: &str, marker: &str, payload: String) {
        if let Some(debt) = self.custody.get_mut(key) {
            debt.markers.remove(marker);
            if debt.markers.is_empty() {
                self.custody.remove(key);
            }
        }
        if self.fs.custody_retire(marker).is_ok() {
            self.custody_errors.remove(marker);
        } else {
            let (page, failures) = (key.into(), 1);
            self.retire.insert(
                marker.into(),
                Retire {
                    page,
                    payload,
                    failures,
                },
            );
        }
    }

    /// Progress's backoff retry (V1, V2): relist custody while it is unknown,
    /// adopting and settling its debts as launch does, then retry every
    /// retire-only marker; the third failed retirement is a sticky error.
    fn recover_custody(&mut self) {
        if self.custody_unknown.is_some() && self.job.is_none() {
            let before: BTreeSet<_> = self.custody.keys().cloned().collect();
            self.list_custody();
            let adopted: Vec<_> = self
                .custody
                .keys()
                .filter(|key| !before.contains(*key))
                .cloned()
                .collect();
            for key in adopted {
                self.settle(&key);
            }
        }
        for (marker, retire) in self.retire.clone() {
            if self.fs.custody_retire(&marker).is_ok() {
                self.retire.remove(&marker);
                self.custody_errors.remove(&marker);
            } else {
                let failures = retire.failures + 1;
                self.retire.get_mut(&marker).unwrap().failures = failures;
                if failures >= 3 {
                    self.custody_errors.insert(marker);
                }
            }
        }
    }

    /// A4 rule 3's listing: malformed markers are quarantined, and a failed
    /// listing is recorded rather than read as "no debt" (REVIEW-2b-r2 V1).
    fn list_custody(&mut self) {
        let markers = match self.fs.custody_markers() {
            Ok(markers) => markers,
            Err(error) => {
                self.custody_unknown = Some(error);
                return;
            }
        };
        self.custody_unknown = None;
        for (name, bytes) in markers {
            if self.retire.contains_key(&name) {
                continue;
            }
            let marker = drafts::decode_marker(&bytes)
                .ok()
                .filter(|m| self.fs.valid_trash_payload(&m.payload));
            if let Some(m) = marker {
                let debt = self.custody.entry(m.page).or_default();
                debt.markers.insert(name, m.payload);
            } else {
                let name = format!("trash-custody/{name}");
                #[cfg(test)]
                self.events.push(Event::Unreadable(name.clone()));
                let _ = self.fs.quarantine(&name);
            }
        }
    }

    /// Payloads with a sticky custody error on this page (V3).
    fn custody_errors(&self, key: &str) -> BTreeSet<String> {
        self.custody_errors
            .iter()
            .filter_map(|marker| {
                let owed = self.custody.get(key).and_then(|d| d.markers.get(marker));
                owed.or_else(|| {
                    self.retire
                        .get(marker)
                        .filter(|r| r.page == key)
                        .map(|r| &r.payload)
                })
                .cloned()
            })
            .collect()
    }

    fn allocator_busy(&self) -> bool {
        (self.worker.as_ref()).is_some_and(|w| w.allocator && !w.tidies())
    }

    /// The rename's effective referrers (STEP3 A-W1, R3/R4): the caller's,
    /// less a held one that is dirty or busy and whose buffer the rewrite
    /// leaves unchanged (the rename has nothing to write there, and its input
    /// is not the rename's to flush or refuse), plus every other held buffer
    /// the rewrite changes, including pages no index lists. Err when the
    /// rewrite fails on a held buffer. Model refinement: `conformance.rs`.
    #[cfg(test)]
    pub(super) fn rename_refs(
        &self,
        source: &str,
        target: &str,
        referrers: &BTreeSet<PageKey>,
        rewrite: &impl Fn(&Text, &str, bool) -> Result<Text, ()>,
    ) -> Result<BTreeSet<PageKey>, ()> {
        let unchanged = |key: &PageKey, page: &Page| {
            (!page.clean() || self.busy(key))
                && rewrite(&page.buf, key, false).is_ok_and(|bytes| bytes == page.buf)
        };
        let mut refs: BTreeSet<PageKey> = referrers
            .iter()
            .filter(|key| {
                !self
                    .pages
                    .get(*key)
                    .is_some_and(|page| unchanged(key, page))
            })
            .cloned()
            .collect();
        for (key, page) in &self.pages {
            if key != source && key != target && rewrite(&page.buf, key, false)? != page.buf {
                refs.insert(key.clone());
            }
        }
        Ok(refs)
    }

    fn busy(&self, page: &str) -> bool {
        self.holds_up(page) || (self.worker.as_ref()).is_some_and(|w| w.pages.contains(page))
    }

    /// Whether a save, a read or new input of `page` waits: [`Self::busy`],
    /// except for a worker that only tidies, which may take until the app's
    /// own disk works again.
    fn holds_up(&self, page: &str) -> bool {
        #[cfg(any(test, feature = "test-faults"))]
        if self.paused_for_tests.contains(page) {
            return true;
        }
        self.job.as_ref().is_some_and(|job| job.page == page) || self.recording(page)
    }

    /// Draft work that reads or may still change what the host holds for
    /// `page`.
    fn recording(&self, page: &str) -> bool {
        (self.worker.as_ref()).is_some_and(|w| w.pages.contains(page) && !w.tidies())
    }

    fn admit(&mut self, request: Request) -> Disposition {
        if !self.alive
            || !self.admission_open
            || request.generation != self.generation
            || request.id <= self.last_admitted
            || !self.keys.contains(&request.page)
        {
            return Disposition::Refused;
        }
        if let RequestKind::Move { receiver, .. } = &request.kind {
            if receiver == &request.page || !self.keys.contains(receiver) {
                return Disposition::Refused;
            }
        }
        self.last_admitted = request.id;
        if matches!(request.kind, RequestKind::Open) {
            self.subscriptions.insert(request.page.clone());
        }
        if matches!(request.kind, RequestKind::Close) {
            self.subscriptions.remove(&request.page);
            self.named.remove(&request.page);
        }
        self.queue.push_back(request);
        Disposition::Applied
    }

    fn finish_request(&mut self, request: &Request) {
        self.last_applied = request.id;
        self.applying = None;
    }

    fn initial_page(bytes: Text, version: u64) -> Page {
        Page {
            buf: bytes.clone(),
            base: Base::Known(bytes.clone()),
            version,
            typed: false,
            risk: false,
            conflict: false,
            obs: Some(bytes),
            unremoved: false,
        }
    }

    fn load_locked(&mut self, key: &str) -> Disposition {
        if self.pages.contains_key(key) {
            return Disposition::Disabled;
        }
        let Ok(bytes) = self.fs.read_page(key) else {
            return Disposition::Refused;
        };
        self.version = self.next_version();
        self.set_page(key, Some(Self::initial_page(bytes, self.version)));
        #[cfg(test)]
        self.events.push(Event::Loaded {
            page: key.into(),
            version: self.version,
        });
        Disposition::Applied
    }

    /// Dequeue is a distinct barrier, retaining the entry in abstract_queue.
    fn dequeue(&mut self) -> Disposition {
        if !self.alive || self.applying.is_some() {
            return Disposition::Disabled;
        }
        let Some(request) = self.queue.front() else {
            return Disposition::Disabled;
        };
        if self.holds_up(&request.page)
            || self.allocator_busy()
            || matches!(&request.kind, RequestKind::Move { receiver, .. } if self.holds_up(receiver))
        {
            return Disposition::Waiting;
        }
        self.applying = self.queue.pop_front();
        Disposition::Pending
    }

    fn apply_request(&mut self) -> Disposition {
        let Some(request) = self.applying.clone() else {
            return Disposition::Disabled;
        };
        #[cfg(test)]
        if self.test.paused {
            return Disposition::Waiting;
        }
        if self.holds_up(&request.page) || self.allocator_busy() {
            return Disposition::Waiting;
        }
        let mut keys = BTreeSet::from([request.page.clone()]);
        // A Discard of a rename's unwritten new page gives up all its pages.
        if let RequestKind::Discard(..) = request.kind {
            keys.extend(
                self.order
                    .rename_of(&request.page)
                    .into_iter()
                    .flatten()
                    .map(|p| p.0.clone()),
            );
            if keys.iter().any(|key| self.holds_up(key)) {
                return Disposition::Waiting;
            }
        }
        if let RequestKind::Move { receiver, .. } = &request.kind {
            // A move needs a record: it fails, as when its own cannot be
            // written, rather than keep all later input waiting.
            if (self.worker.as_ref())
                .is_some_and(|w| w.tidies() && w.failures >= 3 && !w.answers_move())
            {
                return self.refuse_move(&request, receiver, Refusal::DraftFailed);
            }
            if self.busy(receiver) || self.worker.is_some() {
                return Disposition::Waiting;
            }
            keys.insert(receiver.clone());
        }
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        self.with_locks(&keys, |host| host.apply_locked_request(&request))
    }

    fn apply_locked_request(&mut self, request: &Request) -> Disposition {
        let key = &request.page;
        // Whoever names a version has its text.
        if request.generation == self.generation {
            match &request.kind {
                RequestKind::Submit { version, .. } | RequestKind::Discard(version, _) => {
                    self.shown(key, *version)
                }
                RequestKind::Move {
                    receiver,
                    source_version,
                    receiver_version,
                    ..
                } => {
                    self.shown(key, *source_version);
                    self.shown(receiver, *receiver_version);
                }
                RequestKind::Open | RequestKind::Close => {}
            }
        }
        match &request.kind {
            RequestKind::Open => {
                if !self.pages.contains_key(key) {
                    if let Ok(bytes) = self.fs.read_page(key) {
                        self.version = self.next_version();
                        self.set_page(key, Some(Self::initial_page(bytes, self.version)));
                    }
                }
                self.answer(request, key, false);
            }
            RequestKind::Close => {
                self.close_clean(key);
            }
            RequestKind::Submit {
                bytes,
                version,
                resolve,
                typed_on,
            } => {
                let Some(mut page) = self.pages.get(key).cloned() else {
                    self.refused(request, key, Refusal::NotHeld);
                    self.finish_request(request);
                    return Disposition::Refused;
                };
                let next = self.next_version();
                let joined = (typed_on.as_ref())
                    .filter(|_| resolve.is_none() && page.version != *version)
                    .and_then(|typed_on| self.fs.join(key, typed_on, page.buf.as_deref()?));
                let mut events = vec![];
                if let Some(base) = resolve {
                    page.resolve(bytes.clone(), base.clone(), next);
                } else if let Some((text, document, twice)) = joined {
                    // What was sent has a version of its own; another page than that has the next.
                    page.buf = text;
                    page.typed = true;
                    page.version = next + u64::from(page.buf != *bytes);
                    events.push(Event::Joined {
                        page: key.clone(),
                        sent: next,
                        version: page.version,
                        bytes: page.buf.clone(),
                        document,
                        twice,
                    });
                } else {
                    let carried = self.order.carrier(key).is_some();
                    page.submit(bytes.clone(), *version, next, carried);
                }
                if page.buf.is_some() && self.pages[key].buf.is_none() {
                    self.order.discarded(key, true);
                }
                self.version = page.version;
                self.set_submitted(key, page);
                self.answer_text(request, key, true, next, bytes.clone());
                self.events.extend(events);
            }
            RequestKind::Discard(version, keep) => self.discard(request, *version, *keep),
            RequestKind::Move {
                receiver,
                source_text,
                receiver_text,
                source_version,
                receiver_version,
            } => {
                let Some(a) = self.pages.get(key).cloned() else {
                    return self.refuse_move(request, receiver, Refusal::Stale);
                };
                let Some(b) = self.pages.get(receiver).cloned() else {
                    return self.refuse_move(request, receiver, Refusal::Stale);
                };
                if a.version != *source_version || b.version != *receiver_version {
                    return self.refuse_move(request, receiver, Refusal::Stale);
                }
                let vd = self.next_version();
                let vs = vd.checked_add(1).expect("host version exhausted");
                let mut source = a;
                let mut target = b;
                let carried = |key: &str| self.order.carrier(key).is_some();
                source.submit(source_text.clone(), *source_version, vs, carried(key));
                target.submit(
                    receiver_text.clone(),
                    *receiver_version,
                    vd,
                    carried(receiver),
                );
                target.hold();
                let record = self.record(receiver, &target);
                self.install_operation(
                    BTreeMap::from([(key.clone(), source), (receiver.clone(), target)]),
                    vec![record],
                    Reply::Window(request.clone()),
                    vs,
                    None,
                );
                return Disposition::Pending;
            }
        }
        self.finish_request(request);
        Disposition::Applied
    }

    fn refuse_move(&mut self, request: &Request, receiver: &str, why: Refusal) -> Disposition {
        self.refused(request, receiver, why.clone());
        self.refused(request, &request.page, why);
        self.finish_request(request);
        Disposition::Refused
    }

    fn close_clean(&mut self, key: &str) {
        if self.holding(key).close_drops() {
            self.set_page(key, None);
        }
    }

    /// Returning a folded receiver first would make it Unknown under B1
    /// while its absent source is still owned. Keep the actual page, so
    /// external observation continues even if the source's cleanup stalls.
    fn release_blocked(&self, key: &str) -> bool {
        self.fs
            .folded_keys(key)
            .iter()
            .any(|source| self.order.releases_to(source, key))
    }

    #[cfg(test)]
    fn observe(&mut self, key: &str) -> Disposition {
        self.observe_read(key).unwrap_or(Disposition::Refused)
    }

    /// [`Self::observe`], a failed read as its failure: what a held page's
    /// read that asked for this observation answers (A-H1).
    fn observe_read(&mut self, key: &str) -> Result<Disposition, IoFailure> {
        if !self.alive || !self.pages.contains_key(key) {
            return Ok(Disposition::Disabled);
        }
        let keys = BTreeSet::from([key.into()]);
        if self.holds_up(key) || self.allocator_busy() || self.lacks_locks(&keys) {
            return Ok(Disposition::Waiting);
        }
        self.with_locks(&keys, |host| {
            let bytes = host.fs.read_page(key)?;
            Ok(if host.adopt_read(key, bytes) {
                Disposition::Applied
            } else {
                Disposition::Disabled
            })
        })
    }

    /// STEP3 §2 registration: a key with no page, the model's state of a
    /// path with no file and no buffer, so no transition; it widens the key
    /// set the proof quantifies over. Keys are never unregistered within a
    /// binding, and a registered key keeps its spelling and lock handle.
    /// `spelling` names the key's directory entry (the store's case-alias
    /// resolution) and `lock` is `Graph::page_lock` of that spelling.
    fn register(&mut self, key: PageKey, spelling: &str, lock: Arc<Mutex<()>>) {
        if self.keys.insert(key.clone()) {
            self.fs.spell(&key, spelling);
            self.locks.insert(key, lock);
        }
    }

    /// The keys `launch` recovers from the readable draft census; the
    /// binding registers them first. Custody markers name exact key strings
    /// and their settling takes no page lock, so they need no registration.
    fn recovered_keys(&self) -> BTreeSet<PageKey> {
        drafts::scan(self.fs.draft_files(false))
            .logical
            .into_keys()
            .collect()
    }

    /// A rename still finishing over any of `keys` (M6): its running
    /// order, or its operation worker, which holds the pages from admission
    /// until its order installs and its older records are gone.
    fn renaming(&self, keys: &BTreeSet<PageKey>) -> bool {
        self.order.touches(keys)
            || (self.worker.as_ref())
                .is_some_and(|worker| worker.rename && !worker.pages.is_disjoint(keys))
    }

    fn switch_ready(&mut self, consumed_last_id: u64) -> Disposition {
        if !self.alive {
            return Disposition::Disabled;
        }
        if consumed_last_id != self.last_admitted
            || consumed_last_id != self.last_applied
            || self.outbox.values().any(|mail| mail.answer.is_some())
        {
            return Disposition::Waiting;
        }
        self.admission_open = false;
        self.switch_confirmation = Some(consumed_last_id);
        Disposition::Applied
    }

    fn can_switch(&self) -> bool {
        #[cfg(any(test, feature = "test-faults"))]
        if !self.paused_for_tests.is_empty() {
            return false;
        }
        if !self.alive
            || !self.vehicle_debt.is_empty()
            || self.admission_open
            || self.switch_confirmation != Some(self.last_applied)
            || !self.queue.is_empty()
            || self.applying.is_some()
            || self.job.is_some()
            || self.worker.is_some()
        {
            return false;
        }
        self.keys
            .iter()
            .all(|key| self.holding(key).switch_may_leave())
    }

    fn switch_abort(&mut self) {
        self.admission_open = true;
        self.switch_confirmation = None;
    }

    fn switch_finish(&mut self) -> Disposition {
        if !self.can_switch() {
            return Disposition::Waiting;
        }
        self.stop();
        Disposition::Applied
    }

    fn stop(&mut self) {
        // Fault teardown ends an incarnation; it does not apply page mutations.
        // Liveness changes: Progress rebuilds its sets from what it knew (M4).
        self.alive = false;
        self.pages.clear();
        self.release_owed();
        self.custody.clear();
        self.retire.clear();
        self.custody_errors.clear();
        self.custody_unknown = None;
        self.queue.clear();
        self.applying = None;
        self.outbox.clear();
        self.subscriptions.clear();
        self.job = None;
        self.worker = None;
        self.order.stop();
        self.switch_confirmation = None;
    }

    fn launch(&mut self) -> Disposition {
        if self.alive {
            return Disposition::Disabled;
        }
        let scan = drafts::scan(self.fs.draft_files(false));
        if !scan.logical.keys().all(|key| self.keys.contains(key)) {
            // Caller must provide shared locks for every recovered key.
            return Disposition::Refused;
        }
        let keys = scan.logical.keys().cloned().collect();
        // Plan before the first side effect (STEP3 §1): quarantine included.
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        for name in &scan.unreadable {
            #[cfg(test)]
            self.events.push(Event::Unreadable(name.clone()));
            // One that fails stays in place and is never touched (§4): the
            // graph opens anyway, and `draft_status` names it.
            let _ = self.fs.quarantine(name);
        }
        self.version = scan.max_version;
        self.wseq = scan.max_wseq;
        self.incarnation = self
            .incarnation
            .checked_add(1)
            .expect("incarnation exhausted");
        self.window_crash();
        self.last_admitted = 0;
        self.last_applied = 0;
        // A4 rule 3, destination first: every marker's custody runs before the
        // graph's best-effort source-directory syncs. Neither debt nor a failed
        // listing blocks opening (V1).
        self.list_custody();
        for key in self.custody.keys().cloned().collect::<Vec<_>>() {
            self.settle(&key);
        }
        self.fs.graph_launch(&self.keys.iter().cloned().collect());
        self.alive = true;
        // Make every readable recovered entry durable before anything rests
        // on it: a process crash may have left one without its directory
        // sync. When that fails, the recovered buffers stay held at risk and
        // draft I/O goes down, so nothing retires (M2).
        let synced = matches!(self.fs.draft_sync(), Ok(Witness::Durable));
        self.after_draft_sync(synced, &scan);
        let vehicles = logical::newest_vehicles(&scan);
        let decided = self.with_locks(&keys, |host| {
            for (key, record) in &scan.logical {
                host.set_page(
                    key,
                    Some(Page {
                        buf: record.bytes.clone(),
                        base: record.base.clone(),
                        version: record.version,
                        typed: true,
                        risk: true,
                        conflict: false,
                        obs: None,
                        unremoved: false,
                    }),
                );
            }
            // Before anything else touches a page: which cut-off operations go on.
            let decided = host.decide_operations(&scan, &vehicles);
            for (key, record) in &scan.logical {
                if decided.done.contains(key) {
                    host.set_page(key, None);
                    continue;
                }
                host.storage_diag
                    .drafts_recovered
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let base = host.start_base(record, &vehicles, &decided);
                let page = host.pages[key].clone();
                host.set_page(key, Some(Page { base, ..page }));
            }
            decided
        });
        let over = decided.over.clone();
        self.left = decided.left.clone();
        self.run_again(decided);
        let durable = drafts::scan(self.fs.draft_files(true));
        self.drafts = durable.files;
        self.index_drafts();
        self.vehicle_debt = if synced {
            BTreeSet::new()
        } else {
            let known = drafts::scan(self.fs.draft_files(false)).files;
            known.into_values().flatten().map(|r| r.page).collect()
        };
        self.fs.draft_changes();
        if synced {
            self.tidy_drafts(over)
        } else {
            Disposition::Applied
        }
    }

    /// Retry (S3): re-probe down draft I/O in place, keeping the census,
    /// the vehicles and every page, then run the cleanup launch skipped:
    /// quarantine what it left in place, and tidy. The error says why draft
    /// I/O is still down.
    pub(super) fn drafts_retry(&mut self) -> Result<Disposition, String> {
        let status = self.fs.draft_status();
        if status == DraftStatus::default() {
            return Ok(Disposition::Applied);
        }
        if self.worker.is_some() {
            return Ok(Disposition::Waiting);
        }
        self.fs.drafts_reprobe()?;
        // The census is durable now: the vehicles are ordinary drafts.
        self.vehicle_debt.clear();
        for name in &status.unreadable {
            let _ = self.fs.quarantine(name);
        }
        self.sync_drafts();
        Ok(self.tidy_drafts(BTreeSet::new()))
    }

    /// Launch's representation cleanup over the durable index (§4): retire
    /// superseded page vehicles, and the operations' that are `over` or whose
    /// page a newer one took. Only once the census is durable (M2).
    fn tidy_drafts(&mut self, mut over: BTreeSet<String>) -> Disposition {
        let logical = drafts::logical(self.drafts.values());
        over.extend(drafts::taken_over(&self.drafts));
        let mut tasks = self.absorb(&over);
        for (key, record) in &logical {
            tasks.extend(
                drafts::older_vehicles(&self.drafts, key, Some(record.wseq))
                    .into_iter()
                    .map(Vehicle::remove),
            );
        }
        let Some(task) = tasks.pop_front() else {
            return Disposition::Applied;
        };
        self.worker = Some(DraftWorker {
            effect: task.name.clone(),
            refresh: None,
            pages: logical.keys().cloned().collect(),
            before: logical,
            application: Some(Application::Representation),
            retry_copy: task.bytes.is_some(),
            records: draft_worker::vehicle_records(&task),
            task,
            remaining: tasks,
            allocator: true,
            tidied: false,
            failures: 0,
            recover_notice: true,
            rename: false,
        });
        Disposition::Pending
    }
}
