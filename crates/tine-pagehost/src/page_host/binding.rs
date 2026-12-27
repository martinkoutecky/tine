//! One page host per graph binding (STEP3 §1–§3): the driver thread, the
//! command path that serializes a window's page DTO against the right
//! comparison source and admits it, and the page-mail bridge. The app
//! starts one at every graph-window binding (`load_graph_for_label`); it is
//! the only writer of a window's page edits.
use super::driver::{BindingIo, Deadline, Driver, Owner, Sink, State, SystemClock, Unanswered};
pub use super::holding::admits_version;
pub use super::io::UnsavedPage;
use super::production::ProductionIo;
use super::progress::{backoff, Clock, Notice, Progress, Stopping};
use super::*;
use std::path::Path;
use tine_engine::{HostEffect as Effect, HostExpected as Expected, HostOp, Input, WriteEngine};
use tine_index::model::PageDto;
use tine_names::{FileId, PageId};
use tine_store::host_seam::Stamp;
use tine_store::{EditKind, FileRev, PageRefusal, Store, TypedOn, Why};
use tine_text::doc::Document;

/// The graph binding's page host. Every command carries the window
/// generation and a strictly increasing request id (§3.1).
pub struct PageHost {
    driver: Driver<ProductionIo, SystemClock>,
    store: Arc<Store>,
    /// What a relaunch after a restore binds again (§7 step 6).
    launch: Launch,
    /// Each page launch recovered from a draft, at the version it installed
    /// (STEP3 §9): recovered while still at that version.
    recovered: BTreeMap<PageKey, u64>,
    /// Index publications to fail before the next success (tests).
    #[cfg(test)]
    index_faults: Arc<std::sync::atomic::AtomicU32>,
}

/// A window session (plan v3 §5, R8): process-unique, drawn at every host
/// launch and every window reload. Commands carry it and mail names it, so
/// nothing from an earlier host or window load is ever applied: versions
/// from different sessions are never compared (E101).
static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_session() -> u64 {
    NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// `page_window_reloaded`'s reply: the window's new session, and the first
/// request id the host can admit (ids never restart below its watermark).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Reloaded {
    /// The session every later command carries.
    pub(crate) session: u64,
    /// One past the host's last admitted request id.
    pub(crate) next_id: u64,
}

/// Sealed host-admission token returned by [`PageHost::open`],
/// [`PageHost::open_journal_proposal`], and [`PageHost::admitted`].
///
/// Private fields prevent callers outside `tine-pagehost::page_host` from forging
/// an admission or bypassing host custody checks:
///
/// ```compile_fail,E0451
/// fn forge(path: tine_names::PageId) -> tine_pagehost::Admission {
///     tine_pagehost::Admission {
///         session: 1,
///         key: String::new(),
///         path,
///         baseline_entry: true,
///         proposal_day: None,
///     }
/// }
/// ```
///
/// ```compile_fail,E0308
/// fn unadmitted_save(
///     host: &tine_pagehost::PageHost,
///     path: &tine_names::PageId,
///     dto: &tine_index::model::PageDto,
/// ) {
///     let _ = host.submit_admitted(path, 1, dto, 1, None, None, &[tine_store::EditKind::EditBlock]);
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admission {
    session: u64,
    key: String,
}

/// `page_open`'s reply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Opened {
    /// The host's key for the page (its entry identity, A-H2).
    pub(crate) key: String,
    /// The key's current graph-relative file path (`Spellings::spelling`).
    pub(crate) path: String,
    /// The opened path names the key's entry under the shared entry-identity
    /// rule (B1): the window's text, read from that path, is the key's. False
    /// when the path only collides with a registered entry unproved (the
    /// window then sends its text as stale input, D-b, S5).
    pub(crate) baseline_entry: bool,
}

/// How the host stops (§6, §7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopMode {
    /// A graph switch, quit or last-window close: a page that cannot be
    /// saved is drafted.
    Switch,
    /// A backup restore: no fallback draft; every drained edit is saved and
    /// published, and every draft and custody debt retired, first.
    Restore,
}

/// Where a stop stands (§6 steps 4–5, §7 step 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopState {
    /// Saves, drafts, cleanup or publications are still running, or no
    /// stop has begun.
    Waiting,
    /// `stop_finish` stops the host now.
    Ready,
    /// The stop cannot complete without losing custody: a draft failure
    /// (both modes), or in a restore a failed save, a conflict, a custody
    /// or index failure. These pages are affected (none: trash custody
    /// cannot be listed). The caller aborts (`stop_abort`), unfreezes and
    /// shows them; nothing closes over missing custody.
    Aborted(BTreeSet<PageKey>),
    /// The driver ended (a host bug panicked it): nothing is left that can
    /// save or draft. Every draft it wrote stays on disk for the next host's
    /// recovery. A retirement ends the host with `stop_finish`; a restore
    /// does not close over it.
    Ended,
}

/// The disk state a window was shown, named by revision: a Keep-mine
/// submit's resolve token (§3.2, Q1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "rev", rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum DiskToken {
    /// The page had no file.
    NoFile,
    /// The file held bytes of this revision.
    File(FileRev),
}

impl DiskToken {
    fn of(bytes: &Text) -> Self {
        match bytes {
            None => Self::NoFile,
            Some(bytes) => Self::File(FileRev::from_bytes(bytes)),
        }
    }
}

/// A page's text in a mail.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MailText {
    /// Exactly the state the window submitted (R3), or a notice-only mail.
    /// `rev` names the buffer's bytes (none for no file), so the window's
    /// baseline advances with the text the host took (S5).
    Unchanged {
        /// The buffer's revision.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        rev: Option<FileRev>,
    },
    /// The page has no file.
    NoFile,
    /// The page's bytes, parsed.
    Page {
        /// The parsed page.
        #[cfg_attr(feature = "ts", ts(type = "import(\"../types\").PageDto"))]
        dto: Box<PageDto>,
    },
    /// Bytes the parser cannot take (they stay the host's buffer).
    Unreadable {
        /// The parse error.
        message: String,
    },
}

/// The host's state of one page, as mailed.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MailPage {
    /// The host version of the buffer.
    pub version: u64,
    /// The buffer conflicts with the file on disk.
    pub conflict: bool,
    /// The conflict is over a deleted page whose file could not be moved to
    /// the trash, typed on since.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub unremoved: Option<bool>,
    /// The buffer is not known durable on disk.
    pub risk: bool,
    /// The last observed disk state: what Keep mine resolves against.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub disk: Option<DiskToken>,
    /// The buffer's text.
    pub text: MailText,
}

