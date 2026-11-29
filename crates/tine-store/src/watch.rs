//! Per-store file observation. The writer mutex orders reconciliation with
//! transactions; the subscription only sees completed publications.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};
use tine_base::clock::Instant;

use notify::Watcher;

mod custom_css;
#[cfg(test)]
mod generation_tests;
mod launch;
mod racy;
mod rebuild;
#[cfg(test)]
pub(crate) use rebuild::REBUILD_WRITER_TIME;
mod reconcile;
mod restore;
mod runtime;
#[cfg(feature = "test-faults")]
mod test_drain;
use runtime::run;
pub(crate) use runtime::RACY_FOLLOW_UP;
mod stamp;
#[cfg(test)]
pub(crate) use stamp::STAMPS_BY_PATH;
#[cfg(test)]
use stamp::STAMP_HASHES;
pub(crate) use stamp::{stamp_from_metadata, stamp_metadata, RACY_WINDOW};

pub(crate) use launch::{Baseline, Deferred};

use crate::asset_watch::{AssetObserver, AssetPending, AssetScope};
use crate::launch_diag::{
    micros, CollectTimes, DiffStats, DiffTrigger, FileFacts, FillStats, TimedIter,
};
use crate::model::{Graph, SyncFileResult};
use crate::store::{
    ChangeFeed, ChangeKind, ConfigState, Day, FileId, FileRev, LoadError, LoadState, LoadStatus,
    Origin, PageId, WatchBatch, WatchMode,
};

/// Boundary between "a burst of ordinary edits" and "an external revision"
/// (a VCS checkout, branch switch or first big sync; master 1229f32fb, GH
/// #337). One atomic save is at most two paths and a human-scale sync delta is
/// single digits to low tens; a checkout is typically hundreds. Above it a
/// drained batch escalates to the full stat diff, where an unchanged file
/// costs one stat instead of a hash, and the window adapter announces the
/// revision as one bulk event.
pub(crate) const BULK_CHANGE_THRESHOLD: usize = 32;

/// Directory names whose churn can never describe graph text: a repository or
/// a sync client's bookkeeping parked inside the graph (`git gc`, an index
/// lock per command, a `.stversions` sweep; master cd2d7562a). Every name is
/// outside graph text on its own (`graph_text_directory_scannable` refuses
/// dot-directories and `node_modules`); `tool_noise_dirs_never_hold_graph_text`
/// pins that, so this list can never hide a page. Matched relative to the
/// graph root, so a graph that itself lives under `.git/` is unaffected.
const TOOL_NOISE_DIRS: &[&str] = &[
    ".bzr",
    ".git",
    ".hg",
    ".jj",
    ".stfolder",
    ".stversions",
    ".svn",
    "node_modules",
];

fn path_is_tool_noise(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|relative| {
        relative.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|name| TOOL_NOISE_DIRS.contains(&name))
        })
    })
}

/// True only when EVERY path of the event is tool noise. Never for a
/// rescan-required or pathless event, and never for a rename with one
/// ordinary side (a file moved out of `.git` must still be seen).
fn event_is_tool_noise(event: &notify::Event, root: &Path) -> bool {
    !event.need_rescan()
        && !event.paths.is_empty()
        && event
            .paths
            .iter()
            .all(|path| path_is_tool_noise(root, path))
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
    identity: u128,
    changed: i128,
    rev: Option<FileRev>,
}

pub(crate) type RestoreBaseline = HashMap<PathBuf, Stamp>;

/// A settled read refusal, valid only for this exact metadata observation.
/// Kept in memory: changing or replacing the file makes it eligible again.
struct ReadRefusal {
    stamp: Stamp,
    reason: String,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let mut value = stamp_metadata(path)?;
    #[cfg(test)]
    STAMP_HASHES.with(|count| count.set(count.get() + 1));
    value.rev = FileRev::from_file(path).ok();
    Some(value)
}

/// Where a reconcile sends the keys of held paths that changed on disk, and
/// a held page's read (`Store::page`) the key of one whose file moved since
/// its owner's last indexed observation, with where to say once that
/// observation is indexed, found unchanged or failed (A-H1).
pub(crate) type Forward = Box<dyn Fn(Vec<String>, Option<Observed>) + Send + Sync>;

/// Told when a forwarded observation settled: its publication indexed, or
/// nothing to publish (`Ok`), or the owner's read failed (that error).
pub(crate) type Observed = Sender<std::io::Result<()>>;

/// One explicit refresh's observation debt, using the existing owner replies.
/// The count distinguishes completion from a driver dropping its reply senders.
struct Observations {
    done: Observed,
    observed: Receiver<std::io::Result<()>>,
    count: usize,
}

impl Observations {
    fn new() -> Self {
        let (done, observed) = mpsc::channel();
        Self {
            done,
            observed,
            count: 0,
        }
    }
}

/// The read error an owner's failed observation answers (A-H1): its OS
/// error when it has one, else one naming the failed operation.
pub(crate) fn observation_failed(
    os_error: Option<i32>,
    operation: Option<&'static str>,
) -> std::io::Error {
    os_error.map_or_else(
        || std::io::Error::other(operation.unwrap_or("page read failed")),
        std::io::Error::from_raw_os_error,
    )
}

/// How long a held page's read waits for its forwarded observation (A-H1),
/// and the page host's `OPERATION_WAIT`, which is defined as this.
pub(crate) const OBSERVED_WAIT: Duration = Duration::from_secs(10);

thread_local! {
    /// Set on the thread that runs forwarded observations (the page host's
    /// driver): a read waiting for one must never run there.
    static OBSERVER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Mark the calling thread as the one that runs forwarded observations.
pub(crate) fn mark_observer_thread() {
    OBSERVER.with(|observer| observer.set(true));
}

/// Whether the calling thread runs forwarded observations.
pub(crate) fn on_observer_thread() -> bool {
    OBSERVER.with(std::cell::Cell::get)
}

/// The file facts of one watcher snapshot (`Core::file_facts`).
fn snapshot_file_facts(snapshot: &HashMap<PathBuf, Stamp>) -> FileFacts {
    let mut facts = FileFacts {
        lens: Vec::with_capacity(snapshot.len()),
        ..FileFacts::default()
    };
    for (path, value) in snapshot.iter() {
        // A retry baseline (`retry_baseline`) holds u64::MAX, not a size.
        if value.len != u64::MAX {
            facts.lens.push(value.len);
        }
        facts.conflict_named += u64::from(tine_core::model::path_is_sync_conflict(path));
        let stem_nfc = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_none_or(unicode_normalization::is_nfc);
        facts.non_nfc_named += u64::from(!stem_nfc);
    }
    facts
}

fn retry_baseline(now: &mut HashMap<PathBuf, Stamp>, path: &Path, before: Option<&Stamp>) {
    if let Some(old) = before {
        let mut retry = old.clone();
        // Never treat a failed observation as unchanged on the next scan.
        retry.modified = None;
        retry.len = u64::MAX;
        now.insert(path.to_path_buf(), retry);
    } else {
        now.remove(path);
    }
}

/// A directory's OS identity (device and inode on Unix, creation time on
/// Windows), the store's one answer: the watcher's root-replacement check
/// and the custody witness's chain both ask it. `None`: the lookup failed or
/// the path is not a directory.
pub(crate) fn directory_identity(path: &Path) -> Option<u128> {
    #[cfg(test)]
    DIRECTORY_IDENTITIES.with(|ids| ids.set(ids.get() + 1));
    #[cfg(test)]
    if IDENTITY_FAULTS.with(|faults| faults.borrow().contains(path)) {
        return None;
    }
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_dir() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(((metadata.dev() as u128) << 64) | metadata.ino() as u128)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Some(metadata.creation_time() as u128)
    }
    #[cfg(not(any(unix, windows)))]
    {
        metadata
            .created()
            .ok()?
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .map(|time| time.as_nanos())
    }
}

#[cfg(test)]
thread_local! {
    /// Identities taken on this thread (`directory_identity`), for cost
    /// tests.
    pub(crate) static DIRECTORY_IDENTITIES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
    /// Paths whose identity lookup fails on this thread.
    pub(crate) static IDENTITY_FAULTS: std::cell::RefCell<HashSet<PathBuf>> =
        std::cell::RefCell::new(HashSet::new());
}

fn record_walk_error(
    unreadable: &mut HashMap<PathBuf, String>,
    path: PathBuf,
    error: std::io::Error,
) {
    if let Some(error) =
        crate::model::unreadable_error(error, "Tine unreadable file producer=watch-listing")
    {
        unreadable.insert(path, error.to_string());
    }
}

#[cfg(test)]
#[test]
fn a_watch_listing_read_of_a_vanished_file_is_not_unreadable() {
    let mut errors = HashMap::new();
    record_walk_error(
        &mut errors,
        PathBuf::from("journals/gone.md"),
        std::io::ErrorKind::NotFound.into(),
    );
    assert!(errors.is_empty(), "{errors:?}");
}

fn collect_dir(
    root: &Path,
    dir: &Path,
    config: &tine_core::Config,
    files: &mut HashMap<PathBuf, Stamp>,
    unreadable: &mut HashMap<PathBuf, String>,
    times: &mut CollectTimes,
) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                record_walk_error(unreadable, directory, error);
                continue;
            }
        };
        for entry in TimedIter::new(entries, &mut times.listing) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    record_walk_error(unreadable, directory.clone(), error);
                    continue;
                }
            };
            let path = entry.path();
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(error) => {
                    record_walk_error(unreadable, path, error);
                    continue;
                }
            };
            if crate::model::graph_text_watch_relevant(root, &path, config) {
                if kind.is_file() {
                    let began = Instant::now();
                    // From the listing's own metadata: no per-file open.
                    let value = entry
                        .metadata()
                        .ok()
                        .and_then(|metadata| stamp_from_metadata(&metadata));
                    times.stat += began.elapsed();
                    times.files += 1;
                    #[cfg(feature = "test-faults")]
                    tine_base::cost_counters::listing_stamp();
                    if let Some(value) = value {
                        files.insert(path, value);
                    }
                }
            } else if kind.is_dir()
                && crate::model::graph_text_directory_scannable(root, &path, config)
                && !path
                    .file_name()
                    .and_then(|part| part.to_str())
                    .is_none_or(|name| name.starts_with('.'))
            {
                stack.push(path);
            }
        }
    }
}

fn collect_with_errors(
    root: &Path,
    config: &tine_core::Config,
) -> (
    HashMap<PathBuf, Stamp>,
    HashMap<PathBuf, String>,
    CollectTimes,
) {
    let mut files = HashMap::new();
    let mut unreadable = HashMap::new();
    let mut times = CollectTimes::default();
    collect_dir(root, root, config, &mut files, &mut unreadable, &mut times);
    (files, unreadable, times)
}

fn collect(root: &Path, config: &tine_core::Config) -> HashMap<PathBuf, Stamp> {
    collect_with_errors(root, config).0
}

fn collect_with_revs(root: &Path, config: &tine_core::Config) -> HashMap<PathBuf, Stamp> {
    let mut files = collect(root, config);
    for (path, value) in &mut files {
        value.rev = FileRev::from_file(path).ok();
    }
    files
}