/// A request's typed outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AnswerOutcome {
    /// The host applied it (Open and Discard apply without taking input).
    Applied,
    /// The host refused it; the window keeps its text.
    Refused {
        /// Why.
        reason: Refusal,
    },
}

/// The answer to the window's latest request on a page.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MailAnswer {
    /// The request id answered.
    pub id: u64,
    /// The page version the answer leaves.
    pub version: u64,
    /// The request's input became the buffer.
    pub took: bool,
    /// Applied or refused, with the reason.
    pub outcome: AnswerOutcome,
}

/// A page's save and draft status for the window's indicators.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MailNotice {
    /// Consecutive failed saves.
    pub failures: u32,
    /// The latest save failed.
    pub save_error: bool,
    /// The latest failed save's platform step, a fixed literal such as
    /// `renameat2(RENAME_NOREPLACE)` (GH #538; never a path, I-5), and its
    /// OS error code, when the filesystem named them. The window shows both
    /// in the save-failure toast (Q-P2b-3).
    pub operation: Option<&'static str>,
    pub os_error: Option<i32>,
    /// The latest draft write failed.
    pub draft_error: bool,
    /// A rename or delete reported Uncertain to its caller later ended with
    /// its draft durably absent: it did not happen (Q2).
    pub dropped: bool,
    /// The conflict has been reported to the window.
    pub conflict_reported: bool,
    /// A trash payload's custody could not be settled.
    pub custody_error: bool,
    /// The page's index publication failed a third time; it keeps retrying
    /// (§5). Search and references may lag the file meanwhile.
    pub index_error: bool,
    /// The page's file could not be read three times running after a
    /// watcher change; the driver keeps
    /// retrying, and the notice clears once a read succeeds (§5, §7).
    pub observe_error: bool,
    /// Another page file claims this page's name or could own it unreadably
    /// (the creating save's owner checks, §3.2, Q9): it failed creation, or appeared beside
    /// it. Cleared once a later save publishes.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub twin: Option<String>,
    /// The blocks, as Tine had saved them, that another program took words out
    /// of within a minute, until [`PageHost::answer_taken`].
    pub taken: Vec<String>,
}

/// `page-mail` (§3.3). The window checks `session` before applying anything.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PageMail {
    /// The window session it is for (0: none, never current).
    pub(crate) session: u64,
    /// The page key.
    pub(crate) key: String,
    /// The key's current graph-relative file path (`Spellings::spelling`).
    pub(crate) path: String,
    /// The page's state, None once the host released it.
    pub(crate) page: Option<MailPage>,
    /// The answer to the window's latest request, if any.
    pub(crate) answer: Option<MailAnswer>,
    /// Save and draft status.
    pub(crate) notice: MailNotice,
}

/// A host page operation's disposition (delete, rename).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PageOperation {
    /// Done.
    Applied,
    /// Under way; its result arrives as mail.
    Pending,
    /// The page is busy; retry once it is clean.
    Waiting,
    /// Refused (unsaved input, a stopped host; for a delete also a failed
    /// draft write, so nothing changed).
    Refused,
    /// Refused because `config.edn` is unreadable, the bytes are not valid
    /// UTF-8, the Org page does not round-trip, or the page is a bundled Guide
    /// page.
    ReadOnly,
    /// Refused because this window does not hold the graph's owner lock.
    NoOwnerLock,
    /// The page changed since the caller read it; nothing was deleted.
    Stale,
    /// Admitted, but neither its answer nor its publication arrived within
    /// the bound: it may still complete; Tine keeps trying.
    Uncertain,
    /// Applied, but the page was discarded or edited back before it
    /// published: a later edit decides it.
    Superseded,
}

/// The newest indexed own publication of a requested page, witnessed by the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PublishedRevision {
    /// Opaque page-host key.
    pub(crate) key: String,
    /// The key's current graph-relative path at the publication check.
    pub(crate) path: String,
    /// The host version actually published, possibly newer than the wait's need.
    pub(crate) version: u64,
    /// Revision of the published bytes; None for a published deletion.
    pub(crate) rev: Option<FileRev>,
}

/// One keyed parse per submission, shared by early mail and publication.
#[derive(Clone, Default)]
pub(super) struct Handoff {
    /// The window that submitted it; none: an operation made it.
    pub(super) session: Option<u64>,
    /// The version's text, the document's.
    pub(super) bytes: Text,
    pub(super) document: Arc<Document>,
    /// What it was typed on, until the host has both.
    pub(super) typed_on: Option<(Text, Arc<Document>)>,
    pub(super) exact: bool,
    pub(super) kinds: Vec<EditKind>,
}

/// What a submit's page is serialized against.
enum Source {
    /// The text it was edited from, and the page the window last sent when that
    /// is the same text, with the block ids the window still uses.
    EditedFrom(Text, Option<Arc<Document>>),
    /// A file "Keep mine" replaces with text that was typed on no file.
    Replaced(Text),
}

/// What the bridge needs beside a mail, taken under the state mutex.
pub(super) struct MailFacts {
    pub notice: Notice,
    /// False when the mail's page is exactly the state the window submitted
    /// (R3: the bytes it took, parsed to the submitted outline, K09), or for
    /// a notice-only mail: the text is not sent again.
    pub content: bool,
    /// The keyed parse of the mailed bytes when this window submitted them.
    pub submitted: Option<Arc<Document>>,
    pub refused: Option<Refusal>,
    /// The key's current spelling, to parse its bytes as that file.
    pub spelling: String,
    /// The binding's own notices (§5, Q9).
    pub binding: BindingNotice,
    /// The window session current when the mail was collected.
    pub session: u64,
}

/// The page notices the binding keeps beside the host's (A2, REVIEW-3a).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct BindingNotice {
    /// The page's index publication failed a third time (§5).
    pub index_error: bool,
    pub observe_error: bool,
    pub twin: Option<String>,
}

/// An index publication the consumer owes (§5): a held key's disk state,
/// from the host's events in host order.
#[derive(Clone)]
pub(super) struct Publication {
    pub key: PageKey,
    /// The key's spelling when the event was taken.
    pub spelling: String,
    pub bytes: Text,
    /// An own save's host version (the index watermark it reaches, §4.4)
    /// and the Document its bytes were serialized from (R8), if it matched.
    pub own: Option<(u64, Option<Arc<Document>>)>,
    pub writer_session: Option<u64>,
    /// The pre-read stamp of the read these bytes came from, if the host's
    /// I/O took one (`BindingIo::take_stamp`, GH #623).
    pub stamp: Option<Stamp>,
}

/// What became of one publication.
pub(super) enum Indexing {
    /// Indexed, with the revision of the bytes it published (none for a
    /// removal), computed once by indexing and carried here.
    Indexed(Option<FileRev>),
    Failed,
}

/// A publication awaiting retry. A newer publication of its key, or the
/// observation of newer disk bytes, supersedes it.
struct Retry {
    publication: Publication,
    failures: u32,
    due: u64,
}

/// One driver step's results, in host order.
#[derive(Default)]
pub(super) struct Delivery {
    /// Keys the host took on without an Open (launch-recovered drafts, an
    /// operation): their index moves to the consumer before anything is
    /// published (§5). (key, spelling, the bytes the host observed for it
    /// when it has read the file: its owner's observation, (G) as amended).
    pub claimed: Vec<(PageKey, String, Option<Arc<[u8]>>)>,
    /// Index publications, in host order (§5).
    pub publications: Vec<Publication>,
    /// Edit kinds taken since each published page's last publication.
    pub kinds: Vec<(PageKey, Vec<EditKind>)>,
    /// Keys the host evicted with no publication left: their index returns
    /// to the watcher (§5, Q6). (key, spelling).
    pub evicted: Vec<(PageKey, String)>,
    /// Reads that found the bytes their page already holds (A-H1): each
    /// read's pre-read stamp, which becomes the watcher's observation of
    /// the file once the publications above are indexed. (spelling, stamp).
    pub confirmed: Vec<(String, Stamp)>,
    pub mail: Vec<(PageKey, Mail, MailFacts)>,
}

impl Delivery {
    pub fn is_empty(&self) -> bool {
        self.mail.is_empty()
            && self.publications.is_empty()
            && self.confirmed.is_empty()
            && self.claimed.is_empty()
            && self.evicted.is_empty()
    }
}

/// Binding bookkeeping beside the host, under the host state mutex. None of
/// it is page authority: losing it costs a parse, never a byte.
#[derive(Default)]
pub(super) struct Book {
    /// Admitted requests' handoffs, by (page, request id), until answered.
    pending: BTreeMap<(PageKey, u64), Handoff>,
    /// Applied versions' handoffs, kept only while the page's current buffer
    /// or its save job is that version (Q8): a conflict or failing-save loop
    /// holds the live entries, never the edit history.
    versions: BTreeMap<PageKey, BTreeMap<u64, Handoff>>,
    /// The texts the running operation gives its pages, until it is applied.
    pub(super) made: BTreeMap<PageKey, Handoff>,
    /// Edit kinds taken since the page's last publication (OG-RULES Rule 8).
    kinds: BTreeMap<PageKey, Vec<EditKind>>,
    /// The notice each subscribed page's window last received.
    notices: BTreeMap<PageKey, (Notice, BindingNotice)>,
    /// Keys whose index the publication consumer owns (§5): from Open (or
    /// the host taking the key on) until actual eviction (Q6). Written only
    /// by `own`, `collect` and eviction, which keep `orphans` with it.
    owned: BTreeSet<PageKey>,
    /// Owned keys the host did not hold when last seen (B2): the eviction
    /// candidates. A blocked one stays until it is evicted or held again.
    orphans: BTreeSet<PageKey>,
    /// Each owned key's last indexed bytes and index watermark: the newest
    /// own save version the index has applied and that save's revision (§4.4).
    index: BTreeMap<PageKey, (Text, u64, Option<FileRev>)>,
    retry: BTreeMap<PageKey, Retry>,
    /// Keys whose file read failed a third time, until a read succeeds.
    pub observe_errors: BTreeSet<PageKey>,
    /// Each key's last twin: (existing file, save version, after the rename).
    twins: BTreeMap<PageKey, (String, u64, bool)>,
    /// A collected delivery's publications are with the sink and their
    /// results not yet recorded (V5, REVIEW-3a).
    delivering: bool,
    /// The current window session: the host's generation under a
    /// process-unique name (E97). 0 until launch draws one.
    pub session: u64,
    /// No window owns the session any more (`orphan_stop`): the window
    /// crash ran once for that owner. A window reload clears it.
    orphaned: bool,
}