/// Tine scratch ([`tine_files::atomic_file::is_temp_name`], the one answer): a
/// temp of any of its writers, this version's or a shipped one's. Its content
/// reaches the graph only through a rename that is reported itself (the
/// target's own event: a page is reread, `config.edn` and `custom.css` raise
/// their flags, anything else takes the full diff), so the temp is no change.
/// Only the event's own path is read: a file inside a temp-shaped folder is
/// judged by its own name. An event on such a folder itself is skipped without
/// a `stat`: every name in the set starts with a dot, and the graph inventory
/// never walks a dot-folder, so the full diff it would take finds nothing
/// (the asset watcher, which does walk dot-folders, walks this one).
fn atomic_temp(path: &Path) -> bool {
    path.file_name()
        .and_then(|part| part.to_str())
        .is_some_and(tine_files::atomic_file::is_temp_name)
}

/// The exact graph-text paths an event names, or `None` when it needs the
/// full stat diff. The event kind is a hint (storage spec §5.3): every named
/// graph-text path is reread, whether it now exists or not, so a missing path
/// is reconciled as a removal. GH #623: Tine's own atomic save produced events
/// this function refused (inotify `Access(Close(Write))` on the temp file;
/// on Windows `Create(Any)`/`Modify(Any)` on a temp file already renamed away,
/// `Remove(Any)` on the replaced page, `Modify(Any)` on its directory), so every
/// save cost a full stat diff of the graph under the writer.
/// Accepted gap: a removed DIRECTORY whose name ends in a graph-text extension
/// (Windows reports it as `Remove(Any)`) is reconciled as one missing page; its
/// children are noticed at the next full diff (focus return).
fn incremental_paths(event: &notify::Event) -> Option<Vec<PathBuf>> {
    use notify::event::{
        AccessKind, AccessMode, CreateKind, EventKind, ModifyKind, RemoveKind, RenameMode,
    };
    match event.kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write))
        | EventKind::Create(CreateKind::File | CreateKind::Any)
        | EventKind::Modify(
            ModifyKind::Data(_)
            | ModifyKind::Metadata(_)
            | ModifyKind::Any
            | ModifyKind::Name(RenameMode::From | RenameMode::To | RenameMode::Both),
        )
        | EventKind::Remove(RemoveKind::File | RemoveKind::Any) => {}
        // Opening or reading a file changes nothing.
        EventKind::Access(_) => return Some(Vec::new()),
        _ => return None,
    }
    if event.paths.is_empty() {
        return None;
    }
    let mut paths = Vec::with_capacity(event.paths.len());
    for path in &event.paths {
        // Tine's own temp file: its content reaches the graph through the
        // rename onto the page path, which is reported (and reread) itself.
        if atomic_temp(path) {
            continue;
        }
        if path.is_dir() {
            // A directory's own timestamps or attributes. Entries created,
            // removed or renamed inside it arrive as events of their own.
            if matches!(
                event.kind,
                EventKind::Modify(ModifyKind::Any | ModifyKind::Metadata(_))
            ) {
                continue;
            }
            return None;
        }
        if !crate::file_kind::is_graph_text_path(path) {
            return None;
        }
        paths.push(path.clone());
    }
    Some(paths)
}

#[derive(Default)]
struct Pending {
    paths: HashSet<PathBuf>,
    full: bool,
    /// First admitted notification of the batch now accumulating, for the
    /// latency receipt (one stamp per batch, none per path).
    first_event_at: Option<Instant>,
    /// An event named `logseq/config.edn`; the next cycle re-checks it.
    config: bool,
    /// An event named `logseq/custom.css` (see `custom_css.rs`).
    custom_css: bool,
    /// Asset-lane events (metadata-only external asset observation).
    assets: AssetPending,
    /// Test drains' sentinels arrived: the latest request they name (N3).
    #[cfg(feature = "test-faults")]
    barrier: Option<u64>,
}

/// Whether `path` is the graph's `logseq/<name>` (`config.edn` or `custom.css`),
/// compared ASCII case-insensitively: a case-folding volume reports the on-disk
/// spelling (`Logseq/Config.edn`) that the open path reaches. A false positive
/// on a case-sensitive volume costs one stamp that finds it unchanged.
fn is_logseq_file_event_path(root: &Path, path: &Path, name: &str) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    let mut parts = relative.components().map(|part| part.as_os_str().to_str());
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(Some(dir)), Some(Some(file)), None)
            if dir.eq_ignore_ascii_case("logseq") && file.eq_ignore_ascii_case(name)
    )
}

impl Pending {
    /// The callback's entry: the asset lane sees the event first, and an event
    /// wholly inside the assets directory (never graph text) skips the page
    /// lane, so an asset write no longer costs a full graph-text stat diff.
    fn add_event(
        &mut self,
        event: notify::Result<notify::Event>,
        root: &Path,
        config: &tine_core::Config,
        assets: &AssetScope,
    ) -> bool {
        if matches!(&event, Ok(event) if event_is_tool_noise(event, root)) {
            return false;
        }
        if self.assets.note(&event, assets) {
            self.first_event_at.get_or_insert_with(Instant::now);
            return true;
        }
        self.add(event, root, config)
    }

    /// Admit one notification; false when it can never change graph text
    /// (tool noise), in which case the watcher is not woken at all.
    fn add(
        &mut self,
        event: notify::Result<notify::Event>,
        root: &Path,
        config: &tine_core::Config,
    ) -> bool {
        if matches!(&event, Ok(event) if event_is_tool_noise(event, root)) {
            return false;
        }
        self.first_event_at.get_or_insert_with(Instant::now);
        let Ok(event) = event else {
            self.full = true;
            return true;
        };
        if event.need_rescan() {
            self.full |=
                event.paths.is_empty() || event.paths.iter().any(|path| path.starts_with(root));
            return true;
        }
        // config.edn is not graph text, so the page filters below would drop
        // it (master contract §2); it has its own flag and costs no scan.
        let is_config = |path: &PathBuf| is_logseq_file_event_path(root, path, "config.edn");
        let is_css = |path: &PathBuf| is_logseq_file_event_path(root, path, "custom.css");
        self.custom_css |= event.paths.iter().any(&is_css);
        if event.paths.iter().any(&is_config) {
            self.config = true;
        }
        if event
            .paths
            .iter()
            .all(|path| is_config(path) || is_css(path))
            && !event.paths.is_empty()
        {
            return true;
        }
        if let Some(paths) = incremental_paths(&event) {
            self.paths.extend(
                paths
                    .into_iter()
                    .filter(|path| crate::model::graph_text_watch_relevant(root, path, config)),
            );
        } else if event.paths.is_empty() || event.paths.iter().any(|path| path.starts_with(root)) {
            self.full = true;
        }
        true
    }

    /// Take the accumulated batch: its exact paths, whether it needs the full
    /// stat diff (unclassifiable events, or a burst above the bulk threshold),
    /// and its first-notification stamp.
    fn drain(&mut self) -> (HashSet<PathBuf>, bool, Option<Instant>) {
        let paths = std::mem::take(&mut self.paths);
        let full = std::mem::take(&mut self.full) || paths.len() > BULK_CHANGE_THRESHOLD;
        (paths, full, self.first_event_at.take())
    }
}

pub(crate) struct Core {
    graph: Arc<Graph>,
    writer: Arc<Mutex<()>>,
    load: Arc<LoadState>,
    changes: Arc<ChangeFeed>,
    journal_ids: Arc<Mutex<HashMap<Day, PageId>>>,
    config: Arc<RwLock<ConfigState>>,
    assets: AssetObserver,
    snapshot: Mutex<HashMap<PathBuf, Stamp>>,
    // Page files another index writer owns are `graph.held` (STEP3 §5, R13):
    // a reconcile forwards their changes to `forward` and leaves their index
    // and their snapshot entry to the owner, whose publication aligns the
    // entry (`note_own`). Changed only under the writer, so a reconcile
    // already running for a path finishes first.
    forward: Mutex<Option<Forward>>,
    /// Baseline paths whose stamp was racy when observed (storage spec
    /// §5.4): a full diff rereads them even when the stamp is unchanged.
    racy: Mutex<HashSet<PathBuf>>,
    /// When a launch diff left racy paths, the one follow-up full diff due
    /// about 2 s later (§5.4; `Core::launch_diff`).
    pub(crate) follow_up: Mutex<Option<Instant>>,
    config_stamp: Mutex<Option<Stamp>>,
    /// Whether the effective config was read from a `logseq/config.edn` file.
    /// While it was, a config.edn that disappears keeps that config (see
    /// `read_config`).
    config_from_file: AtomicBool,
    /// Last observed `logseq/custom.css` (`custom_css.rs`).
    custom_css_stamp: Mutex<Option<Stamp>>,
    #[cfg(test)]
    full_walk_locked_files: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    full_walk_pause: Mutex<Option<crate::store::TestPause>>,
    unreadable_dirs: Mutex<HashMap<PathBuf, String>>,
    read_refusals: Mutex<HashMap<PathBuf, ReadRefusal>>,
    closed: AtomicBool,
    #[cfg(test)]
    pub(crate) recovery_reconcile_pause: Mutex<Option<crate::store::TestPause>>,
    #[cfg(test)]
    pub(crate) recovery_warm_pause: Mutex<Option<crate::store::TestPause>>,
    #[cfg(test)]
    pub(crate) note_own_pause: Mutex<Option<crate::store::TestPause>>,
    #[cfg(test)]
    pub(crate) after_collect_pause: Mutex<Option<crate::store::TestPause>>,
    #[cfg(test)]
    before_install_pause: Mutex<Option<crate::store::TestPause>>,
    #[cfg(test)]
    force_mismatched_rev_once: AtomicBool,
    /// Event-driven batches that took the full stat diff (GH #623 tests).
    #[cfg(test)]
    pub(crate) event_full_diffs: std::sync::atomic::AtomicUsize,
    /// Files `announce_written_since_open` considered, and the duplicate
    /// checks it made for them (GJ5 S8).
    #[cfg(test)]
    pub(crate) announce_candidates: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    pub(crate) announce_dedup_probes: std::sync::atomic::AtomicUsize,
    /// Drop every OS notification: a watch that installs but never reports
    /// (a network or FUSE mount a sync service writes to).
    #[cfg(test)]
    pub(crate) deaf: AtomicBool,
    /// The tests' acknowledged drain (`test_drain.rs`, REVIEW-3b-P2b-2 N3).
    #[cfg(feature = "test-faults")]
    barrier: Arc<test_drain::Barrier>,
}

impl Core {
    /// Reconcile the paths an external writer raced an own write on. The
    /// caller holds the writer.
    pub(crate) fn reconcile_raced(&self, paths: &HashSet<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if matches!(*self.load.status.lock().unwrap(), LoadStatus::Failed(_)) {
            // After a failed load nothing publishes until a successful
            // refresh. Its full diff trusts unchanged metadata, and `note_own`
            // stamped these files with their current metadata: only `racy`
            // makes it hash them (a sync delivery that keeps an old mtime).
            let tracked = paths.iter().filter(|path| self.tracks_in_snapshot(path));
            self.racy.lock().unwrap().extend(tracked.cloned());
        } else {
            let _ = self.reconcile_locked(Some(paths), true, false, DiffTrigger::WatchEvent);
        }
        let mut snapshot = self.snapshot.lock().unwrap();
        for path in paths {
            if !self.tracks_in_snapshot(path) {
                snapshot.remove(path);
            }
        }
    }

    /// Record the live-notification state on the change feed, which tells
    /// its subscriber (see `ChangeFeed::set_watch_refusal`).
    fn set_refusal(&self, now: Option<String>, restored: bool) {
        self.changes.set_watch_refusal(now, restored);
    }