impl Book {
    /// Record `kind` for each written page until its next publication
    /// (OG-RULES Rule 8): a submit's kinds, or a host operation's own.
    fn took(&mut self, pages: impl IntoIterator<Item = PageKey>, kind: EditKind) {
        for page in pages {
            let kinds = self.kinds.entry(page).or_default();
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
    }

    /// The keys whose index the publication consumer owns.
    pub fn owned(&self) -> &BTreeSet<PageKey> {
        &self.owned
    }

    /// Take `keys`' index ownership ahead of the host holding them (an
    /// Open's admission, launch's recovered pages); one never held is an
    /// orphan from the start (B2: a failed Open still ends in eviction).
    pub fn own<F: HostIo>(&mut self, keys: impl IntoIterator<Item = PageKey>, host: &Host<F>) {
        for key in keys {
            if !host.pages.contains_key(&key) {
                self.orphans.insert(key.clone());
            }
            self.owned.insert(key);
        }
    }

    /// Take this step's results: its events (drained once progress has read
    /// them) routed to answers and publications, and every mail.
    pub fn collect<F: BindingIo, C: Clock>(&mut self, progress: &mut Progress<F, C>) -> Delivery {
        progress.host.held = Some(BTreeSet::new());
        let now = progress.clock.now_ms();
        let events = progress.take_events();
        let mut delivery = Delivery::default();
        // Ownership follows the keys whose holding changed (M4, B2): a newly
        // held page, or the save job's page, is claimed; an owned key the
        // host no longer holds becomes an orphan.
        let moved = progress.take_moved();
        let host = &progress.host;
        for key in &moved {
            work(Work::Book, 1);
            if host.pages.contains_key(key) {
                self.orphans.remove(key);
            } else if self.owned.contains(key) {
                self.orphans.insert(key.clone());
            }
        }
        let held = moved.iter().filter(|key| host.pages.contains_key(*key));
        let taken = held
            .chain(host.job.as_ref().map(|job| &job.page))
            .inspect(|_| work(Work::Book, 1))
            .filter(|key| !self.owned.contains(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in taken {
            if !host.pages.contains_key(&key) {
                self.orphans.insert(key.clone());
            }
            self.owned.insert(key.clone());
            let observed = (host.pages.get(&key))
                .and_then(|page| page.obs.clone())
                .flatten();
            delivery
                .claimed
                .push((key.clone(), host.fs.spelling(&key), observed));
        }
        let mut made = Vec::new();
        let operation = (host.worker.as_ref()).and_then(|worker| worker.application.as_ref());
        if !matches!(operation, Some(Application::Operation { .. })) {
            for (key, mut handoff) in std::mem::take(&mut self.made) {
                let was = handoff.typed_on.take();
                let page = (host.pages.get(&key)).filter(|page| page.buf == handoff.bytes);
                if page.is_some() {
                    let now = (handoff.bytes.clone(), handoff.document.clone());
                    made.extend(was.into_iter().chain([now]).map(|text| (key.clone(), text)));
                }
                let versions = page.map(|page| (page.version, self.versions.entry(key)));
                versions.map(|(at, all)| all.or_default().entry(at).or_insert(handoff));
            }
        }
        let documents = &mut progress.host.documents;
        for (key, (text, document)) in made {
            documents.of(&key).keep(&text, &document);
        }
        let mut answered = BTreeMap::new();
        let mut refused = BTreeMap::new();
        let documents = &progress.host.documents;
        let pages = &progress.host.pages;
        let at = |page: &PageKey, version| {
            let page = pages.get(page).filter(|page| page.version == version);
            page.map(|page| page.buf.clone())
        };
        for event in &events {
            match event {
                Event::Answer { page, answer } => {
                    let Some(mut handoff) = self.pending.remove(&(page.clone(), answer.id)) else {
                        continue;
                    };
                    if answer.took {
                        if handoff.exact {
                            answered.insert((page.clone(), answer.id), handoff.bytes.clone());
                        }
                        for kind in &handoff.kinds {
                            self.took([page.clone()], *kind);
                        }
                        // Joined at once with text that waited here.
                        let joined = at(page, answer.version).filter(|now| *now != handoff.bytes);
                        if let Some(now) = joined {
                            if let Some(document) = documents.page(page, &now) {
                                handoff.document = document.clone();
                            }
                            handoff.bytes = now;
                        }
                        self.versions
                            .entry(page.clone())
                            .or_default()
                            .insert(answer.version, handoff);
                    }
                }
                Event::Joined {
                    page,
                    from,
                    version,
                    document: Some(document),
                } => {
                    if let Some(bytes) = at(page, *version) {
                        let versions = self.versions.entry(page.clone()).or_default();
                        let (sent, document) = (versions.get(from).cloned(), document.clone());
                        let sent = sent.unwrap_or_default();
                        versions.insert(
                            *version,
                            Handoff {
                                bytes,
                                document,
                                ..sent
                            },
                        );
                    }
                }
                Event::Published {
                    page,
                    bytes,
                    version,
                    ..
                } => {
                    if let Some(kinds) = self.kinds.remove(page) {
                        delivery.kinds.push((page.clone(), kinds));
                    }
                    // A twin that failed a save clears once one publishes; a
                    // twin found after a rename stays past that save's own
                    // publication (Q9: it neither invents nor cancels it).
                    if self.twins.get(page).is_some_and(|(_, at, saved)| {
                        *version > *at || (!*saved && *version == *at)
                    }) {
                        self.twins.remove(page);
                    }
                    let handoff = self
                        .versions
                        .get(page)
                        .and_then(|v| v.get(version))
                        .filter(|h| h.bytes == *bytes);
                    self.retry.remove(page);
                    delivery.publications.push(Publication {
                        key: page.clone(),
                        spelling: progress.host.fs.spelling(page),
                        bytes: bytes.clone(),
                        writer_session: handoff.and_then(|h| h.session),
                        own: Some((*version, handoff.map(|h| h.document.clone()))),
                        stamp: progress.host.fs.take_stamp(page),
                    });
                }
                Event::Observed { page, bytes } => {
                    self.retry.remove(page);
                    delivery.publications.push(Publication {
                        key: page.clone(),
                        spelling: progress.host.fs.spelling(page),
                        bytes: bytes.clone(),
                        own: None,
                        writer_session: None,
                        stamp: progress.host.fs.take_stamp(page),
                    });
                }
                Event::Confirmed(page) => {
                    if let Some(stamp) = progress.host.fs.take_stamp(page) {
                        let spelling = progress.host.fs.spelling(page);
                        delivery.confirmed.push((spelling, stamp));
                    }
                }
                Event::Refused { page, id, reason } => {
                    refused.insert((page.clone(), *id), *reason);
                }
                Event::Twin {
                    page,
                    existing,
                    version,
                    saved,
                } => {
                    self.twins
                        .insert(page.clone(), (existing.clone(), *version, *saved));
                }
                Event::ObserveError(page) => {
                    self.observe_errors.insert(page.clone());
                }
                _ => {}
            }
        }
        // Due retries go first: each is older than any event of its key,
        // and an event of its key has superseded it above.
        let due = self
            .retry
            .iter()
            .inspect(|_| work(Work::Book, 1))
            .filter(|(_, retry)| retry.due <= now)
            .map(|(_, retry)| retry.publication.clone());
        delivery.publications.splice(0..0, due.collect::<Vec<_>>());
        for key in self.evictable(&progress.host, &delivery.publications) {
            progress.host.fs.release_admission(&key);
            self.owned.remove(&key);
            self.orphans.remove(&key);
            self.index.remove(&key);
            self.twins.remove(&key);
            self.observe_errors.remove(&key);
            delivery
                .evicted
                .push((key.clone(), progress.host.fs.spelling(&key)));
        }
        let host = &mut progress.host;
        // A request answered for an earlier window generation has no answer
        // event; once applied, nothing names its handoff.
        let applied = host.last_applied;
        self.pending.retain(|(_, id), _| {
            work(Work::Book, 1);
            *id > applied
        });
        let keys: Vec<_> = host.outbox.keys().cloned().collect();
        work(Work::Book, keys.len());
        // No other page has a version that this step ended.
        let saved = delivery.publications.iter().map(|sent| sent.key.clone());
        for page in moved.into_iter().chain(saved).chain(keys.iter().cloned()) {
            host.release_documents(&page);
            let versions = self.versions.entry(page.clone()).or_default();
            let job = host.job.as_ref().filter(|job| job.page == page);
            let live = [
                host.pages.get(&page).map(|p| p.version),
                job.map(|j| j.version),
            ];
            versions.retain(|version, _| {
                work(Work::Book, 1);
                live.contains(&Some(*version))
            });
            if versions.is_empty() {
                self.versions.remove(&page);
            }
        }
        for page in keys {
            let Some(mail) = host.receive(&page) else {
                continue;
            };
            let exact = match (&mail.page, &mail.answer) {
                (Some(state), Some(answer)) => {
                    answer.took
                        && state.version == answer.version
                        && answered.get(&(page.clone(), answer.id)) == Some(&state.buf)
                }
                _ => false,
            };
            // Also where the page took the file's layout at this version
            // (`Host::adopt_read`): the same outline keeps its block ids.
            let submitted = mail.page.as_ref().and_then(|s| {
                let h = self.versions.get(&page)?.get(&s.version)?;
                Some(h.document.clone())
            });
            let refused = mail
                .answer
                .as_ref()
                .and_then(|answer| refused.get(&(page.clone(), answer.id)).copied());
            delivery.mail.push((
                page,
                mail,
                MailFacts {
                    notice: Notice::default(),
                    content: !exact,
                    submitted,
                    refused,
                    spelling: String::new(),
                    binding: BindingNotice::default(),
                    session: 0,
                },
            ));
        }
        // A notice that changed without a page change still reaches the
        // window (§3.3); only subscribed pages are walked.
        let mailed: BTreeSet<_> = delivery
            .mail
            .iter()
            .map(|(page, ..)| page.clone())
            .collect();
        let generation = host.generation;
        let quiet: Vec<_> = host
            .subscriptions
            .iter()
            .inspect(|_| work(Work::Book, 1))
            .filter(|page| !mailed.contains(*page) && host.pages.contains_key(*page))
            .cloned()
            .collect();
        for page in quiet {
            let notice = (progress.notice(&page), self.binding_notice(&page));
            if self.notices.get(&page) != Some(&notice) {
                delivery.mail.push((
                    page.clone(),
                    Mail {
                        page: progress.host.pages.get(&page).cloned(),
                        answer: None,
                        generation,
                    },
                    MailFacts {
                        notice: Notice::default(),
                        content: false,
                        submitted: None,
                        refused: None,
                        spelling: String::new(),
                        binding: BindingNotice::default(),
                        session: 0,
                    },
                ));
            }
        }
        // `window_crash` clears the outbox under this lock, so all mail here
        // is the current window's; mail a reload overtakes in flight keeps
        // its old session, and the window drops it.
        for (page, _, facts) in &mut delivery.mail {
            facts.session = self.session;
            facts.notice = progress.notice(page);
            facts.spelling = progress.host.fs.spelling(page);
            facts.binding = self.binding_notice(page);
            self.notices
                .insert(page.clone(), (facts.notice.clone(), facts.binding.clone()));
        }
        let subscribed = &progress.host.subscriptions;
        self.notices.retain(|page, _| {
            work(Work::Book, 1);
            subscribed.contains(page)
        });
        self.delivering |= !delivery.publications.is_empty();
        delivery
    }

    /// Owned keys the host no longer holds, with nothing left to publish:
    /// the host releases them (`Holding::releases`), and no retry or
    /// `pending` publication (Q6: a dirty page closed by the window stays held until
    /// its save and cleanup finish).
    fn evictable<F: HostIo>(&self, host: &Host<F>, pending: &[Publication]) -> Vec<PageKey> {
        self.orphans
            .iter()
            .filter(|key| {
                work(Work::Book, 2 + host.queue.len() + pending.len());
                host.holding(key).releases()
                    && !self.retry.contains_key(*key)
                    && !pending.iter().any(|p| &p.key == *key)
            })
            .cloned()
            .collect()
    }

    /// Record a delivery's index results in order (§5): success advances
    /// the key's watermark; a failure retries with the save backoff.
    pub fn record(&mut self, results: Vec<(Publication, Indexing)>, now: u64) {
        self.delivering = false;
        for (publication, indexing) in results {
            let key = publication.key.clone();
            let failures = self.retry.get(&key).map_or(0, |retry| retry.failures);
            match indexing {
                Indexing::Indexed(rev) => {
                    self.retry.remove(&key);
                    let own = publication.own.as_ref().map_or(0, |(v, _)| *v);
                    let indexed = self.index.entry(key).or_default();
                    if own > 0 && own >= indexed.1 {
                        indexed.1 = own;
                        indexed.2 = rev;
                    }
                    indexed.0 = publication.bytes;
                }
                Indexing::Failed => {
                    let failures = failures.saturating_add(1);
                    let due = now.saturating_add(backoff(failures));
                    self.retry.insert(
                        key,
                        Retry {
                            publication,
                            failures,
                            due,
                        },
                    );
                }
            }
        }
    }

    /// The earliest retry due, for the driver's sleep (§5).
    pub fn next_retry<F: HostIo>(&self, _host: &Host<F>) -> Option<u64> {
        self.retry.iter().map(|(_, retry)| retry.due).min()
    }

    /// Who publishes `key`'s index now (§5, Q6).
    pub fn owner<F: HostIo>(&self, key: &str, _host: &Host<F>) -> Owner {
        if self.owned.contains(key) {
            Owner::Consumer
        } else {
            Owner::Watcher
        }
    }

    fn binding_notice(&self, key: &str) -> BindingNotice {
        BindingNotice {
            index_error: self.index_error(key),
            observe_error: self.observe_errors.contains(key),
            twin: self.twins.get(key).map(|(existing, ..)| existing.clone()),
        }
    }

    fn index_error(&self, key: &str) -> bool {
        self.retry.get(key).is_some_and(|retry| retry.failures >= 3)
    }
}

/// The window's page-mail sink, kept across a relaunch.
type MailSink = Arc<Mutex<Box<dyn FnMut(PageMail) + Send>>>;
/// Where each published page's edit kinds go (OG-RULES Rule 8), kept across
/// a relaunch.
type KindsSink = Arc<Mutex<Box<dyn FnMut(&str, &[EditKind]) + Send>>>;

/// A binding's launch parameters (`PageHost::start`).
#[derive(Clone)]
pub(super) struct Launch {
    pub(super) store: Arc<Store>,
    pub(super) app_data: std::path::PathBuf,
    pub(super) graph_id: String,
    /// Whether this host owns its draft namespace (relaunches keep it).
    pub(super) drafts: DraftOwnership,
    pub(super) mail: MailSink,
    pub(super) kinds: KindsSink,
    pub(super) asks: AlwaysAsks,
}

/// Whether a starting host owns its graph's device-local draft namespace.
/// Its caller's owner claim answers it, once (the owner lock is the only
/// serializer of the namespace): an `Unowned` host writes no draft, which
/// fails typed (draft I/O stays down, and Retry cannot bring it up); its
/// page saves are unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftOwnership {
    /// The caller holds the graph's owner lock: drafts as usual.
    Owned,
    /// No lease (the lock call failed or is unsupported): no draft writes.
    Unowned,
}

/// A host stopped for a restore (§7 step 4): the binding holds no host,
/// and only `relaunch` binds one again, on the tree as it then is.
#[must_use = "a stopped binding is relaunched after the restore"]
pub struct Stopped {
    launch: Launch,
}

impl Stopped {
    /// Launch one fresh host for the same binding and page-mail sink (§7
    /// step 6), on success and on a partial restore failure alike. The
    /// error says why no host could start, as `PageHost::start`'s does.
    pub fn relaunch(self) -> Result<PageHost, String> {
        PageHost::launch(self.launch)
    }
}

/// The version a request carries when it was typed on no version the host
/// holds: host versions start at 1, so it is always stale.
const STALE: u64 = 0;

/// A request to a driver that ended: nothing answers (a host that panicked).
const ENDED: &str = "page host driver ended";

/// The driver ended: nothing typed from now on is saved, so the window says so.
fn stopped() -> PageRefusal {
    let message = "saving has stopped. Copy your edits, then restart Tine".into();
    PageRefusal::Failed { message }
}

/// Admit `request` under `session`'s window generation; on admission
/// its handoffs wait for its answer, and an Open's key is the
/// consumer's (§5) in the same step, so no collection can evict it in
/// between. A session that is not current is not admitted.
fn admit(
    state: &mut State<ProductionIo, SystemClock>,
    session: u64,
    mut request: Request,
    handoffs: Vec<(PageKey, Handoff)>,
) -> Result<(), PageRefusal> {
    if session != state.book.session {
        return Err(PageRefusal::NotAdmitted);
    }
    request.generation = state.progress.host.generation;
    let id = request.id;
    let open = (request.kind == RequestKind::Open).then(|| request.page.clone());
    match state.progress.with_host(|host| host.admit(request)) {
        Disposition::Applied => {
            let documents = &mut state.progress.host.documents;
            for (page, mut handoff) in handoffs {
                if let Some((text, document)) = handoff.typed_on.take() {
                    documents.of(&page).keep(&text, &document);
                }
                documents.of(&page).keep(&handoff.bytes, &handoff.document);
                state.book.pending.insert((page, id), handoff);
            }
            state.book.own(open, &state.progress.host);
            Ok(())
        }
        _ => Err(PageRefusal::NotAdmitted),
    }
}

impl PageHost {
    /// Replace the graph's live page, journal, asset-sidecar and config set
    /// with `files`; unlisted live text is retired into recovery folders.
    /// Contract: `crate::restore::restore`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn restore(
        kind: tine_store::EditKind,
        store: &Store,
        files: Vec<crate::RestoreFile>,
        graph_text: Option<(&[String], bool)>,
    ) -> Result<crate::RestoreReport, crate::RestoreFailed> {
        crate::restore::restore(kind, store, files, graph_text)
    }

    /// Plan, lock, revalidate on the driver (§1), waiting for its answer
    /// as long as it runs. None once it is stopping or ended.
    fn locked<R: Send + 'static>(
        &self,
        mut step: impl FnMut(&mut Host<ProductionIo>) -> R + Send + 'static,
    ) -> Option<R> {
        let shared = &self.driver.shared;
        let step =
            move |state: &mut State<ProductionIo, SystemClock>| state.progress.with_host(&mut step);
        shared.locked_step(Deadline::Never, step).ok()
    }