    fn path_for_id(&self, id: &FileId) -> PathBuf {
        if let Some(rel) = id.as_str().strip_prefix("assets/") {
            self.graph.assets_path().join(rel)
        } else {
            self.graph.root.join(id.as_str())
        }
    }

    fn tracks_in_snapshot(&self, path: &Path) -> bool {
        crate::file_kind::is_graph_text_path(path) && path.starts_with(&self.graph.root)
    }

    /// Hashes every unchanged snapshot entry for the baseline (one stat plus
    /// one read per file). Read and stat time are summed separately so a slow
    /// disk or a scanning antivirus shows as read time, not as parse time.
    pub(crate) fn fill_revs(&self) {
        let began = Instant::now();
        let (mut stat, mut read) = (Duration::ZERO, Duration::ZERO);
        let (mut files, mut bytes) = (0u64, 0u64);
        for (path, value) in self.snapshot.lock().unwrap().iter_mut() {
            let started = Instant::now();
            let current = stamp_metadata(path);
            stat += started.elapsed();
            if let Some(now) = current {
                if now.modified == value.modified
                    && now.len == value.len
                    && now.identity == value.identity
                    && now.changed == value.changed
                {
                    let started = Instant::now();
                    value.rev = FileRev::from_file(path).ok();
                    read += started.elapsed();
                    files += 1;
                    bytes += now.len;
                }
            }
        }
        self.graph.diag.fill_revs(FillStats {
            wall_us: micros(began.elapsed()),
            stat_us: micros(stat),
            read_us: micros(read),
            files,
            bytes,
        });
    }

    /// File lengths and name facts from the baseline: the shape statistics
    /// need no extra file reads. Numbers only; no path leaves this function.
    pub(crate) fn file_facts(&self) -> FileFacts {
        snapshot_file_facts(&self.snapshot.lock().unwrap())
    }
    fn file_id(&self, path: &Path) -> Option<FileId> {
        if let Ok(rel) = path.strip_prefix(&self.graph.assets_path()) {
            return Some(FileId::from(format!(
                "assets/{}",
                rel.to_string_lossy().replace('\\', "/")
            )));
        }
        self.graph.ensure_write_target(path).ok()?;
        let rel = path.strip_prefix(&self.graph.root).ok()?;
        Some(FileId::from(rel.to_string_lossy().replace('\\', "/")))
    }

    fn ready(&self) -> bool {
        matches!(*self.load.status.lock().unwrap(), LoadStatus::Ready)
    }

    /// How long the watcher may sleep: `idle`, or less when the racy
    /// follow-up is due sooner.
    fn follow_up_wait(&self, idle: Duration) -> Duration {
        match *self.follow_up.lock().unwrap() {
            Some(at) => at.saturating_duration_since(Instant::now()).min(idle),
            None => idle,
        }
    }

    /// Run the racy follow-up full diff once it is due (§5.4). Scenario: a
    /// file written inside the racy window at launch, then rewritten where no
    /// notification reaches the watcher (a sync service writing to a network
    /// or FUSE mount, an external-editor race within the timestamp granule).
    fn follow_up_if_due(&self) {
        if !self.ready() {
            return;
        }
        {
            let mut due = self.follow_up.lock().unwrap();
            if due.is_none_or(|at| at > Instant::now()) {
                return;
            }
            *due = None;
        }
        let _ = self.reconcile(None, true, false, DiffTrigger::RacyFollowUp);
    }

    /// One asset-lane cycle: metadata-only, publishes `Origin::External`
    /// `assets/<rel>` tuples without revisions. Writer-ordered like every
    /// publication so an own asset write and its baseline update cannot
    /// interleave with the comparison.
    fn observe_assets(&self, exact: &HashSet<PathBuf>, full: bool) {
        let waiting = Instant::now();
        let _writer = self.writer.lock().unwrap();
        let (writer_wait, held) = (waiting.elapsed(), Instant::now());
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        let files: Vec<_> = self
            .assets
            .reconcile(exact, full)
            .into_iter()
            .filter_map(|(path, kind)| Some((self.file_id(&path)?, kind, None)))
            .collect();
        if full {
            self.graph
                .diag
                .asset_walk(writer_wait, held.elapsed(), files.len());
        }
        if !files.is_empty() {
            self.changes
                .publish_watched(Origin::External, files, false, Vec::new(), || {}, None);
        }
    }

    fn read_config(&self, path: &Path) -> Result<(), LoadError> {
        let (config, problem, source) = match crate::model::read_parse_input(path) {
            Ok(value) => {
                self.config_from_file.store(true, Ordering::SeqCst);
                (
                    tine_core::config::Config::parse(&value),
                    None,
                    Some(Arc::from(value)),
                )
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // A config.edn that disappears while the graph is open keeps
                // the config read from it, as Logseq does (its watcher ignores
                // the unlink: watcher_handler.cljs `handle-changed!`). iCloud
                // offloading it to a placeholder, or a sync tool replacing it,
                // must not switch the graph to the defaults: the default
                // :file/name-format is :legacy, so namespace pages would show
                // and be written under another file name (reddit 2026-10-11).
                if self.config_from_file.load(Ordering::SeqCst) {
                    return Ok(());
                }
                (
                    tine_core::config::Config::default(),
                    crate::model::missing_config_problem(&crate::model::FileSource::Disk, path),
                    None,
                )
            }
            Err(error) => {
                let (config, problem) = crate::model::config_of_read_error(error);
                (config, problem, None)
            }
        };
        self.graph
            .reload_config(config.clone())
            .map_err(|error| LoadError::Failed {
                reason: error.to_string(),
            })?;
        let mut state = ConfigState::of(&self.graph, Arc::new(config), problem);
        state.source = source;
        *self.config.write().unwrap() = state;
        Ok(())
    }

    fn note_own(
        &self,
        files: &[(FileId, Option<FileRev>)],
        observed_before: &HashMap<FileId, Stamp>,
    ) -> HashSet<PathBuf> {
        #[cfg(test)]
        crate::store::pause_at_hook(&self.note_own_pause);
        let mut snapshot = self.snapshot.lock().unwrap();
        let mut racy = self.racy.lock().unwrap();
        let mut raced = HashSet::new();
        for (id, expected) in files {
            let path = self.path_for_id(id);
            if id.as_str().starts_with("assets/") {
                self.assets.note_own(&path);
            }
            let observed = tine_base::clock::system_now();
            let current = match observed_before.get(id) {
                // The watcher already holds exactly this observation (the
                // publication read a file the watcher had stamped, unchanged):
                // nothing is left to prove, and no open is needed (GH #623).
                Some(before)
                    if before.rev.as_ref() == expected.as_ref()
                        && snapshot.get(&path) == Some(before) =>
                {
                    Some(before.clone())
                }
                // Publication stamped this file before reading the bytes it
                // published (`expected`). Unchanged metadata since then proves
                // those bytes are still on disk as well as a re-hash would,
                // up to a same-granule write, which the racy rule below
                // rereads on the next poll; changed metadata (an external
                // editor or sync race) takes the full stamp (GH #623).
                Some(before)
                    if before.rev.as_ref() == expected.as_ref()
                        && stamp_metadata(&path).is_some_and(|now| now.same_metadata(before)) =>
                {
                    Some(before.clone())
                }
                _ => stamp(&path),
            };
            // §5.4: an own write just landed, so its stamp is usually racy:
            // a same-size external write in the same granule must not pass.
            if current
                .as_ref()
                .is_some_and(|value| value.racy_at(observed))
            {
                racy.insert(path.clone());
            } else {
                racy.remove(&path);
            }
            let tracked = self.tracks_in_snapshot(&path);
            if current.as_ref().and_then(|value| value.rev.as_ref()) != expected.as_ref() {
                // Reconciliation must compare disk with the revision just
                // published, not with the pre-operation watcher stamp.
                if let Some(rev) = expected {
                    let mut published = current
                        .clone()
                        .or_else(|| snapshot.get(&path).cloned())
                        .unwrap_or(Stamp {
                            modified: None,
                            len: 0,
                            identity: 0,
                            changed: 0,
                            rev: None,
                        });
                    published.rev = Some(rev.clone());
                    snapshot.insert(path.clone(), published);
                } else {
                    snapshot.remove(&path);
                }
                raced.insert(path);
                continue;
            }
            self.graph.note_unsettled_read(&path, None);
            if tracked {
                if let Some(value) = current.clone() {
                    snapshot.insert(path.clone(), value);
                } else {
                    snapshot.remove(&path);
                }
            } else {
                snapshot.remove(&path);
            }
            if id.as_str() == "logseq/config.edn" {
                let _ = self.read_config(&path);
                *self.config_stamp.lock().unwrap() = current;
            } else if id.as_str() == "logseq/custom.css" {
                *self.custom_css_stamp.lock().unwrap() = current;
            }
        }
        raced
    }
}

pub(crate) struct WatchHandle {
    core: Arc<Core>,
    rebuild: Mutex<()>,
    mode: Arc<Mutex<WatchMode>>,
    wake: Sender<()>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl WatchHandle {
    pub(crate) fn core_for_load(&self) -> Arc<Core> {
        Arc::clone(&self.core)
    }

    pub(crate) fn wake_for_load(&self) -> Sender<()> {
        self.wake.clone()
    }

    pub(crate) fn start(
        graph: Arc<Graph>,
        writer: Arc<Mutex<()>>,
        load: Arc<LoadState>,
        changes: Arc<ChangeFeed>,
        journal_ids: Arc<Mutex<HashMap<Day, PageId>>>,
        config: Arc<RwLock<ConfigState>>,
        watch: WatchMode,
        baseline: Baseline,
    ) -> Self {
        // The asset baseline is captured before any OS watch exists.
        let asset_scope = AssetScope::new(&graph);
        // A store opened by `Store::open` takes its graph-text baseline from
        // the load pass (`Core::install_launch_baseline`), which stamps every
        // file before reading it; nothing changes it before Ready because no
        // diff runs while loading.
        let snapshot = match baseline {
            #[cfg(test)]
            Baseline::Walk => {
                let baseline_began = Instant::now();
                let (snapshot, _, baseline_walk) =
                    collect_with_errors(&graph.root, &graph.current_config());
                graph.diag.baseline(baseline_walk, baseline_began.elapsed());
                snapshot
            }
            Baseline::FromLoad => HashMap::new(),
        };
        let config_stamp = stamp(&graph.root.join("logseq/config.edn"));
        let graph_root = graph.root.clone();
        let core = Arc::new(Core {
            graph,
            writer,
            load,
            changes,
            journal_ids,
            config,
            assets: AssetObserver::new(asset_scope),
            snapshot: Mutex::new(snapshot),
            forward: Mutex::new(None),
            racy: Mutex::new(HashSet::new()),
            follow_up: Mutex::new(None),
            config_from_file: AtomicBool::new(config_stamp.is_some()),
            config_stamp: Mutex::new(config_stamp),
            custom_css_stamp: Mutex::new(stamp(&graph_root.join("logseq/custom.css"))),
            #[cfg(test)]
            full_walk_locked_files: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            full_walk_pause: Mutex::new(None),
            unreadable_dirs: Mutex::new(HashMap::new()),
            read_refusals: Mutex::new(HashMap::new()),
            closed: AtomicBool::new(false),
            #[cfg(test)]
            recovery_reconcile_pause: Mutex::new(None),
            #[cfg(test)]
            recovery_warm_pause: Mutex::new(None),
            #[cfg(test)]
            note_own_pause: Mutex::new(None),
            #[cfg(test)]
            after_collect_pause: Mutex::new(None),
            #[cfg(test)]
            before_install_pause: Mutex::new(None),
            #[cfg(test)]
            force_mismatched_rev_once: AtomicBool::new(false),
            #[cfg(test)]
            event_full_diffs: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            announce_candidates: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            announce_dedup_probes: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            deaf: AtomicBool::new(false),
            #[cfg(feature = "test-faults")]
            barrier: Default::default(),
        });
        let mode = Arc::new(Mutex::new(watch));
        let (wake, rx) = mpsc::channel();
        let worker_core = Arc::clone(&core);
        let worker_mode = Arc::clone(&mode);
        let worker_wake = wake.clone();
        let thread = std::thread::spawn(move || run(worker_core, worker_mode, worker_wake, rx));
        Self {
            core,
            rebuild: Mutex::new(()),
            mode,
            wake,
            thread: Mutex::new(Some(thread)),
        }
    }

    pub(crate) fn set_mode(&self, mode: WatchMode) {
        *self.mode.lock().unwrap() = mode;
        let _ = self.wake.send(());
    }

    pub(crate) fn scan_refresh(&self) -> Result<(), LoadError> {
        self.scan_refresh_with(DiffTrigger::Rescan)
    }

    /// `scan_refresh` of graph text and config only (`Depth::PageStamps`):
    /// on a ready graph neither the asset walk nor the `custom.css` stamp.
    pub(crate) fn scan_refresh_pages(&self) -> Result<(), LoadError> {
        self.scan_refresh_scoped(DiffTrigger::Rescan, false)
    }

    /// `scan_refresh`, with `DiffTrigger::Bytes` hashing every file on a
    /// ready graph instead of trusting unchanged stamps. A failed load is
    /// recovered the same way either way (already a cold build).
    pub(crate) fn scan_refresh_with(&self, trigger: DiffTrigger) -> Result<(), LoadError> {
        self.scan_refresh_scoped(trigger, true)
    }

    fn scan_refresh_scoped(&self, trigger: DiffTrigger, assets: bool) -> Result<(), LoadError> {
        let mut status = self.core.load.status.lock().unwrap();
        while matches!(*status, LoadStatus::Loading) {
            status = self.core.load.ready.wait(status).unwrap();
        }
        match &*status {
            LoadStatus::Closed => return Err(LoadError::Closed),
            LoadStatus::Failed(_) => {
                drop(status);
                #[cfg(test)]
                crate::store::pause_at_hook(&self.core.recovery_warm_pause);
                if !self
                    .core
                    .graph
                    .warm_cache_cancellable(|| self.core.closed.load(Ordering::Acquire))
                {
                    if self.core.closed.load(Ordering::Acquire) {
                        return Err(LoadError::Closed);
                    }
                    return Err(LoadError::Failed {
                        reason: "graph load failed".into(),
                    });
                }
                let _writer = self.core.writer.lock().unwrap();
                let mut observed = Observations::new();
                let result = self.core.reconcile_timed(
                    None,
                    true,
                    true,
                    None,
                    DiffTrigger::Recovery,
                    None,
                    Some(&mut observed),
                );
                #[cfg(test)]
                crate::store::pause_at_hook(&self.core.recovery_reconcile_pause);
                if let Err(error) = result {
                    let mut status = self.core.load.status.lock().unwrap();
                    if matches!(*status, LoadStatus::Closed) {
                        return Err(LoadError::Closed);
                    }
                    *status = LoadStatus::Failed(format!("{error:?}"));
                    return Err(error);
                }
                // Initial-publication containment keeps retry panics off the writer.
                let publish_began = Instant::now();
                let graph = &self.core.graph;
                let load = &self.core.load;
                let published = crate::store::contain_index_publication(graph, load, || {
                    self.core.changes.publish_with(
                        Origin::External,
                        Vec::new(),
                        false,
                        Vec::new(),
                        || {
                            load.status
                                .lock()
                                .unwrap()
                                .record_ready(graph, publish_began)
                        },
                    );
                });
                if !published {
                    return Err(LoadError::Failed {
                        reason: "graph publication stopped: an index build panicked".into(),
                    });
                }
                self.core.load.ready.notify_all();
                let _ = self.wake.send(());
                // A stylesheet edited while the load was failed was never seen.
                drop(_writer);
                self.await_observations(observed)?;
                self.core.observe_custom_css();
                return Ok(());
            }
            LoadStatus::Ready => drop(status),
            LoadStatus::Loading => unreachable!(),
        }
        let result = self.reconcile_refresh(trigger);
        if result.is_ok() && assets {
            self.core.observe_custom_css();
            self.core.observe_assets(&HashSet::new(), true);
        }
        let _ = self.wake.send(());
        result
    }

    /// A refresh settles its forwarded owner reads before returning. The
    /// existing observation acknowledgements follow index delivery; waiting
    /// here, outside the writer, adds no scan or second read by the watcher.
    fn reconcile_refresh(&self, trigger: DiffTrigger) -> Result<(), LoadError> {
        let mut observed = Observations::new();
        self.core
            .reconcile_full(true, true, None, trigger, Some(&mut observed))?;
        self.await_observations(observed)
    }

    fn await_observations(&self, observations: Observations) -> Result<(), LoadError> {
        let Observations {
            done,
            observed,
            count,
        } = observations;
        drop(done);
        let deadline = Instant::now()
            + if on_observer_thread() {
                Duration::ZERO
            } else {
                OBSERVED_WAIT
            };
        for _ in 0..count {
            let failure =
                match observed.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(Ok(())) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        "page owner stopped before observation".into()
                    }
                    Ok(Err(error)) => error.to_string(),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        "page owner observation did not finish".into()
                    }
                };
            return Err(if self.core.closed.load(Ordering::Acquire) {
                LoadError::Closed
            } else {
                LoadError::Failed { reason: failure }
            });
        }
        Ok(())
    }

    pub(crate) fn note_own(&self, files: &[(FileId, Option<FileRev>)]) -> HashSet<PathBuf> {
        self.note_own_observed(files, &HashMap::new())
    }

    /// [`Self::note_own`] with stamps the publication took before reading
    /// the bytes whose revisions `files` carry.
    pub(crate) fn note_own_observed(
        &self,
        files: &[(FileId, Option<FileRev>)],
        observed_before: &HashMap<FileId, Stamp>,
    ) -> HashSet<PathBuf> {
        let raced = self.core.note_own(files, observed_before);
        let _ = self.wake.send(());
        raced
    }

    /// A held page's owner read `id` and found the bytes it already holds
    /// (A-H1): that read's pre-read `stamp` becomes the file's observation,
    /// as an unchanged publication's does, so a later read trusts it (and
    /// an own save's racy stamp settles once read outside the window).
    /// Only when the watcher's entry already carries the revision of those
    /// bytes: otherwise the entry stays and the next read asks again.
    /// Returns the paths that raced. The caller holds the writer.
    pub(crate) fn note_confirmed(&self, id: FileId, stamp: Stamp) -> HashSet<PathBuf> {
        let path = self.core.path_for_id(&id);
        let snapshot = self.core.snapshot.lock().unwrap();
        let indexed = snapshot.get(&path).and_then(|old| old.rev.clone());
        drop(snapshot);
        if indexed.is_none() || indexed != stamp.rev {
            return HashSet::new();
        }
        self.note_own_observed(&[(id.clone(), indexed)], &HashMap::from([(id, stamp)]))
    }

    /// The transaction's final bytes for this path are now the asset baseline,
    /// also when it was rolled back and published nothing (no external echo).
    pub(crate) fn settle_asset(&self, path: &Path) {
        self.core.assets.note_own(path);
    }

    /// Send held pages' changes to `forward` (STEP3 §5), naming them by
    /// the keys of `spellings`, the host's table (B1): one owner per store.
    /// The caller holds the writer.
    pub(crate) fn forward_held(
        &self,
        forward: Forward,
        spellings: std::sync::Arc<crate::model::entry_identity::Spellings>,
    ) {
        self.core.graph.attach_spellings(spellings);
        *self.core.forward.lock().unwrap() = Some(forward);
    }

    /// Whether `now` (None: no file) shows `path` unchanged since the
    /// watcher's last observation of it, which for a held page is its
    /// owner's last indexed one (`note_own`; a forward leaves a retry
    /// baseline): no file on either side, or [`reconcile::unchanged`]. One
    /// map lookup. The caller holds the writer.
    pub(crate) fn unchanged_since_observed(&self, path: &Path, now: Option<&Stamp>) -> bool {
        let snapshot = self.core.snapshot.lock().unwrap();
        match (snapshot.get(path), now) {
            (None, None) => true,
            (Some(old), Some(new)) => {
                let racy = self.core.racy.lock().unwrap().contains(path);
                reconcile::unchanged(old, new, racy, false)
            }
            _ => false,
        }
    }

    /// Make `path`'s current metadata the owner's last observation, `racy`
    /// or not: what a rewrite in the observation's time granule leaves on a
    /// platform with coarse change times (GH #863 D2 tests).
    #[cfg(test)]
    pub(crate) fn forge_unchanged_observation_for_tests(&self, path: &Path, racy: bool) {
        let metadata = fs::symlink_metadata(path).unwrap();
        let mut stamp = stamp_from_metadata(&metadata).unwrap();
        let mut snapshot = self.core.snapshot.lock().unwrap();
        stamp.rev = snapshot.get(path).and_then(|old| old.rev.clone());
        snapshot.insert(path.to_path_buf(), stamp);
        let mut set = self.core.racy.lock().unwrap();
        if racy {
            set.insert(path.to_path_buf());
        } else {
            set.remove(path);
        }
    }

    /// Ask held `key`'s owner to observe its file, as a reconcile's forward
    /// does, telling `done` once that observation settled ([`Observed`]).
    /// False when no owner is attached. The caller holds the writer.
    pub(crate) fn forward_observed(&self, key: String, done: Observed) -> bool {
        let forward = self.core.forward.lock().unwrap();
        let Some(forward) = forward.as_ref() else {
            return false;
        };
        forward(vec![key], Some(done));
        true
    }

    #[cfg(test)]
    pub(crate) fn observe_forward_for_tests(
        &self,
        observed: impl Fn(bool) + Send + Sync + 'static,
    ) {
        let mut forward = self.core.forward.lock().unwrap();
        let owner = forward.take().unwrap();
        *forward = Some(Box::new(move |keys, done| {
            observed(done.is_some());
            owner(keys, done);
        }));
    }

    /// Hand `key`'s index to its owner (STEP3 §5). The caller holds the
    /// writer, which excludes a reconcile already running for it.
    pub(crate) fn hold(&self, key: String) {
        self.core.graph.hold(key);
    }

    /// [`Self::hold`] for a page open: the index keeps the page's row when
    /// its file is unchanged ([`crate::model::Graph::hold_current`]).
    pub(crate) fn hold_current(&self, key: String) {
        self.core.graph.hold_current(key);
    }

    /// [`Self::hold`] for a claim (an operation's or a recovered draft's
    /// page): the index keeps the page's row when the bytes its owner observed
    /// are the row's ([`crate::model::Graph::hold_observed`]).
    pub(crate) fn hold_observed(&self, key: String, observed: Option<std::sync::Arc<[u8]>>) {
        self.core.graph.hold_observed(key, observed);
    }

    /// Hand `key`'s index back to the watcher, which reconciles its file
    /// against the owner's last publication at once. The caller holds the
    /// writer.
    pub(crate) fn release_hold(&self, key: &str) {
        let paths = self.core.graph.release(key);
        self.reread_released(paths);
    }

    /// Reconcile released paths at once; one with no installed row (the
    /// owner never published it, or it was withheld) is reread whatever
    /// its stamp, so its disk row returns (REVIEW-3a4 #3).
    ///
    /// A path whose installed row is the revision the watcher last observed
    /// on disk needs no reread (GH #623: a rename releases every referrer).
    /// A change observed while held was forwarded and left a retry baseline
    /// (`retry_baseline`), and an own write that raced is reconciled by its
    /// publisher before the release; a change not yet observed reaches the
    /// watcher as usual, now unheld, and a racy stamp stays in `racy` for
    /// the next full diff (§5.4).
    fn reread_released(&self, paths: Vec<PathBuf>) {
        let mut stale = HashSet::new();
        {
            let mut snapshot = self.core.snapshot.lock().unwrap();
            for path in paths {
                let installed = self.core.graph.cached_rev(&path).map(FileRev::from);
                match snapshot.get_mut(&path) {
                    Some(stamp)
                        if installed.is_some()
                            && stamp.rev == installed
                            && stamp.modified.is_some()
                            && stamp.len != u64::MAX =>
                    {
                        continue;
                    }
                    Some(stamp) if installed.is_none() => stamp.rev = None,
                    _ => {}
                }
                stale.insert(path);
            }
        }
        self.reconcile_raced(&stale);
    }

    #[cfg(test)]
    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.core.graph.held_key(path).is_some()
    }

    /// The owner stopped: every held page returns to the watcher. The
    /// caller holds the writer.
    pub(crate) fn release_holds(&self) {
        *self.core.forward.lock().unwrap() = None;
        let paths = self.core.graph.release_all();
        self.reread_released(paths);
    }

    pub(crate) fn reconcile_raced(&self, paths: &HashSet<PathBuf>) {
        self.core.reconcile_raced(paths);
    }

    /// Join the background watcher while keeping explicit refresh available.
    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn stop_background_for_test(&self) {
        self.stop();
        self.core.closed.store(false, Ordering::Release);
    }

    pub(crate) fn stop(&self) {
        if !self.core.closed.swap(true, Ordering::AcqRel) {
            let _ = self.wake.send(());
            if let Some(thread) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = thread.join();
            }
        }
    }
}