    /// The session commands must carry now (tests; the window learns it
    /// from `window_reloaded`).
    #[cfg(test)]
    pub(crate) fn session(&self) -> u64 {
        let shared = &self.driver.shared;
        shared.read(|state| state.book.session).expect(ENDED)
    }

    /// A window (re)load (`window_crash`): unsent input is lost, admitted
    /// requests keep their custody, and the window gets a fresh session and
    /// the first request id the host can admit (R8).
    pub fn window_reloaded(&self) -> Reloaded {
        let reloaded = self.driver.shared.call(|state| {
            let next_id = state.progress.with_host(|host| {
                host.window_crash();
                host.last_admitted.saturating_add(1)
            });
            state.book.session = next_session();
            state.book.orphaned = false;
            Reloaded {
                session: state.book.session,
                next_id,
            }
        });
        reloaded.expect(ENDED)
    }

    /// [`admit`] on the driver.
    fn admit(
        &self,
        session: u64,
        request: Request,
        handoffs: Vec<(PageKey, Handoff)>,
    ) -> Result<(), PageRefusal> {
        let admit = move |state: &mut State<ProductionIo, SystemClock>| {
            admit(state, session, request, handoffs)
        };
        let admitted = self.driver.shared.admission(admit);
        admitted.unwrap_or_else(|_| Err(stopped()))
    }