#[cfg(test)]
static REFUSED_ROOTS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Install live notifications for the graph root, or say why the OS refused
/// (inotify's per-user watch limit, a network mount, a missing root).
fn install_watch(
    core: &Arc<Core>,
    pending: &Arc<Mutex<Pending>>,
    wake: &Sender<()>,
) -> Result<notify::RecommendedWatcher, String> {
    #[cfg(test)]
    crate::store::pause_at_hook(&core.before_install_pause);
    #[cfg(test)]
    if REFUSED_ROOTS.lock().unwrap().contains(&core.graph.root) {
        return Err("watch refused by test".into());
    }
    let pending = Arc::clone(pending);
    let wake = wake.clone();
    let callback_graph = Arc::clone(&core.graph);
    let callback_assets = core.assets.scope().clone();
    #[cfg(test)]
    let barrier = Arc::clone(&core.barrier);
    let mut created = notify::recommended_watcher(move |event| {
        // notify's own event thread delivers the watcher's notifications, so
        // a cost test bills its work as the watcher's (K5), as `run` does for
        // the watcher thread. On Windows it allocates a fresh 16 KiB request
        // buffer per ReadDirectoryChangesW completion; how many completions
        // land in a measured save depends on the host's scheduling.
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::mark_watcher_thread();
        #[cfg(test)]
        barrier.pass_gate(&event);
        #[cfg(feature = "test-faults")]
        if let Some(id) = test_drain::Barrier::sentinel(&event) {
            let mut pending = pending.lock().unwrap();
            pending.barrier = pending.barrier.max(Some(id));
            let _ = wake.send(());
            return;
        }
        let admitted = pending.lock().unwrap().add_event(
            event,
            &callback_graph.root,
            &callback_graph.current_config(),
            &callback_assets,
        );
        if admitted {
            let _ = wake.send(());
        }
    })
    .map_err(|error| error.to_string())?;
    created
        .watch(&core.graph.root, notify::RecursiveMode::Recursive)
        .map_err(|error| error.to_string())?;
    Ok(created)
}

/// Watch the approved external assets root, which lies outside the graph so
/// the graph-root watch may not reach it (links are followed on inotify only).
/// A refusal is secondary: only that root is affected. It is retried every
/// cycle and covered by a stat pass of the root on the same cycle, the graph's
/// own watch stays live, and no graph-level status is raised. The failure is
/// logged once per distinct message through the diagnostic line channel
/// (a fixed line, no path: I-5; it reaches the `--debug` log).
fn watch_external_assets(
    core: &Core,
    watcher: &mut notify::RecommendedWatcher,
    root: &Path,
    last_failure: &mut Option<String>,
) -> bool {
    #[cfg(test)]
    let refused = REFUSED_ROOTS.lock().unwrap().iter().any(|dir| dir == root);
    #[cfg(not(test))]
    let refused = false;
    let result = if refused {
        Err("watch refused by test".to_owned())
    } else {
        notify::Watcher::watch(watcher, root, notify::RecursiveMode::Recursive)
            .map_err(|error| error.to_string())
    };
    match result {
        Ok(()) => {
            *last_failure = None;
            // The root was unobserved until now: catch anything it missed.
            core.observe_assets(&HashSet::new(), true);
            true
        }
        Err(message) => {
            if last_failure.as_ref() != Some(&message) {
                tine_base::diag_line::diagnostic_line(
                    "Tine could not watch the external assets folder; polling it instead",
                );
                *last_failure = Some(message);
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{OpenOptions, Store};

    #[test]
    fn refresh_reports_an_owner_that_drops_its_observation_reply() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(root.path().join("pages/A.md"), "- present\n").unwrap();
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.whole_graph_reconciled().unwrap();
        store.watch.stop_background_for_test();
        {
            let _writer = store.writer.lock().unwrap();
            store.graph.hold_unhosted("pages/A.md");
            store.publish_retired();
        }
        // The owner vanishes after accepting the forward, with no reply.
        *store.watch.core.forward.lock().unwrap() = Some(Box::new(|_, _| {}));
        let result = store.refresh(crate::Depth::PageStamps);
        store.close();
        assert!(
            matches!(result, Err(LoadError::Failed { reason }) if reason == "page owner stopped before observation")
        );
    }

    fn temp_root(tag: &str) -> PathBuf {
        let root = crate::test_support::fresh_dir(&format!("tine-{tag}-"));
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("journals")).unwrap();
        root
    }

    fn modify(paths: Vec<PathBuf>) -> notify::Event {
        notify::Event {
            kind: notify::EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Any,
            )),
            paths,
            attrs: Default::default(),
        }
    }

    /// Receive until `until` holds for a received change, or panic after 10 s.
    fn wait_for(
        subscription: &crate::store::Subscription,
        until: impl Fn(&crate::store::Change) -> bool,
    ) -> crate::store::Change {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match subscription.try_recv().unwrap() {
                Some(change) if until(&change) => return change,
                Some(_) => {}
                None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                None => panic!("the watcher never published the expected change"),
            }
        }
    }

    /// og-J2: an event wholly inside the assets directory belongs to the asset
    /// lane only. It used to fall through to "unknown path under the graph" and
    /// cost a full graph-text stat diff per asset write; a page event, a move
    /// of the assets directory itself, and an unclassifiable event still reach
    /// the page lane.
    #[test]
    fn asset_events_use_the_asset_lane_and_leave_the_page_lane_alone() {
        let root = temp_root("asset-lane");
        fs::create_dir_all(root.join("assets/sub")).unwrap();
        fs::write(root.join("assets/sub/pic.png"), b"x").unwrap();
        let graph = crate::model::Graph::open(&root);
        let scope = AssetScope::new(&graph);
        let config = tine_core::Config::default();

        let mut pending = Pending::default();
        let inside = modify(vec![root.join("assets/sub/pic.png")]);
        assert!(pending.add_event(Ok(inside), &root, &config, &scope));
        assert!(
            !pending.full && pending.paths.is_empty(),
            "asset write escalated the page lane"
        );
        let (exact, full) = pending.assets.drain();
        assert!(!full && exact.contains(&root.join("assets/sub/pic.png")));

        // A page still takes the page lane, and touches no asset queue.
        let page = root.join("pages/A.md");
        fs::write(&page, "- a\n").unwrap();
        assert!(pending.add_event(Ok(modify(vec![page.clone()])), &root, &config, &scope));
        assert!(pending.paths.contains(&page));
        let (exact, full) = pending.assets.drain();
        assert!(exact.is_empty() && !full);

        // The assets directory itself moving: both lanes rescan.
        let mut pending = Pending::default();
        let moved = notify::Event {
            kind: notify::EventKind::Modify(notify::event::ModifyKind::Name(
                notify::event::RenameMode::Both,
            )),
            paths: vec![root.join("assets"), root.join("assets-old")],
            attrs: Default::default(),
        };
        assert!(pending.add_event(Ok(moved), &root, &config, &scope));
        assert!(pending.full);
        assert!(pending.assets.drain().1);

        // Kernel overflow and notify errors force the asset scan too.
        let mut pending = Pending::default();
        assert!(pending.add_event(Err(notify::Error::generic("boom")), &root, &config, &scope));
        assert!(pending.full && pending.assets.drain().1);
        fs::remove_dir_all(root).unwrap();
    }

    /// I-21: the asset baseline precedes installation. Changes during that
    /// gap must reach the subscriber even though no OS event could exist.
    #[test]
    fn asset_changes_before_watch_installation_are_published() {
        judged_despite_os_refusals(asset_install_gap_attempt);
    }

    fn asset_install_gap_attempt() -> bool {
        let root = fs::canonicalize(temp_root("asset-install-gap")).unwrap();
        fs::create_dir_all(root.join("assets/sub")).unwrap();
        fs::write(root.join("assets/pic.png"), b"old").unwrap();
        fs::write(root.join("assets/gone.png"), b"old").unwrap();
        let (store, _, _) = Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..OpenOptions::default()
            },
        )
        .unwrap();
        store.whole_graph().unwrap();
        let subscription = store.subscribe();
        let statuses = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&statuses);
        subscription.observe_watch_status(move |status| {
            sink.lock().unwrap().push(status);
        });
        let pause: crate::store::TestPause =
            Arc::new((Mutex::new((false, false)), std::sync::Condvar::new()));
        *store.watch.core.before_install_pause.lock().unwrap() = Some(Arc::clone(&pause));
        store.watch.set_mode(WatchMode::Notify);
        let (gate, ready) = &*pause;
        let state = gate.lock().unwrap();
        let (state, timeout) = ready
            .wait_timeout_while(state, Duration::from_secs(10), |state| !state.0)
            .unwrap();
        assert!(
            !timeout.timed_out(),
            "watch installation did not reach the barrier"
        );
        drop(state);
        // Every change is made before install_watch can register the root.
        fs::write(root.join("assets/.incoming"), b"replacement").unwrap();
        fs::rename(root.join("assets/.incoming"), root.join("assets/pic.png")).unwrap();
        fs::write(root.join("assets/sub/.new.png.4242.7.tmp"), b"new").unwrap();
        fs::rename(
            root.join("assets/sub/.new.png.4242.7.tmp"),
            root.join("assets/sub/new.png"),
        )
        .unwrap();
        fs::remove_file(root.join("assets/gone.png")).unwrap();
        gate.lock().unwrap().1 = true;
        ready.notify_all();
        let change = wait_for(&subscription, |change| {
            change
                .files
                .iter()
                .any(|(id, _, _)| id.as_str().starts_with("assets/"))
        });
        let statuses = statuses.lock().unwrap().clone();
        if os_refused(&statuses) {
            // As in the other registration tests, a fallback poll cannot
            // judge this interleaving. Retry only an explicit OS refusal.
            store.close();
            fs::remove_dir_all(root).unwrap();
            return false;
        }
        assert!(
            statuses.is_empty(),
            "OS watch was refused; polling cannot judge the installation gap: {statuses:?}"
        );
        assert_eq!(change.origin, Origin::External);
        let files: Vec<_> = change
            .files
            .iter()
            .map(|(id, kind, rev)| (id.as_str(), *kind, rev.is_none()))
            .collect();
        assert_eq!(
            files,
            vec![
                ("assets/gone.png", ChangeKind::Removed, true),
                ("assets/pic.png", ChangeKind::Modified, true),
                ("assets/sub/new.png", ChangeKind::Created, true),
            ]
        );
        store.close();
        fs::remove_dir_all(root).unwrap();
        true
    }

    /// REG-LOAD-FLAKY-DRAIN-BEFORE-INSTALL (REVIEW-3b-P2b-2 N3): a drain
    /// requested while the watch is still being installed (a loaded host
    /// starts the watcher thread late) wrote its sentinel before the root was
    /// registered, so no notification of it ever came and the drain waited out
    /// its deadline: `n3_*` saw "the fresh host settles" fail under load. The
    /// installed watch adopts a sentinel already in the root, and answers it
    /// only after a full diff that began after it, so every write made before
    /// the request is reconciled first.
    #[test]
    fn a_drain_requested_before_the_watch_is_installed_is_answered() {
        judged_despite_os_refusals(drain_before_install_attempt);
    }

    fn drain_before_install_attempt() -> bool {
        let root = fs::canonicalize(temp_root("drain-before-install")).unwrap();
        fs::write(root.join("pages/a.md"), "- a\n").unwrap();
        let (store, _, _) = Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..OpenOptions::default()
            },
        )
        .unwrap();
        store.whole_graph().unwrap();
        let subscription = store.subscribe();
        let statuses = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&statuses);
        subscription.observe_watch_status(move |status| {
            sink.lock().unwrap().push(status);
        });
        let pause: crate::store::TestPause =
            Arc::new((Mutex::new((false, false)), std::sync::Condvar::new()));
        *store.watch.core.before_install_pause.lock().unwrap() = Some(Arc::clone(&pause));
        store.watch.set_mode(WatchMode::Notify);
        let (gate, ready) = &*pause;
        let state = gate.lock().unwrap();
        let (state, timeout) = ready
            .wait_timeout_while(state, Duration::from_secs(10), |state| !state.0)
            .unwrap();
        assert!(
            !timeout.timed_out(),
            "watch installation did not reach the barrier"
        );
        drop(state);
        // A write the drain must cover, made before the root is registered.
        fs::write(root.join("pages/a.md"), "- before install\n").unwrap();
        let drained = std::thread::scope(|scope| {
            let watch = &store.watch;
            let drain = scope.spawn(move || watch.drained_for_tests(Duration::from_secs(10)));
            let deadline = Instant::now() + Duration::from_secs(10);
            while !fs::read_dir(&root).unwrap().any(|entry| {
                entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".tine-watch-drain-")
            }) {
                assert!(
                    Instant::now() < deadline,
                    "the drain never wrote its sentinel"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            *store.watch.core.before_install_pause.lock().unwrap() = None;
            gate.lock().unwrap().1 = true;
            ready.notify_all();
            drain.join().unwrap()
        });
        let statuses = statuses.lock().unwrap().clone();
        if os_refused(&statuses) {
            // A refused watch polls, and a poll cycle answers every drain:
            // only a registered watch can judge the gap.
            store.close();
            fs::remove_dir_all(root).unwrap();
            return false;
        }
        assert!(
            drained,
            "N3: a drain requested before the watch was installed was never answered"
        );
        let id = PageId::from("pages/a.md");
        assert_eq!(
            store.page(&id).unwrap().doc.blocks[0].raw,
            "before install",
            "N3: the drain was answered before the write it covers was reconciled"
        );
        store.close();
        fs::remove_dir_all(root).unwrap();
        true
    }

    /// Master cd2d7562a: a repository or sync client parked inside the graph
    /// never wakes the watcher, and never escalates a full rescan; a rename
    /// out of `.git` is still seen.
    #[test]
    fn tool_noise_never_wakes_the_watcher_and_never_hides_a_page() {
        let root = temp_root("noise");
        let config = tine_core::Config::default();
        for name in TOOL_NOISE_DIRS {
            let dir = root.join(name);
            assert!(
                !crate::model::graph_text_directory_scannable(&root, &dir, &config)
                    && !crate::model::graph_text_watch_relevant(&root, &dir.join("Page.md"), &config),
                "{name} must be outside graph text on its own, or the noise filter could hide a page"
            );
            let mut pending = Pending::default();
            let admitted = pending.add(
                Ok(modify(vec![dir.join("index"), dir.join("sub/Page.md")])),
                &root,
                &config,
            );
            assert!(
                !admitted && !pending.full && pending.paths.is_empty(),
                "{name}"
            );
            assert!(pending.first_event_at.is_none());
        }
        let page = root.join("pages/A.md");
        fs::write(&page, "- a\n").unwrap();
        let mut pending = Pending::default();
        let rename = notify::Event {
            kind: notify::EventKind::Modify(notify::event::ModifyKind::Name(
                notify::event::RenameMode::Both,
            )),
            paths: vec![root.join(".git/A.md"), page.clone()],
            attrs: Default::default(),
        };
        assert!(pending.add(Ok(rename), &root, &config));
        assert!(pending.full || pending.paths.contains(&page));
        let mut overflow = Pending::default();
        assert!(overflow.add(
            Ok(modify(Vec::new()).set_flag(notify::event::Flag::Rescan)),
            &root,
            &config
        ));
        assert!(overflow.full, "a kernel queue overflow is never noise");
        fs::remove_dir_all(root).unwrap();
    }

    /// Master 1229f32fb (GH #337): a drained batch above the bulk threshold
    /// takes the full stat diff (one stat per unchanged file instead of a hash
    /// per evented path); at the threshold it stays incremental.
    #[test]
    fn a_checkout_sized_burst_escalates_to_one_full_diff() {
        let root = temp_root("burst");
        let config = tine_core::Config::default();
        for (count, escalates) in [
            (BULK_CHANGE_THRESHOLD, false),
            (BULK_CHANGE_THRESHOLD + 1, true),
        ] {
            let mut pending = Pending::default();
            for index in 0..count {
                let page = root.join(format!("pages/P{index}.md"));
                fs::write(&page, "- checked out\n").unwrap();
                assert!(pending.add(Ok(modify(vec![page])), &root, &config));
            }
            let (paths, full, first) = pending.drain();
            assert_eq!((paths.len(), full), (count, escalates));
            assert!(first.is_some());
            assert_eq!(
                pending.drain(),
                (HashSet::new(), false, None),
                "drain empties the batch"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// og-J2 (master runtime.rs watches per directory): a refused watch of the
    /// approved external assets root affects only that root. The graph's own
    /// watch stays live (page edits arrive by events, not the poll path), no
    /// graph-level refusal is raised, the root is stat-polled on the existing
    /// cycle, and the watch is retried until it is installed. In-scope
    /// scenario: inotify's per-user watch limit reached while installing the
    /// second watch, or an external volume without notifications.
    #[cfg(unix)]
    #[test]
    fn a_refused_external_assets_watch_never_demotes_the_graph_watch() {
        judged_despite_os_refusals(refused_assets_attempt);
    }

    #[cfg(unix)]
    fn refused_assets_attempt() -> bool {
        let root = std::fs::canonicalize(temp_root("refused-assets")).unwrap();
        let external = std::fs::canonicalize(temp_root("refused-assets-real")).unwrap();
        fs::write(external.join("pic.png"), b"first").unwrap();
        std::os::unix::fs::symlink(&external, root.join("assets")).unwrap();
        REFUSED_ROOTS.lock().unwrap().push(external.clone());
        let store = Store::open(
            &root,
            OpenOptions {
                approved_external_assets: Some(external.clone()),
                watch: WatchMode::Notify,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        store.whole_graph().unwrap();
        let statuses = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&statuses);
        let subscription = store.subscribe();
        subscription.observe_watch_status(move |status| sink.lock().unwrap().push(status));
        std::thread::sleep(Duration::from_millis(400));

        fs::write(root.join("pages/Live.md"), "- seen by events\n").unwrap();
        let change = wait_for(&subscription, |change| {
            change
                .files
                .iter()
                .any(|(id, _, _)| id.as_str() == "pages/Live.md")
        });
        if os_refused(&statuses.lock().unwrap()) {
            REFUSED_ROOTS
                .lock()
                .unwrap()
                .retain(|refused| refused != &external);
            store.close();
            return false;
        }
        let batch = change.watch.unwrap();
        assert!(
            !batch.poll && batch.first_event_at.is_some(),
            "page edit took the poll path"
        );

        fs::write(external.join("pic.png"), b"second, longer").unwrap();
        wait_for(&subscription, |change| {
            change.origin == crate::store::Origin::External
                && change.files.iter().any(|(id, kind, _)| {
                    id.as_str() == "assets/pic.png" && *kind == ChangeKind::Modified
                })
        });

        REFUSED_ROOTS
            .lock()
            .unwrap()
            .retain(|refused| refused != &external);
        std::thread::sleep(Duration::from_millis(3500));
        fs::write(external.join("pic.png"), b"third, longer still").unwrap();
        wait_for(&subscription, |change| {
            change
                .files
                .iter()
                .any(|(id, _, _)| id.as_str() == "assets/pic.png")
        });
        if os_refused(&statuses.lock().unwrap()) {
            store.close();
            return false;
        }
        assert!(
            statuses.lock().unwrap().is_empty(),
            "a secondary refusal raised a graph-level status: {:?}",
            statuses.lock().unwrap()
        );
        store.close();
        true
    }

    /// The OS itself refusing inotify is not the refusal these tests inject.
    /// It happens when the per-user instance limit (128 by default) is spent:
    /// every `WatchMode::Notify` store in a parallel suite, plus other test
    /// processes on the machine, holds one. Seen as "Too many open files" on
    /// the graph watch. A run that saw one cannot judge its property (the
    /// graph watch it relies on was never live), so it is rerun; a property
    /// failure, the injected refusal leaking, still fails at once.
    fn os_refused(statuses: &[Option<String>]) -> bool {
        statuses
            .iter()
            .flatten()
            .any(|message| message != "watch refused by test")
    }

    fn judged_despite_os_refusals(attempt: fn() -> bool) {
        for _ in 0..5 {
            if attempt() {
                return;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        panic!("the OS refused inotify on every attempt: the property was never judged");
    }

    /// I-9: the OS refusing live notifications degrades to polling, is
    /// reported with its reason, is retried every cycle, and the restored
    /// watch is reported too. In-scope scenario: inotify's per-user watch
    /// limit reached by a second large graph, or a network mount.
    #[test]
    fn a_refused_watch_polls_reports_and_recovers() {
        judged_despite_os_refusals(refused_watch_attempt);
    }

    fn refused_watch_attempt() -> bool {
        // The store watches the canonical root; on Windows the temp dir is an
        // 8.3 short path, so the refusal hook must be keyed by the canonical one.
        let root = crate::Store::canonical_root(&temp_root("refused")).unwrap();
        REFUSED_ROOTS.lock().unwrap().push(root.clone());
        let store = Store::open(
            &root,
            OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Notify,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        store.whole_graph().unwrap();
        let statuses = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&statuses);
        let subscription = store.subscribe();
        subscription.observe_watch_status(move |status| sink.lock().unwrap().push(status));
        let deadline = Instant::now() + Duration::from_secs(10);
        while statuses.lock().unwrap().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            *statuses.lock().unwrap(),
            vec![Some("watch refused by test".to_owned())]
        );
        fs::write(root.join("pages/Polled.md"), "- seen by polling\n").unwrap();
        let change = wait_for(&subscription, |change| {
            change
                .files
                .iter()
                .any(|(id, _, _)| id.as_str() == "pages/Polled.md")
        });
        assert!(change
            .watch
            .is_some_and(|batch| batch.poll && batch.full_diff));
        std::thread::sleep(Duration::from_millis(3500));
        assert_eq!(
            statuses.lock().unwrap().len(),
            1,
            "a retry failing the same way stays quiet"
        );
        REFUSED_ROOTS
            .lock()
            .unwrap()
            .retain(|refused| refused != &root);
        let deadline = Instant::now() + Duration::from_secs(10);
        while statuses.lock().unwrap().len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        if os_refused(&statuses.lock().unwrap()) {
            store.close();
            return false;
        }
        assert_eq!(statuses.lock().unwrap()[1], None, "restored");
        std::thread::sleep(Duration::from_millis(150));
        fs::write(root.join("pages/Live.md"), "- seen live\n").unwrap();
        let change = wait_for(&subscription, |change| {
            change
                .files
                .iter()
                .any(|(id, _, _)| id.as_str() == "pages/Live.md")
        });
        if os_refused(&statuses.lock().unwrap()) {
            store.close();
            return false;
        }
        let batch = change.watch.unwrap();
        assert!(!batch.poll && batch.first_event_at.is_some());
        store.close();
        drop(store);
        fs::remove_dir_all(root).unwrap();
        true
    }

    /// GH #623 (Windows diagnostics, 12,920 files): a full diff opened every
    /// file just to stamp it (1.2-1.5 s per focus return). The walk already
    /// holds each entry's metadata from the directory listing, so an
    /// unchanged graph takes no per-path stamp at all, and the stamps it
    /// takes are the same ones the per-path producer would.
    #[test]
    fn a_full_diff_stamps_from_the_listing_and_opens_no_unchanged_file() {
        let root = temp_root("listing-stamps");
        fs::create_dir_all(root.join("pages/ns")).unwrap();
        for n in 0..40 {
            fs::write(root.join(format!("pages/P{n}.md")), format!("- page {n}\n")).unwrap();
        }
        fs::write(root.join("pages/ns/Deep.md"), "- deep\n").unwrap();
        let config = tine_core::Config::default();
        STAMPS_BY_PATH.with(|count| count.set(0));
        let files = collect(&root, &config);
        assert_eq!(files.len(), 41);
        assert_eq!(
            STAMPS_BY_PATH.with(|count| count.get()),
            0,
            "a full diff stamped files by path instead of from the directory listing"
        );
        for (path, value) in &files {
            let by_path = stamp_metadata(path).unwrap();
            assert_eq!(
                *value, by_path,
                "listing stamp differs from the per-path stamp for {path:?}"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn watcher_inventory_and_incremental_path_share_hidden_policy() {
        let root = crate::test_support::fresh_dir("tine-hidden-watch-");
        fs::create_dir_all(root.join("archive/private")).unwrap();
        fs::create_dir_all(root.join("archive/public")).unwrap();
        let hidden = root.join("archive/private/Secret.md");
        let visible = root.join("archive/public/Visible.md");
        fs::write(&hidden, "- hidden\n").unwrap();
        fs::write(&visible, "- visible\n").unwrap();
        let config = tine_core::Config::parse(r#"{:hidden ["archive/private"]}"#);
        let files = collect(&root, &config);
        assert!(!files.contains_key(&hidden));
        assert!(files.contains_key(&visible));
        let event = notify::Event {
            kind: notify::EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Any,
            )),
            paths: vec![hidden.clone(), visible.clone()],
            attrs: Default::default(),
        };
        let mut pending = Pending::default();
        pending.add(Ok(event), &root, &config);
        assert!(!pending.paths.contains(&hidden));
        assert!(pending.paths.contains(&visible));
        fs::remove_dir_all(root).unwrap();
    }

    /// Model check of c897398d8: the temp rule is for files. A page inside a
    /// folder named like a temp is not taken for scratch by its own name; the
    /// exact route and the full inventory give it the same answer (the
    /// graph's dot-folder policy, as for any hidden folder), and a page beside
    /// it is reported.
    #[test]
    fn a_page_inside_a_temp_shaped_folder_gets_one_answer() {
        let root = crate::test_support::fresh_dir("tine-temp-folder-watch-");
        let folder = root.join("pages/.A.md.4242.21.capture.tmp");
        fs::create_dir_all(&folder).unwrap();
        let inside = folder.join("B.md");
        let beside = root.join("pages/C.md");
        fs::write(&inside, "- inside\n").unwrap();
        fs::write(&beside, "- beside\n").unwrap();
        let config = tine_core::Config::default();
        let files = collect(&root, &config);
        let event = notify::Event {
            kind: notify::EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Any,
            )),
            paths: vec![inside.clone(), beside.clone()],
            attrs: Default::default(),
        };
        assert_eq!(
            incremental_paths(&event),
            Some(vec![inside.clone(), beside.clone()]),
            "the folder's name does not make its page scratch"
        );
        let mut pending = Pending::default();
        pending.add(Ok(event), &root, &config);
        assert_eq!(
            pending.paths.contains(&inside),
            files.contains_key(&inside),
            "exact route and inventory disagree"
        );
        assert!(pending.paths.contains(&beside));
        assert!(files.contains_key(&beside));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn windows_any_events_on_exact_text_files_stay_incremental() {
        use notify::event::{CreateKind, EventKind, ModifyKind, RemoveKind};

        let root = crate::test_support::fresh_dir("tine-win-any-");
        let pages = root.join("pages");
        fs::create_dir_all(&pages).unwrap();
        let text = pages.join("TINE版本更新提示词.md");
        let directory = pages.join("folder.md");
        fs::write(&text, "- text\n").unwrap();
        fs::create_dir(&directory).unwrap();
        for kind in [
            EventKind::Create(CreateKind::Any),
            EventKind::Modify(ModifyKind::Any),
        ] {
            let event = notify::Event {
                kind,
                paths: vec![text.clone()],
                attrs: Default::default(),
            };
            assert_eq!(incremental_paths(&event), Some(vec![text.clone()]));
            let mut pending = Pending::default();
            pending.add(Ok(event), &root, &tine_core::Config::default());
            assert_eq!(pending.paths, HashSet::from([text.clone()]));
            assert!(!pending.full);
        }
        // A directory's own timestamps (Windows reports the parent of every
        // written file) need no rescan; a non-text file still does.
        let event = notify::Event {
            kind: EventKind::Modify(ModifyKind::Any),
            paths: vec![directory.clone()],
            attrs: Default::default(),
        };
        assert_eq!(incremental_paths(&event), Some(Vec::new()));
        let event = notify::Event {
            kind: EventKind::Modify(ModifyKind::Any),
            paths: vec![pages.join("image.png")],
            attrs: Default::default(),
        };
        assert_eq!(incremental_paths(&event), None);
        // A directory appearing still needs the full diff.
        let event = notify::Event {
            kind: EventKind::Create(CreateKind::Any),
            paths: vec![directory],
            attrs: Default::default(),
        };
        assert_eq!(incremental_paths(&event), None);
        // Windows reports every removal as `Remove(Any)`; a text path is
        // reread and found missing.
        let removed = notify::Event {
            kind: EventKind::Remove(RemoveKind::Any),
            paths: vec![text.clone()],
            attrs: Default::default(),
        };
        assert_eq!(incremental_paths(&removed), Some(vec![text]));
        fs::remove_dir_all(root).unwrap();
    }

    /// GH #623: the events Tine's own atomic save produces (temp write, then
    /// rename onto the page) name exactly the page; none forces the full stat
    /// diff. Sequences per notify 6.1.1's inotify and ReadDirectoryChangesW
    /// backends; the temp file is gone by the time the callback runs.
    #[test]
    fn an_own_atomic_save_event_sequence_stays_incremental() {
        use notify::event::{
            AccessKind, AccessMode, CreateKind, DataChange, EventKind, ModifyKind, RemoveKind,
            RenameMode,
        };
        let root = temp_root("own-save-events");
        let pages = root.join("pages");
        fs::create_dir_all(&pages).unwrap();
        let page = pages.join("Page.md");
        fs::write(&page, "- saved\n").unwrap();
        let temp = pages.join(".Page.md.4242.7.tmp");
        let ev = |kind, paths: Vec<PathBuf>| notify::Event {
            kind,
            paths,
            attrs: Default::default(),
        };
        let linux = vec![
            ev(EventKind::Create(CreateKind::File), vec![temp.clone()]),
            ev(
                EventKind::Modify(ModifyKind::Data(DataChange::Any)),
                vec![temp.clone()],
            ),
            ev(
                EventKind::Access(AccessKind::Close(AccessMode::Write)),
                vec![temp.clone()],
            ),
            ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::From)),
                vec![temp.clone()],
            ),
            ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::To)),
                vec![page.clone()],
            ),
            ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
                vec![temp.clone(), page.clone()],
            ),
        ];
        let windows = vec![
            ev(EventKind::Create(CreateKind::Any), vec![temp.clone()]),
            ev(EventKind::Modify(ModifyKind::Any), vec![temp.clone()]),
            ev(EventKind::Modify(ModifyKind::Any), vec![pages.clone()]),
            ev(EventKind::Remove(RemoveKind::Any), vec![page.clone()]),
            ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::From)),
                vec![temp.clone()],
            ),
            ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::To)),
                vec![page.clone()],
            ),
            ev(EventKind::Modify(ModifyKind::Any), vec![page.clone()]),
        ];
        for (platform, events) in [("linux", linux), ("windows", windows)] {
            let mut pending = Pending::default();
            for event in events {
                pending.add(Ok(event), &root, &tine_core::Config::default());
            }
            let (paths, full, _) = pending.drain();
            assert!(!full, "{platform}: an own save forced the full stat diff");
            assert_eq!(paths, HashSet::from([page.clone()]), "{platform}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// GJ5 S8: a launch right after a bulk write (a fresh clone, unzip,
    /// restore or sync batch) announces every file written since open with
    /// one duplicate check each, not one per file already announced (the
    /// former scan was quadratic: 13,000 such files cost 1.5 s).
    #[test]
    fn announcing_files_written_since_open_is_linear() {
        let root = temp_root("announce-linear");
        fs::create_dir_all(root.join("pages")).unwrap();
        const FILES: usize = 400;
        for i in 0..FILES {
            fs::write(root.join(format!("pages/P{i}.md")), format!("- page {i}\n")).unwrap();
        }
        let store = Store::open(&root, OpenOptions::default()).unwrap().0;
        store.whole_graph().unwrap();
        let core = store.watch.core_for_load();
        let candidates = core.announce_candidates.load(Ordering::Relaxed);
        let probes = core.announce_dedup_probes.load(Ordering::Relaxed);
        // The files were written just before open, inside the racy window.
        assert!(candidates >= FILES / 2, "only {candidates} files announced");
        assert!(
            probes <= candidates,
            "{probes} duplicate checks for {candidates} announced files"
        );
        store.close();
        fs::remove_dir_all(root).unwrap();
    }

    /// GH #623, at the real watcher: a page save through the store is followed
    /// by no full stat diff of the graph.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn a_page_save_never_triggers_a_full_stat_diff() {
        let root = temp_root("own-save-no-full-diff");
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::write(root.join("pages/A.md"), "- old\n").unwrap();
        let store = Store::open(
            &root,
            OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Notify,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        store.whole_graph().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let core = store.watch.core_for_load();
        let before = core.event_full_diffs.load(Ordering::Relaxed);
        let id = crate::PageId::from("pages/A.md");
        for round in 0..3 {
            let read = store.page(&id).unwrap();
            let mut doc = read.doc;
            doc.blocks[0].raw = format!("edit {round}");
            host_writer
                .save(
                    crate::EditKind::ReplacePage,
                    &id,
                    crate::SaveBase::Existing(read.rev),
                    &doc,
                )
                .unwrap();
            std::thread::sleep(Duration::from_millis(600));
        }
        assert_eq!(
            core.event_full_diffs.load(Ordering::Relaxed) - before,
            0,
            "a save was followed by a full stat diff"
        );
        // A real external edit is still seen.
        fs::write(root.join("pages/A.md"), "- external\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !store.page(&id).unwrap().doc.blocks[0]
            .raw
            .contains("external")
        {
            assert!(Instant::now() < deadline, "external edit never observed");
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(host_writer);
        store.close();
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    /// No page takes the copy path (`atomic_copy_new` / `atomic_copy_file_new`),
    /// so its temps never cost the page lane a full stat diff: a streamed
    /// page create is refused before any write, and the watcher sees nothing.
    /// Pages are written only by the page host, through `PreparedWrite`.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn a_streamed_page_create_is_refused_before_any_write() {
        let root = temp_root("streamed-create-refused");
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::write(root.join("pages/A.md"), "- a\n").unwrap();
        let source = root.join("source.bin");
        fs::write(&source, "- streamed\n").unwrap();
        let store = Store::open(
            &root,
            OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Notify,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        store.whole_graph().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let core = store.watch.core_for_load();
        let before = core.event_full_diffs.load(Ordering::Relaxed);
        let id = store.file_id(crate::Area::Pages, "S.md").unwrap();
        let mut tx = store.transaction(Some(crate::EditKind::ReplacePage));
        tx.create(
            &id,
            crate::Content::Stream {
                source: fs::File::open(&source).unwrap(),
                max_bytes: 1024,
            },
        );
        let outcome = tx.commit();
        assert!(
            matches!(
                &outcome,
                crate::TxOutcome::NotCommitted {
                    why: crate::Why::Refused(crate::Refusal::InvalidTarget(_)),
                    ..
                }
            ),
            "{outcome:?}"
        );
        let names: Vec<_> = fs::read_dir(root.join("pages"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["A.md"]);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(core.event_full_diffs.load(Ordering::Relaxed) - before, 0);
        store.close();
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    /// The graph watcher's exact-event route, through `incremental_paths`: a
    /// name in the one scratch set (every current and shipped tag, of a page
    /// or any other name, the fixed forms and a temp of one) is no change; a
    /// user's file that only looks alike, or another program's `.tmp`, is an
    /// ordinary file and takes the full diff (reviews of 6fb074e9f and
    /// 5582895519).
    #[test]
    fn atomic_temp_recognises_every_tine_temp_beside_graph_text() {
        use notify::event::{CreateKind, EventKind};
        let pages = Path::new("/g/pages");
        let route = |name: &str| {
            incremental_paths(&notify::Event {
                kind: EventKind::Create(CreateKind::File),
                paths: vec![pages.join(name)],
                attrs: Default::default(),
            })
        };
        let mut tine = tine_files::atomic_file::tine_temp_names("A.md");
        tine.extend(tine_files::atomic_file::tine_temp_names("x.png"));
        tine.extend(tine_files::atomic_file::tine_temp_names("config.edn"));
        for name in &tine {
            assert!(atomic_temp(&pages.join(name)), "{name}");
            assert_eq!(route(name), Some(Vec::new()), "{name}");
        }
        let mut user: Vec<&str> = tine_files::atomic_file::TEMP_LOOK_ALIKES.to_vec();
        user.extend([
            "A.md.tmp",
            ".A.md.tmp",
            ".A.md.1.2.backup.tmp",
            ".A.md.1.2new.tmp",
        ]);
        for name in user {
            assert!(!atomic_temp(&pages.join(name)), "{name}");
            assert_eq!(route(name), None, "{name}");
        }
    }

    #[test]
    fn failed_reread_keeps_old_view_and_retries_unchanged_file() {
        let root = crate::test_support::fresh_dir("tine-watch-reread-");
        fs::create_dir_all(root.join("pages")).unwrap();
        let path = root.join("pages/A.md");
        fs::write(&path, "- old\n").unwrap();
        let store = Store::open(
            &root,
            OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Poll,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        store.whole_graph().unwrap();
        let writer = store.writer.lock().unwrap();
        let core = store.watch.core_for_load();
        fs::write(&path, "- new content\n").unwrap();
        // A persistent failure is announced only after the existing racy
        // observation window. Fresh delivery failures are covered separately.
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
        store
            .graph
            .fail_sync_read_once
            .store(true, Ordering::Release);
        core.reconcile_locked(None, true, true, DiffTrigger::Test)
            .unwrap();
        assert!(store
            .whole_graph()
            .unwrap()
            .corpus(None, false)
            .pages
            .iter()
            .any(|page| { page.name == "A" && page.document.roots[0].raw().contains("old") }));
        assert!(store
            .graph
            .unreadable_pages()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/A.md"));
        core.reconcile_locked(None, true, true, DiffTrigger::Test)
            .unwrap();
        assert!(store
            .whole_graph()
            .unwrap()
            .corpus(None, false)
            .pages
            .iter()
            .any(|page| {
                page.name == "A" && page.document.roots[0].raw().contains("new content")
            }));
        assert!(!store
            .graph
            .unreadable_pages()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/A.md"));
        let subscription = store.subscribe();
        fs::write(&path, "- changed again\n").unwrap();
        core.force_mismatched_rev_once
            .store(true, Ordering::Release);
        core.reconcile_locked(None, true, true, DiffTrigger::Test)
            .unwrap();
        assert!(subscription.try_recv().unwrap().is_none());
        assert!(store
            .whole_graph()
            .unwrap()
            .corpus(None, false)
            .pages
            .iter()
            .any(|page| {
                page.name == "A" && page.document.roots[0].raw().contains("new content")
            }));
        core.reconcile_locked(None, true, true, DiffTrigger::Test)
            .unwrap();
        let change = subscription
            .try_recv()
            .unwrap()
            .expect("retried page publication");
        assert_eq!(
            change
                .pages()
                .map(|(id, _, kind, name)| (id.as_str(), kind, name))
                .collect::<Vec<_>>(),
            vec![("pages/A.md", tine_core::model::PageKind::Page, "A")]
        );
        assert!(store
            .whole_graph()
            .unwrap()
            .corpus(None, false)
            .pages
            .iter()
            .any(|page| {
                page.name == "A" && page.document.roots[0].raw().contains("changed again")
            }));
        drop(writer);
        store.close();
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    /// GH #623 / REVIEW-3a4 #3: a release skips the reread of a path whose
    /// installed row is the watcher's last observation, but a change the
    /// watcher observed (and forwarded) while the page was held is not
    /// that: the release installs the disk bytes. Writer held throughout,
    /// so no poll can observe the file after the release instead.
    #[test]
    fn a_release_rereads_a_change_observed_while_held() {
        let root = temp_root("release-forwarded");
        let path = root.join("pages/a.md");
        fs::write(&path, "- a\n").unwrap();
        let (store, _, _) = Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..OpenOptions::default()
            },
        )
        .unwrap();
        store.whole_graph().unwrap();
        store.hold_page(&crate::PageId::from("pages/a.md")).unwrap();
        let path = store.graph.root.join("pages/a.md");
        {
            let _writer = store.writer.lock().unwrap();
            fs::write(&path, "- changed while held\n").unwrap();
            store.watch.reconcile_raced(&HashSet::from([path.clone()]));
            assert_eq!(
                store.graph.cached_rev(&path),
                Some(crate::model::content_rev("- a\n")),
                "while held, the owner's row stays installed"
            );
            store.watch.release_hold("pages/a.md");
            assert_eq!(
                store.graph.cached_rev(&path),
                Some(crate::model::content_rev("- changed while held\n")),
                "the release kept the owner's row over a change it forwarded"
            );
        }
        store.close();
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    /// A path whose last observation failed keeps a retry baseline with
    /// `len == u64::MAX`. The diagnostics dump summed it as a file size: two
    /// such paths overflowed (a panic in debug builds, a wrapped `fileBytes`
    /// in release ones). Seen as a flaky GH #811 sync-client test.
    #[test]
    fn diagnostics_skip_retry_baselines_in_file_sizes() {
        let root = fs::canonicalize(temp_root("retry-diag")).unwrap();
        fs::write(root.join("pages/a.md"), "- a\n").unwrap();
        fs::write(root.join("pages/b.md"), "- bb\n").unwrap();
        fs::write(root.join("pages/c.md"), "- ccc\n").unwrap();
        let (store, _, _) = Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..OpenOptions::default()
            },
        )
        .unwrap();
        store.whole_graph().unwrap();
        // A copy: the live Poll watcher would rescan a retry baseline back
        // to its real stamp before a loaded machine reached the assertion.
        let mut snapshot = store.watch.core.snapshot.lock().unwrap().clone();
        assert!(snapshot.len() >= 3, "the scan saw the pages");
        for name in ["pages/a.md", "pages/b.md"] {
            let path = root.join(name);
            let before = snapshot.get(&path).cloned();
            assert!(before.is_some(), "{name} is in the snapshot");
            retry_baseline(&mut snapshot, &path, before.as_ref());
        }
        let mut lens = snapshot_file_facts(&snapshot).lens;
        let bytes = crate::model::shape_stats::quantiles(&mut lens);
        assert_eq!(bytes["max"].as_u64(), Some(6), "{bytes}");
        assert_eq!(bytes["sum"].as_u64(), Some(6), "{bytes}");
        store.close();
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }
}