    /// `page_open` (§2, F4): every editable page, including one with no file
    /// yet, is opened first. With no file the create-only checks run here,
    /// never on its keystrokes. Returns the page's key, and whether `page`
    /// names that key's entry (the window's baseline, S5).
    /// The page's index moves to the publication consumer here (§5), under
    /// the writer: a watcher reconcile already running for it finishes
    /// first, and the consumer publishes the Open read. An unchanged file
    /// keeps its row through the hold, so an open publishes nothing
    /// (PERF-FIXES D4).
    pub fn open(&self, session: u64, id: u64, page: &PageId) -> Result<Opened, PageRefusal> {
        self.open_file(session, id, page, None)
    }

    /// Open the day `page` was proposed for: the proposal, revalidated under the
    /// writer that establishes host custody of its vacant path, or the one file
    /// that took the day since the window read it. Its text then meets the
    /// window's like any outside change; equal text too is a conflict at first,
    /// until the next look at the file. Two files are refused by name.
    pub fn open_journal_proposal(
        &self,
        session: u64,
        id: u64,
        page: &PageId,
        day: tine_names::Day,
    ) -> Result<Opened, PageRefusal> {
        match self.open_file(session, id, page, Some(day)) {
            Err(PageRefusal::DayFiles { files }) if files.len() == 1 => {
                self.open_file(session, id, &files[0].as_str().into(), None)
            }
            opened => opened,
        }
    }

    /// Verify that `(session, key)` is an active admitted slot in this host
    /// and return its sealed [`Admission`], or refuse with [`PageRefusal::NotAdmitted`].
    pub fn admitted(&self, session: u64, key: &str) -> Result<Admission, PageRefusal> {
        let key = key.to_owned();
        let found = self.driver.shared.read(move |state| {
            let host = &state.progress.host;
            if session != state.book.session
                || !host.alive
                || !host.admission_open
                || !host.keys.contains(&key)
            {
                return Err(PageRefusal::NotAdmitted);
            }
            Ok(Admission { session, key })
        });
        found.unwrap_or_else(|_| Err(stopped()))
    }

    fn open_file(
        &self,
        session: u64,
        id: u64,
        page: &PageId,
        proposal: Option<tine_names::Day>,
    ) -> Result<Opened, PageRefusal> {
        let (key, spelling, held, baseline_entry) = self.try_identify(page).ok_or_else(stopped)?;
        if !held && proposal.is_none() {
            tine_engine::check_admission(&self.store, &spelling.file(), None, None, true)?;
        }
        self.try_register(&key, &spelling).ok_or_else(stopped)?;
        let request = Request {
            id,
            generation: 0,
            page: key.clone(),
            kind: RequestKind::Open,
        };
        // Under the writer, which the driver takes first (lock order).
        let (held, store) = (key.clone(), self.store.clone());
        let admitted = self
            .driver
            .shared
            .admission_writer(&self.store, move |writing, state| {
                let proposal = if let Some(day) = proposal {
                    let vacant = store
                        .host_seam()
                        .admit_journal_proposal(day, &spelling)
                        .map_err(|error| PageRefusal::Failed {
                            message: super::production::store_error_message(error),
                        })?;
                    Some(vacant.map_err(|files| match &files[..] {
                        [] => PageRefusal::Failed {
                            message: "Journal destination changed before editing.".into(),
                        },
                        files => PageRefusal::DayFiles {
                            files: files.iter().map(|file| file.as_str().into()).collect(),
                        },
                    })?)
                } else {
                    None
                };
                writing.hold_current(held.clone());
                let admitted = admit(state, session, request, vec![]);
                if admitted.is_ok() {
                    if let Some(proposal) = proposal {
                        state
                            .progress
                            .host
                            .fs
                            .day_proposals
                            .insert(held.clone(), proposal);
                    }
                }
                if admitted.is_err() && !state.book.owned().contains(&held) {
                    writing.release(Some(&held));
                }
                admitted.map(|()| state.progress.host.fs.spelling(&held))
            });
        let admitted = admitted.unwrap_or_else(|_| Err(stopped()));
        admitted.map(|path| Opened {
            key,
            path,
            baseline_entry,
        })
    }

    /// The comparison source for a page DTO typed on `version` (§3.2, Q1),
    /// the resolve base, and the version the request carries. An ordinary
    /// submit on the current version compares with the host buffer at that
    /// version. A resolve compares with exactly the bytes its token names,
    /// which become its base: one snapshot, so the bytes checked are the
    /// bytes the resolve installs and replaces, whatever is observed later.
    /// What the text was typed on is the page's answer (`Page::base`): typed on
    /// no file, it was not edited from those bytes.
    /// A stale submit has only the one it brings along, and a resolve has none
    /// when its token no longer names the observed disk state: the host no longer holds the
    /// bytes the user chose to overwrite, so the host refuses it (`STALE`) and
    /// the window is shown the newer disk to resolve again.
    fn source(
        &self,
        key: &str,
        version: u64,
        resolve: Option<&DiskToken>,
    ) -> (String, Option<Source>, Option<Text>, u64) {
        let (key, resolve) = (key.to_owned(), resolve.cloned());
        let unknown = (key.clone(), None, None, STALE);
        let read = move |state: &State<ProductionIo, SystemClock>| {
            let host = &state.progress.host;
            let spelling = if host.keys.contains(&key) {
                host.fs.spelling(&key)
            } else {
                key.clone()
            };
            match (resolve.as_ref(), host.pages.get(&key)) {
                (Some(token), Some(page)) => match &page.obs {
                    Some(obs) if DiskToken::of(obs) == *token => {
                        let source = match page.base {
                            Base::Known(None) => Source::Replaced(obs.clone()),
                            _ => Source::EditedFrom(obs.clone(), None),
                        };
                        (spelling, Some(source), Some(obs.clone()), version)
                    }
                    _ => (spelling, None, None, STALE),
                },
                (Some(_), None) => (spelling, None, None, STALE),
                (None, Some(page)) if page.version == version => {
                    let sent = state.book.versions.get(&key).and_then(|v| v.get(&version));
                    let sent = sent.filter(|h| h.bytes == page.buf);
                    let sent = sent.map(|h| h.document.clone());
                    let source = Source::EditedFrom(page.buf.clone(), sent);
                    (spelling, Some(source), None, version)
                }
                (None, _) => (spelling, None, None, version),
            }
        };
        // A host that ended admits nothing: the request is stale.
        self.driver.shared.read(read).unwrap_or(unknown)
    }

    /// The per-submit checks and serialization (§3.2), before admission.
    fn serialize(
        &self,
        session: u64,
        spelling: &str,
        dto: &PageDto,
        source: Option<&Source>,
        kinds: &[EditKind],
    ) -> Result<(Text, Handoff), PageRefusal> {
        let file = PageId::from(spelling).file();
        let (old, typed_on) = match source {
            Some(Source::EditedFrom(text, sent)) => (text, TypedOn::Old(sent.as_deref())),
            Some(Source::Replaced(text)) => (text, TypedOn::NoFile),
            None => (&None, TypedOn::Old(None)),
        };
        let (raw, (doc, exact)) =
            tine_engine::serialize_host_input(&self.store, &file, dto, old.as_deref(), typed_on)?;
        let bytes: Text = Some(Arc::from(raw));
        let page = PageId::from(spelling);
        let before = match source {
            Some(Source::EditedFrom(Some(text), sent)) => {
                let row = || self.store.host_seam().row_document(&page, text);
                let document = sent.clone().or_else(row);
                document.map(|document| (Some(text.clone()), document))
            }
            _ => None,
        };
        let handoff = Handoff {
            session: Some(session),
            bytes: bytes.clone(),
            document: Arc::new(doc),
            typed_on: before,
            exact,
            kinds: kinds.to_vec(),
        };
        Ok((bytes, handoff))
    }

    /// `page_submit` (§3.1): serialize against the request's comparison
    /// source, then admit. A refusal here was never sent.
    #[cfg(any(test, feature = "test-faults"))]
    #[allow(clippy::too_many_arguments)]
    pub fn submit(
        &self,
        session: u64,
        id: u64,
        key: &str,
        dto: &PageDto,
        version: u64,
        resolve: Option<&DiskToken>,
        kinds: &[EditKind],
    ) -> Result<(), PageRefusal> {
        self.submit_inner(session, id, key, dto, version, resolve, None, kinds)
    }

    #[allow(clippy::too_many_arguments)]
    fn submit_inner(
        &self,
        session: u64,
        id: u64,
        key: &str,
        dto: &PageDto,
        version: u64,
        resolve: Option<&DiskToken>,
        from: Option<&PageDto>,
        kinds: &[EditKind],
    ) -> Result<(), PageRefusal> {
        let (spelling, mut source, base, mut version) = self.source(key, version, resolve);
        if let Some(from) = from {
            let (text, made) = self.serialize(session, &spelling, from, None, &[])?;
            let typed_on = Source::EditedFrom(text, Some(made.document));
            (source, version) = (Some(typed_on), STALE);
        }
        let (bytes, handoff) = self.serialize(session, &spelling, dto, source.as_ref(), kinds)?;
        // L9-04: every live resolution, including whole-page Keep mine, keeps
        // the reviewed disk bytes before any submit can publish over them.
        if let Some(Some(old)) = &base {
            self.store
                .stage_marker_copy(&PageId::from(spelling).file(), old)?;
        }
        let from = match source {
            Some(Source::EditedFrom(text, _)) if from.is_some() => Some(text),
            _ => None,
        };
        let request = Request {
            id,
            generation: 0,
            page: key.into(),
            kind: RequestKind::Submit {
                bytes,
                version,
                resolve: base,
                from,
            },
        };
        self.admit(session, request, vec![(key.into(), handoff)])
    }

    /// `page_move` (§3.1, §8): both endpoints serialized as ordinary submits
    /// on their versions, admitted as the model's two-page move.
    #[allow(clippy::too_many_arguments)]
    pub fn move_blocks(
        &self,
        session: u64,
        id: u64,
        source: (&str, &PageDto, u64),
        receiver: (&str, &PageDto, u64),
        kinds: &[EditKind],
    ) -> Result<(), PageRefusal> {
        let (source_key, source_dto, source_version) = source;
        let (receiver_key, receiver_dto, receiver_version) = receiver;
        let (spelling, old, ..) = self.source(source_key, source_version, None);
        let (source_text, source_handoff) =
            self.serialize(session, &spelling, source_dto, old.as_ref(), kinds)?;
        let (spelling, old, ..) = self.source(receiver_key, receiver_version, None);
        let (receiver_text, receiver_handoff) =
            self.serialize(session, &spelling, receiver_dto, old.as_ref(), kinds)?;
        let request = Request {
            id,
            generation: 0,
            page: source_key.into(),
            kind: RequestKind::Move {
                receiver: receiver_key.into(),
                source_text,
                receiver_text,
                source_version,
                receiver_version,
            },
        };
        self.admit(
            session,
            request,
            vec![
                (source_key.into(), source_handoff),
                (receiver_key.into(), receiver_handoff),
            ],
        )
    }

    /// Submit edits using a sealed [`Admission`] returned by [`Self::open`],
    /// [`Self::open_journal_proposal`], or [`Self::admitted`]. One the host
    /// refused as `behind` brings `from`, the page it was typed on, and what
    /// it changed there is made in the page as it is now.
    #[allow(clippy::too_many_arguments)]
    pub fn submit_admitted(
        &self,
        admission: &Admission,
        id: u64,
        dto: &PageDto,
        version: u64,
        resolve: Option<&DiskToken>,
        from: Option<&PageDto>,
        kinds: &[EditKind],
    ) -> Result<(), PageRefusal> {
        self.submit_inner(
            admission.session,
            id,
            &admission.key,
            dto,
            version,
            resolve,
            from,
            kinds,
        )
    }
}

impl Drop for PageHost {
    /// Stop and join the driver (its last step's results have been
    /// delivered), then hand every held page's index back to the watcher,
    /// which rereads them from disk. A driver that panicked (a host bug)
    /// hands them back too, before its panic goes on (s3b O6). A writer lock
    /// another writer's panic poisoned is taken over: handing pages back
    /// writes nothing, and a panic here while unwinding would abort.
    fn drop(&mut self) {
        let joined = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.driver.join()));
        let writing = self.store.host_seam().writing(true);
        writing.release(None);
        drop(writing);
        if let Err(panic) = joined {
            std::panic::resume_unwind(panic);
        }
    }
}

#[path = "binding_bridge.rs"]
mod bridge;
#[cfg(test)]
use bridge::index;
use bridge::Bridge;

#[path = "binding_retained.rs"]
mod retained;
#[cfg(test)]
pub(super) use retained::stop_state;

#[path = "binding_outside.rs"]
mod outside;
pub(super) use outside::AlwaysAsks;
#[path = "binding_publication.rs"]
mod publication;

#[path = "binding_launch.rs"]
mod launch;

#[path = "binding_delete.rs"]
mod delete;
#[path = "binding_read.rs"]
mod read;
pub use read::{HostRead, HostReadError};
#[path = "binding_apply.rs"]
mod apply;
#[path = "binding_spelling.rs"]
mod spelling;
#[cfg(any(test, feature = "test-faults"))]
#[path = "binding_test_hooks.rs"]
mod test_hooks;
#[cfg(test)]
pub(super) use apply::creation_refusal;
pub use apply::{ApplyRefusal, HostInputs};
#[cfg(test)]
pub(super) use retained::unsaved;
pub(super) use retained::FlushRefusal;
#[cfg(feature = "test-faults")]
pub use retained::OPERATION_WAIT;
#[cfg(test)]
use tests::rename::RenameRefusal;
#[cfg(test)]
#[path = "binding_tests.rs"]
mod tests;
