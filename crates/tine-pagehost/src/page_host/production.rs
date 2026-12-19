//! The production phase adapter over the audited publication primitives: the
//! running host's I/O (`PageHost`).
//!
//! The two physical censuses retain observed bytes and successful metadata
//! witnesses, not logical drafts. Only drafts::scan selects logical records.
//! Reconstruct this adapter after a process crash to enumerate actual survivors.
use super::driver::BindingIo;
use super::io::{
    DraftStatus, ErrorKind, HostIo, IoFailure, IoResult, MoveResult, PagePublished, Phase,
    SourceWitness, Witness, WitnessStep,
};
use super::Text;
#[path = "production_guard.rs"]
mod guard;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tine_files::atomic_file::{PreparedWrite, Published};
use tine_files::directory_durability::{self as durability, DirectoryWitness};
use tine_files::storage_diag::{StorageCounters, UncertainProof};
use tine_store::host_seam::{
    directory_identity, read_parse_open_file, DayProposal, Spellings, Stamp,
};
use tine_store::{BoundDirectory, FileRev, Store};

pub(super) type Observed = std::sync::mpsc::Sender<io::Result<()>>;

pub(super) fn observation_failed(
    os_error: Option<i32>,
    operation: Option<&'static str>,
) -> io::Error {
    os_error.map_or_else(
        || io::Error::other(operation.unwrap_or("page read failed")),
        io::Error::from_raw_os_error,
    )
}

pub(super) struct ProductionIo {
    pub(super) store: std::sync::Weak<Store>,
    creation_rules: BTreeMap<String, guard::Creation>,
    pub(super) day_proposals: BTreeMap<String, DayProposal>,
    pub(super) bound: BoundDirectory,
    drafts: PathBuf,
    page_temps: BTreeMap<String, PreparedWrite>,
    draft_temps: BTreeMap<String, PreparedWrite>,
    draft_payloads: BTreeMap<String, Vec<u8>>,
    readable: BTreeMap<String, Vec<u8>>,
    durable: BTreeMap<String, Vec<u8>>,
    /// Names renamed or unlinked since the last directory sync: the only
    /// entries a sync can move into the durable census (D-10).
    unsynced: std::collections::BTreeSet<String>,
    changes: Vec<(String, Option<Vec<u8>>)>,
    paths: BTreeMap<String, PathBuf>,
    /// `BindingIo::take_stamp`'s stamps, per page key until taken.
    stamps: BTreeMap<String, Stamp>,
    /// Publication metadata survives watcher stamp handoff until page_finish:
    /// the publication read's handle stamps before and after its bytes
    /// (GH #811). None means that read could not establish an identity.
    publications: BTreeMap<String, Option<(Stamp, Stamp)>>,
    /// `HostIo::durable_page`: each page's file as this host's last own
    /// publication left it once its directory sync succeeded (its post-read
    /// stamp), kept past the save while the host needs it: only receivers of
    /// unresolved pairs keep theirs (`HostIo::release_durable`). Lost at a
    /// restart.
    durable_pages: BTreeMap<String, Stamp>,
    /// Each page key's current graph-relative spelling (STEP3 §2): a key
    /// resolved through a case alias at registration, or moved by the alias
    /// spelling move (Q4). The one table (B1); the store's held index reads
    /// it while this host runs.
    spellings: std::sync::Arc<Spellings>,
    quarantines: BTreeMap<String, (PathBuf, u8)>,
    directories: BTreeMap<PathBuf, durability::DirectoryCreation>,
    pub(super) launch_warnings: Vec<(PathBuf, io::ErrorKind)>,
    /// The graph's storage counters (the host's, set at launch): which
    /// publication proof an Uncertain page save could not make (GH #811).
    pub(super) storage_diag: std::sync::Arc<StorageCounters>,
    /// Draft I/O is down (plan v3 §4, B-Q1): every draft effect fails
    /// without touching the filesystem until a re-probe succeeds.
    down: Option<Down>,
    /// Unreadable vehicles launch could not quarantine: left in place, and
    /// every later effect on one but Retry's quarantine fails untouched (§4).
    untouchable: std::collections::BTreeSet<String>,
    /// The trash directory's ancestors' states (`chain_ids`) as of the last
    /// `trash_sync` that synced every ancestor durably in this incarnation.
    /// While they are unchanged the ancestors' entries are durable, so a later
    /// deletion syncs only the trash directory itself (Martin 2026-10-11
    /// "redundant post-move ancestor syncs", 2026-10-21 GH3 step 2). Any entry
    /// change in an ancestor (a recreated directory) syncs the chain again;
    /// launch's best-effort syncs are not witnesses (REVIEW-2b F2).
    trash_chains: BTreeMap<PathBuf, Vec<ChainId>>,
    /// Whether custody markers are written to disk. Not on Windows
    /// (D-20261021-GQ3): after a crash a marker only makes launch redo the
    /// deletion's trash sync, and directory syncs do no I/O there, so it
    /// protected nothing; it cost a flush, a write-through move and an unlink
    /// per deletion. Unit tests keep markers on every platform (the marker
    /// tests and native conformance read them); `production_tests` turns them
    /// off explicitly.
    pub(super) marker_files: bool,
    /// Markers named but not written (`marker_files` off): their retirement
    /// has nothing to unlink.
    pub(super) unwritten: std::collections::BTreeSet<String>,
    #[cfg(any(test, feature = "test-faults"))]
    pub faults: BTreeMap<super::io::Phase, std::collections::VecDeque<io::ErrorKind>>,
    /// Slow every call of the phase by this much: a long operation that
    /// keeps making progress.
    #[cfg(test)]
    pub delays: BTreeMap<super::io::Phase, std::time::Duration>,
    /// Graph directories whose every sync fails with this error until
    /// removed (launch, page and source-witness syncs alike).
    #[cfg(test)]
    pub(super) sync_faults: BTreeMap<PathBuf, io::ErrorKind>,
    /// Per page, errors its next reads (`read_page`) fail with, in order.
    #[cfg(test)]
    pub(super) read_faults: BTreeMap<String, std::collections::VecDeque<io::ErrorKind>>,
    /// Abort the process just before the phase's call number `n` (0-based).
    #[cfg(any(test, feature = "test-faults"))]
    abort: Option<(super::io::Phase, usize)>,
}

impl ProductionIo {
    /// The pages whose durability witness this adapter keeps (PC-9).
    #[cfg(test)]
    pub(super) fn witnessed(&self) -> Vec<&str> {
        self.durable_pages.keys().map(String::as_str).collect()
    }

    /// `trash` is the existing typed transaction-trash directory chosen by the
    /// store (pages/journals/conflicts). Step 3 supplies that classification.
    /// Graph/page keys and graph ID are already resolved by the store boundary.
    /// Never fails (B-Q1): a drafts directory that cannot be created or
    /// listed leaves draft I/O down, the census unknown (M1).
    #[cfg(test)]
    pub(super) fn attach(graph: &Path, app_data: &Path, graph_id: &str, _trash: &Path) -> Self {
        let bound = tine_store::test_host_probes::bound_graph(graph);
        Self::attach_bound(bound, app_data, graph_id, true)
    }

    pub(super) fn attach_bound(
        bound: BoundDirectory,
        app_data: &Path,
        graph_id: &str,
        owned: bool,
    ) -> Self {
        let drafts = app_data.join("drafts-v2").join(graph_id);
        let listing = list(&drafts, owned);
        let mut io = Self {
            store: Default::default(),
            creation_rules: BTreeMap::new(),
            day_proposals: BTreeMap::new(),
            bound,
            drafts,
            page_temps: BTreeMap::new(),
            draft_temps: BTreeMap::new(),
            draft_payloads: BTreeMap::new(),
            durable: BTreeMap::new(),
            readable: BTreeMap::new(),
            unsynced: Default::default(),
            changes: vec![],
            paths: BTreeMap::new(),
            stamps: BTreeMap::new(),
            publications: BTreeMap::new(),
            durable_pages: BTreeMap::new(),
            spellings: Default::default(),
            quarantines: BTreeMap::new(),
            directories: BTreeMap::new(),
            launch_warnings: vec![],
            storage_diag: Default::default(),
            down: None,
            untouchable: Default::default(),
            trash_chains: BTreeMap::new(),
            marker_files: cfg!(test) || !cfg!(windows),
            #[cfg(test)]
            sync_faults: BTreeMap::new(),
            #[cfg(test)]
            read_faults: BTreeMap::new(),
            unwritten: Default::default(),
            #[cfg(any(test, feature = "test-faults"))]
            faults: ATTACH_FAULTS.with(|faults| faults.take()),
            #[cfg(test)]
            delays: BTreeMap::new(),
            #[cfg(any(test, feature = "test-faults"))]
            abort: ATTACH_ABORT.with(|abort| abort.take()),
        };
        match listing {
            // A listed vehicle is readable, not yet durable: a process crash
            // can leave a rename without its directory sync. Launch's sync
            // makes the census durable before anything retires (M2).
            Ok(found) => {
                for (name, (path, bytes)) in found {
                    io.paths.insert(name.clone(), path);
                    io.readable.insert(name.clone(), bytes);
                    io.unsynced.insert(name);
                }
            }
            Err(error) => io.down = Some(Down::Unlisted(error.to_string())),
        }
        if !owned {
            io.down = Some(Down::Unowned);
        }
        io
    }

    /// Every draft effect starts here (§4): none runs while draft I/O is
    /// down, or on a vehicle launch could not quarantine.
    fn draft_effect(&mut self, phase: Phase, name: Option<&str>) -> IoResult<()> {
        if self.down.is_some() || name.is_some_and(|name| self.untouchable.contains(name)) {
            return Err(IoFailure {
                kind: ErrorKind::Io,
                completed: false,
                operation: None,
                os_error: None,
            });
        }
        self.before(phase)
    }

    fn trash_target(&self, payload: &str) -> IoResult<PathBuf> {
        tine_store::host_seam::host_trash_path(self.bound.root(), payload).ok_or_else(|| {
            failure(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid trash payload",
            ))
        })
    }

    fn before(&mut self, phase: super::io::Phase) -> IoResult<()> {
        #[cfg(any(test, feature = "test-faults"))]
        if let Some((at, n)) = &mut self.abort {
            if *at == phase {
                if *n == 0 {
                    std::process::abort();
                }
                *n -= 1;
            }
        }
        #[cfg(any(test, feature = "test-faults"))]
        if let Some(kind) = self
            .faults
            .get_mut(&phase)
            .and_then(|queue| queue.pop_front())
        {
            return Err(failure(io::Error::new(kind, "injected phase failure")));
        }
        #[cfg(test)]
        if let Some(delay) = self.delays.get(&phase) {
            std::thread::sleep(*delay);
        }
        let _ = phase;
        Ok(())
    }

    fn graph_sync(&mut self, phase: super::io::Phase, dir: &Path) -> IoResult<Witness> {
        self.before(phase)?;
        self.check_path(dir)?;
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::fsync();
        self.sync_graph_directory(dir)
            .map(witness)
            .map_err(sync_failure)
    }

    /// A graph directory's sync (`sync_directory_witness`), or its planted
    /// test fault (`sync_faults`), classified as the real one is.
    fn sync_graph_directory(&self, dir: &Path) -> io::Result<DirectoryWitness> {
        #[cfg(test)]
        DIR_SYNCS.with(|syncs| syncs.set(syncs.get() + 1));
        #[cfg(test)]
        if let Some(kind) = self.sync_faults.get(dir) {
            let error = io::Error::new(*kind, "injected directory sync failure");
            return if durability::dir_sync_is_unsupported(&error) {
                Ok(DirectoryWitness::Unsupported)
            } else {
                Err(error)
            };
        }
        durability::sync_directory_witness(dir)
    }

    /// Sync each of `dirs` once (root first: a `BTreeSet` orders a parent
    /// before its children), with its evidence (`chain_evidence`). Each sync
    /// counts as a host fsync (`cost_counters`).
    fn sync_chain(
        &self,
        dirs: std::collections::BTreeSet<PathBuf>,
    ) -> BTreeMap<PathBuf, ChainSync> {
        (dirs.into_iter())
            .map(|dir| {
                let evidence = self.chain_evidence(&dir, true);
                (dir, evidence)
            })
            .collect()
    }

    /// One witness-chain directory's evidence, the only place it is
    /// computed: a directory that fails the containment check is not synced
    /// (`None` result); otherwise its identity, then its sync. `count`: the
    /// sync counts as a host fsync (`cost_counters`; the launch pass, which
    /// the counters never included, passes false).
    fn chain_evidence(&self, dir: &Path, count: bool) -> ChainSync {
        if self.check_path(dir).is_err() {
            return (None, None);
        }
        let id = directory_identity(dir);
        #[cfg(feature = "test-faults")]
        if count {
            tine_base::cost_counters::fsync();
        }
        let _ = count;
        (Some(self.sync_graph_directory(dir)), id)
    }

    /// The source witness's end (`HostIo::source_witnessed`), after its
    /// file steps (`read`: the stamp after the reread) and its chain's syncs
    /// (`synced`, with `now`: each directory's identity after them): every
    /// directory of the file's chain synced (`Unsupported` gives the weak
    /// witness), still the same directory, and the path still names the
    /// same unchanged file. One `storage_diag` record per failure.
    fn witness_end(
        &self,
        path: &Path,
        read: Result<Stamp, WitnessStep>,
        synced: &BTreeMap<PathBuf, ChainSync>,
        now: &mut BTreeMap<PathBuf, Option<u128>>,
    ) -> SourceWitness {
        let result = read.and_then(|read| {
            let mut weak = cfg!(windows);
            for dir in chain(self.bound.root(), path.parent().unwrap()) {
                match synced.get(dir) {
                    Some((Some(Ok(DirectoryWitness::Durable)), _)) => {}
                    Some((Some(Ok(DirectoryWitness::Unsupported)), _)) => weak = true,
                    Some((Some(Err(_)), _)) => return Err(WitnessStep::DirectorySync),
                    Some((None, _)) | None => return Err(WitnessStep::Containment),
                }
                // An identity is evidence only when both lookups answered
                // and agree: a failed lookup or a non-directory fails.
                let id = synced[dir].1;
                let after = *now
                    .entry(dir.to_path_buf())
                    .or_insert_with(|| directory_identity(dir));
                if id.is_none() || id != after {
                    return Err(WitnessStep::Replaced);
                }
            }
            #[cfg(test)]
            witness_hook(WitnessStep::Replaced);
            let same = Stamp::of_path(path).is_some_and(|now| read.same_metadata(&now));
            if !same {
                return Err(WitnessStep::Replaced);
            }
            Ok(if weak {
                SourceWitness::Weak
            } else {
                SourceWitness::Durable
            })
        });
        result.unwrap_or_else(|step| {
            self.storage_diag.source_witness_failed(step.index());
            SourceWitness::Failed(step)
        })
    }

    /// A source witness's file steps, after its containment check.
    fn witness_start(&self, path: &Path, bytes: &Text) -> Result<Stamp, WitnessStep> {
        self.check_path(path)
            .map_err(|_| WitnessStep::Containment)?;
        witness_file(path, bytes.as_deref().ok_or(WitnessStep::Changed)?)
    }

    /// The page's file, through its key's current spelling.
    /// Record `page`'s latest pre-read stamp; none drops an older one.
    fn stamp(&mut self, page: &str, stamp: Option<Stamp>) {
        match stamp {
            Some(stamp) => self.stamps.insert(page.into(), stamp),
            None => self.stamps.remove(page),
        };
    }

    fn page_path(&self, key: &str) -> PathBuf {
        self.bound.root().join(self.spellings.spelling(key))
    }

    fn draft_path(&self, name: &str) -> PathBuf {
        self.paths
            .get(name)
            .cloned()
            .unwrap_or_else(|| self.drafts.join(name))
    }

    /// The custody directory, created with the strict app-data recipe.
    fn custody(&self) -> io::Result<PathBuf> {
        let dir = self.drafts.join(CUSTODY);
        durability::create_dir_all_with_sync(&dir, |dir| {
            #[cfg(feature = "test-faults")]
            tine_base::cost_counters::fsync();
            durability::sync_private_directory(dir)
        })?;
        Ok(dir)
    }

    fn graph_directory(&mut self, path: &Path) -> IoResult<()> {
        let dir = self.check_target(path)?;
        if !self.directories.contains_key(path) {
            let creation =
                durability::DirectoryCreation::new(&dir, dir.bound()).map_err(failure)?;
            self.directories.insert(dir.into_path(), creation);
        }
        let creation = self.directories.get_mut(path).unwrap();
        let result = creation.finish(self.bound.binding(), |dir| {
            // Each created directory's parent sync counts (I-25).
            #[cfg(feature = "test-faults")]
            tine_base::cost_counters::fsync();
            durability::sync_directory_entry(dir)
        });
        // Retain both recorded parent debt and missing-component obligations,
        // including after a re-plan fails before its first mkdir. These survive
        // Discard/Close and retries until paid or the graph adapter closes;
        // no directory handle is held.
        if result.is_ok() || !creation.has_sync_debt() {
            self.directories.remove(path);
        }
        result.map_err(failure)
    }
}

/// A4 custody markers: only this device's unfinished deletions (D-10).
const CUSTODY: &str = "trash-custody";
const QUARANTINE: &str = "unreadable";

fn is_skeleton_dir(entry: &fs::DirEntry) -> io::Result<bool> {
    let name = entry.file_name();
    Ok((name == QUARANTINE || name == CUSTODY) && entry.file_type()?.is_dir())
}

/// Whether a `drafts-v2/<graph-id>` namespace directory holds no live state:
/// missing, or a non-symlink directory containing only empty `unreadable`/
/// `trash-custody` skeleton subdirectories. Any `.tmp`, draft, quarantined
/// file, custody marker, unknown entry, or nested subdir is non-empty.
pub fn drafts_dir_empty(dir: &Path) -> io::Result<bool> {
    let meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e),
    };
    if !meta.is_dir() || meta.is_symlink() {
        return Ok(false);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !is_skeleton_dir(&entry)? || fs::read_dir(entry.path())?.next().transpose()?.is_some() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Why draft I/O is down (plan v3 §4).
enum Down {
    /// The drafts directory could not be created or listed: the census is
    /// unknown, so launch recovers nothing and reads no vehicle (M1).
    Unlisted(String),
    /// Launch could not sync the recovered census (M2).
    Unsynced,
    /// The host does not own the namespace (its owner claim failed or is
    /// unsupported): the census is read and recovered, nothing is written,
    /// and no re-probe brings draft I/O up.
    Unowned,
}

/// Create the drafts directory with the strict app-data recipe and read
/// every vehicle in it, by name. An error is never an empty listing.
/// `owned`: the host owns the namespace (`DraftOwnership`). An unowned
/// host only reads it: it creates and syncs nothing, and a missing
/// directory lists empty.
fn list(drafts: &Path, owned: bool) -> io::Result<BTreeMap<String, (PathBuf, Vec<u8>)>> {
    let found = BTreeMap::new();
    if !owned {
        return listed(drafts, found).or_else(|error| match error.kind() {
            io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            _ => Err(error),
        });
    }
    // The custody directory is not created here: a malformed one must not
    // stop the graph from opening (REVIEW-2b-r2 V1). The listing creates it.
    durability::create_dir_all_with_sync(drafts, durability::sync_private_directory)?;
    // Also cover a directory chain left readable by an interrupted earlier
    // creation attempt: the chain Tine creates, up to and including the
    // app-data directory (`drafts` is `<app_data>/drafts-v2/<graph id>`).
    // Directories above app data belong to the OS and are not ours to sync;
    // Android's `/data/user/0` is traversable but unreadable, so opening it
    // failed with EACCES and switched crash recovery off (GH #685).
    let app_data = drafts.parent().and_then(Path::parent);
    for dir in drafts.ancestors().filter(|dir| !dir.as_os_str().is_empty()) {
        durability::sync_private_directory(dir)?;
        if Some(dir) == app_data {
            break;
        }
    }
    listed(drafts, found)
}

/// The vehicles in `drafts` (custody, quarantine and temp entries skipped).
fn listed(
    drafts: &Path,
    mut found: BTreeMap<String, (PathBuf, Vec<u8>)>,
) -> io::Result<BTreeMap<String, (PathBuf, Vec<u8>)>> {
    for entry in fs::read_dir(drafts)? {
        let entry = entry?;
        if is_skeleton_dir(&entry)? || entry.file_name().to_string_lossy().ends_with(".tmp") {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .unwrap_or_else(|_| format!("invalid-name-{}", uuid::Uuid::new_v4().simple()));
        // An unreadable file goes through the same preserving quarantine
        // path as a checksum/format failure. Enumeration errors propagate.
        let bytes = fs::read(entry.path()).unwrap_or_default();
        found.insert(name, (entry.path(), bytes));
    }
    Ok(found)
}

/// `dir` and each of its ancestors up to and including the graph root.
fn chain<'a>(graph: &'a Path, dir: &'a Path) -> impl Iterator<Item = &'a Path> {
    dir.ancestors()
        .take_while(move |dir| dir.starts_with(graph))
}

/// An ancestor's state: device, inode, modification and status-change times.
/// Adding, removing or renaming an entry in a directory moves both times, so
/// while every ancestor's state is unchanged, each ancestor's entry for the
/// next directory down is the one its last sync made durable. An inode number
/// alone is not enough (a recreated directory can reuse it), nor is mtime
/// (`rsync -a`, `cp -a`, `tar x` set it back); setting it back moves ctime,
/// which no tool can set. Only mtime must be settled: a later entry change
/// moves it off its settled value, and ctime need only catch the restore
/// (missed only if it lands in the same kernel clock tick, a few ms, as the
/// directory's previous change).
type ChainId = (u64, u64, i64, i64, i64, i64);

/// How recent a modification time may be and still witness anything: a change
/// within the same timestamp tick after the sync would not move it (the
/// "racy" timestamp rule git uses for its index).
const SETTLED: std::time::Duration = std::time::Duration::from_secs(2);

/// The states of the trash directory's ancestors (`chain` minus the trash
/// directory itself, whose own sync always runs). `None` when one cannot be
/// read, is too recent to trust, or the platform has no inode identity; then
/// every ancestor is synced (as on Windows, where a directory sync is a no-op).
fn chain_ids(graph: &Path, dir: &Path) -> Option<Vec<ChainId>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let now = tine_base::clock::system_now();
        chain(graph, dir)
            .skip(1)
            .map(|dir| {
                let meta = fs::metadata(dir).ok()?;
                let settled = now.duration_since(meta.modified().ok()?).ok()? >= SETTLED;
                settled.then(|| {
                    let times = (
                        meta.mtime(),
                        meta.mtime_nsec(),
                        meta.ctime(),
                        meta.ctime_nsec(),
                    );
                    (meta.dev(), meta.ino(), times.0, times.1, times.2, times.3)
                })
            })
            .collect()
    }
    #[cfg(not(unix))]
    {
        let _ = (graph, dir);
        None
    }
}

/// Unlink; an already absent file is the requested state.
fn remove_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn witness(value: DirectoryWitness) -> Witness {
    match value {
        DirectoryWitness::Durable => Witness::Durable,
        DirectoryWitness::Unsupported => Witness::Unsupported,
    }
}

/// An I/O failure. A collision is only the trash move's own target-exists
/// (`trash_move`, K6): any other `AlreadyExists`, such as a file where a
/// directory is created, is a failure the failure bound counts.
fn failure(error: io::Error) -> IoFailure {
    let step = if error
        .get_ref()
        .is_some_and(|cause| cause.is::<tine_files::root_binding::GraphRootMoved>())
    {
        Some(("GraphRootMoved", None))
    } else {
        tine_files::directory_durability::failure_step(&error)
    };
    IoFailure {
        kind: ErrorKind::Io,
        completed: false,
        operation: step.map(|(operation, _)| operation),
        os_error: step.map_or(error.raw_os_error(), |(_, os_error)| os_error),
    }
}

/// Read `path` with the metadata of the read's own handle taken before the
/// bytes, and their revision (GH #623; `transaction/publication.rs`). The
/// store's bounded reader: a page over the I-22 parse cap is a read failure,
/// never an allocation of its whole length (audit L6-02).
fn read_observed(path: &Path) -> io::Result<(Vec<u8>, Option<Stamp>)> {
    read_open(&mut fs::File::open(path)?)
}

fn read_open(input: &mut fs::File) -> io::Result<(Vec<u8>, Option<Stamp>)> {
    let (bytes, metadata) = read_parse_open_file(input)?;
    let stamp = Stamp::from_metadata(&metadata);
    let rev = FileRev::from_bytes(&bytes);
    Ok((bytes, stamp.map(|stamp| stamp.with_rev(Some(rev)))))
}

/// The publication read: [`read_observed`]'s pre-read stamp, for the
/// watcher, and the same handle's stamp after the bytes, for the post-sync
/// check (GH #811). Reading can itself move a file's times: on Android
/// shared storage with FUSE passthrough the read copies the backing file's
/// mtime and ctime into the inode, so only the post-read stamp still
/// describes the file the path holds (storage contract, M3-1).
fn read_published(path: &Path) -> io::Result<Option<(Stamp, Stamp)>> {
    let mut input = fs::File::open(path)?;
    let (_, before) = read_open(&mut input)?;
    let after = Stamp::from_metadata(&input.metadata()?);
    Ok(before.zip(after))
}

/// A source witness's file steps (`HostIo::source_witnessed`), on one
/// handle: read and `fstat`, flush, reread and `fstat`. The bytes must be
/// `bytes` both times and the two stamps equal (an in-place overwrite
/// between them is detected; one in the same clock tick that restores the
/// size is the accepted limit L1). Windows opens the handle for writing,
/// which its flush needs. The reads compare bytes and stamps only: they
/// use the bounded reader and compute no revision. Returns the stamp after
/// the reread.
fn witness_file(path: &Path, bytes: &[u8]) -> Result<Stamp, WitnessStep> {
    use std::io::Seek;
    #[cfg(windows)]
    let file = fs::OpenOptions::new().read(true).write(true).open(path);
    #[cfg(not(windows))]
    let file = fs::File::open(path);
    let mut file = file.map_err(|_| WitnessStep::Open)?;
    #[cfg(test)]
    WITNESS_READS.with(|reads| reads.set(reads.get() + 1));
    let (first, _) = read_parse_open_file(&mut file).map_err(|_| WitnessStep::Read)?;
    let read = (file.metadata().ok())
        .and_then(|meta| Stamp::from_metadata(&meta))
        .ok_or(WitnessStep::Read)?;
    if first != bytes {
        return Err(WitnessStep::Changed);
    }
    #[cfg(test)]
    witness_hook(WitnessStep::FileSync);
    tine_files::atomic_file::sync_file_handle(&file).map_err(|_| WitnessStep::FileSync)?;
    file.rewind().map_err(|_| WitnessStep::Reread)?;
    #[cfg(test)]
    WITNESS_READS.with(|reads| reads.set(reads.get() + 1));
    let (second, _) = read_parse_open_file(&mut file).map_err(|_| WitnessStep::Reread)?;
    let reread = (file.metadata().ok())
        .and_then(|meta| Stamp::from_metadata(&meta))
        .ok_or(WitnessStep::Reread)?;
    if second != bytes || !read.same_metadata(&reread) {
        return Err(WitnessStep::Changed);
    }
    Ok(reread)
}

#[cfg(test)]
thread_local! {
    /// The source witness's file reads (two per witnessed file), for cost
    /// tests.
    pub(super) static WITNESS_READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Graph directory syncs asked for (`sync_graph_directory`), for cost
    /// tests.
    pub(super) static DIR_SYNCS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Run once just before the witness's step (another program acting
    /// between two of its steps).
    pub(super) static WITNESS_HOOK: std::cell::RefCell<Option<WitnessHook>> =
        const { std::cell::RefCell::new(None) };
}

/// Another program's act, and the witness step it runs just before.
#[cfg(test)]
pub(super) type WitnessHook = (WitnessStep, Box<dyn FnOnce()>);

#[cfg(test)]
fn witness_hook(step: WitnessStep) {
    let hook = WITNESS_HOOK.with(|hook| {
        let mut hook = hook.borrow_mut();
        if hook.as_ref().is_some_and(|(at, _)| *at == step) {
            hook.take()
        } else {
            None
        }
    });
    if let Some((_, run)) = hook {
        run();
    }
}

/// One directory's sync in a witness chain: its result and its identity
/// when synced (`watch::directory_identity`). `None` result: the directory
/// failed the containment check.
type ChainSync = (Option<io::Result<DirectoryWitness>>, Option<u128>);

/// A synced temporary file for `path`. The host's writes and syncs are
/// counted where the transaction's are (`cost_counters`, I-25, Q-P2b-2), by
/// the shared recipe itself.
fn temp(path: &Path, bytes: &[u8]) -> io::Result<PreparedWrite> {
    PreparedWrite::prepare(
        path,
        tine_files::atomic_file::Source::Bytes(bytes),
        tine_files::atomic_file::Mode::Default,
        tine_files::atomic_file::TempTag::Replace,
    )
}

fn sync_failure(error: io::Error) -> IoFailure {
    let completed = durability::is_directory_sync_failure(&error);
    IoFailure {
        completed,
        ..failure(error)
    }
}

impl ProductionIo {
    /// The key moved to `spelling` (a case alias or the alias spelling
    /// move), if any.
    pub(super) fn respelled(&self, spelling: &str) -> Option<String> {
        self.spellings.respelled(spelling)
    }

    /// The spelling table, shared with the store's held index (B1).
    pub(super) fn spellings(&self) -> &std::sync::Arc<Spellings> {
        &self.spellings
    }
}

impl super::Host<ProductionIo> {
    /// The registered key whose current spelling is `spelling` (§2), by
    /// lookup (A-R5, D-10): a key moved to that spelling, or the key
    /// spelled as itself.
    pub(super) fn key_spelled(&self, spelling: &str) -> Option<String> {
        if let Some(key) = self.fs.respelled(spelling) {
            return Some(key);
        }
        (self.keys.contains(spelling) && self.fs.spelling(spelling) == spelling)
            .then(|| spelling.into())
    }

    /// The key for a new entry spelled `spelling` (REVIEW-3a4 #1): the key
    /// spelled there, else the spelling itself unless a live key of that
    /// name now spells another entry (a respelled key), in which case a
    /// fresh key no path can equal. Keys are opaque; each entry keeps its
    /// own buffer, lock and custody.
    pub(super) fn key_for(&self, spelling: &str) -> String {
        if let Some(key) = self.key_spelled(spelling) {
            return key;
        }
        if !self.keys.contains(spelling) {
            return spelling.into();
        }
        (1..)
            .map(|n| fresh_key(spelling, n))
            .find(|key| !self.keys.contains(key))
            .expect("an unused key")
    }

    /// The registered keys whose spelling's leaf folds to `fold`, with their
    /// spellings: [`crate::model::Graph::identify`]'s candidates (B1).
    pub(super) fn candidates(&self, fold: &str) -> Vec<(String, String)> {
        let keys = &self.keys;
        self.fs.spellings.candidates(fold, |key| keys.contains(key))
    }
}

/// The `n`th fresh key for `spelling`: NUL never occurs in a path, so the
/// key equals no spelling and no other entry's key.
fn fresh_key(spelling: &str, n: u64) -> String {
    format!("{spelling}\u{0}{n}")
}

/// The spelling a recovered key was created for: a fresh key's base.
pub(super) fn key_base(key: &str) -> &str {
    key.split('\u{0}').next().unwrap_or(key)
}

// `HostIo::spelling` calls on this thread (A-R5's counting test).
#[cfg(test)]
thread_local! {
    pub(super) static SPELLING_LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// The plants the next `attach` on this thread starts with (`super::faults`).
/// The error a planted fault fails with: the adapter's own I/O error kind.
#[cfg(feature = "test-faults")]
pub type FaultKind = io::ErrorKind;
#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// Faults: a binding's launch then fails as the filesystem would (R2's
    /// launch tests), and a host's later phases likewise (Q-P2b-2).
    pub(super) static ATTACH_FAULTS: std::cell::RefCell<
        BTreeMap<super::io::Phase, std::collections::VecDeque<io::ErrorKind>>,
    > = const { std::cell::RefCell::new(BTreeMap::new()) };
    /// A process abort before a phase's numbered call (Q-P2b-2).
    pub(super) static ATTACH_ABORT: std::cell::Cell<Option<(super::io::Phase, usize)>> =
        const { std::cell::Cell::new(None) };
}

impl BindingIo for ProductionIo {
    fn take_stamp(&mut self, page: &str) -> Option<Stamp> {
        self.stamps.remove(page)
    }
}

impl HostIo for ProductionIo {
    fn spelling(&self, key: &str) -> String {
        #[cfg(test)]
        SPELLING_LOOKUPS.with(|n| n.set(n.get() + 1));
        self.spellings.spelling(key)
    }

    fn spell(&mut self, key: &str, spelling: &str) {
        self.spellings.spell(key, spelling);
    }

    fn folded_keys(&self, key: &str) -> Vec<String> {
        let spelling = self.spellings.spelling(key);
        let Some(leaf) = Path::new(&spelling).file_name() else {
            return Vec::new();
        };
        self.spellings
            .candidates(&tine_names::fold_file_name(&leaf.to_string_lossy()), |_| {
                true
            })
            .into_iter()
            .map(|(key, _)| key)
            .collect()
    }

    fn launch_displaced(&mut self, recovered: &[(&str, &super::drafts::Record)]) {
        // A save a crash interrupted after its temp took its displaced name
        // left that entry: each one the store's open listing saw (every
        // folder the graph walk lists) is taken by `keep_displaced`'s rule,
        // with no listing of its own. The recovered record of the page it
        // names holds that save's base and bytes: a displaced file holding
        // either is the save's own. One that cannot be moved stays for the
        // next launch.
        let Some(store) = self.store.upgrade() else {
            return;
        };
        let known = |page: &Path| {
            (recovered.iter())
                .filter(|(key, _)| self.page_path(key) == page)
                .flat_map(|(_, record)| {
                    let base = match &record.base {
                        super::Base::Known(base) => base.as_ref(),
                        super::Base::Unknown => None,
                    };
                    [base, record.bytes.as_ref()]
                        .into_iter()
                        .flatten()
                        .map(std::sync::Arc::as_ref)
                })
                .collect::<Vec<_>>()
        };
        store.host_seam().sweep_launch_displaced(&known);
    }

    fn graph_launch(
        &mut self,
        pages: &std::collections::BTreeSet<String>,
        sources: &[(String, Text)],
    ) -> Vec<SourceWitness> {
        // Every existing ancestor up to the graph root: an interrupted nested
        // page-directory creation leaves entries no later leaf sync covers.
        // The same holds for the trash chain: a crash between a deletion's
        // mkdirs and their parent syncs loses the retained obligation, and the
        // next deletion's creation sees the entries and owes nothing
        // (REVIEW-2b-r2 R1). A trash directory that does not exist is skipped.
        // The decided sources' witnesses share this pass: their file steps
        // first, one handle at a time, then each directory synced once, then
        // their final checks; the directory syncs stay the launch's own. Only
        // the directories of those sources' chains keep evidence (identity and
        // result): with no decided source the pass is the plain one above.
        let reads: Vec<_> = (sources.iter())
            .map(|(page, bytes)| {
                let path = self.page_path(page);
                let read = self.witness_start(&path, bytes);
                (path, read)
            })
            .collect();
        let root = self.bound.root();
        let mut directories = std::collections::BTreeSet::from([root.to_path_buf()]);
        for page in pages {
            let path = self.page_path(page);
            if self.check_path(&path).is_err() {
                continue;
            }
            directories.extend(chain(root, path.parent().unwrap()).map(Path::to_path_buf));
        }
        for probe in [".recycle/_", "_"] {
            let trash_dir = tine_store::host_seam::host_trash_path(root, probe).unwrap();
            let trash_dir = trash_dir.parent().unwrap();
            directories.extend(
                chain(root, trash_dir)
                    .filter(|d| d.try_exists().unwrap_or(true))
                    .map(Path::to_path_buf),
            );
        }
        let mut witnessed = std::collections::BTreeSet::new();
        for (path, _) in reads.iter().filter(|(_, read)| read.is_ok()) {
            if self.check_path(path).is_ok() {
                witnessed.extend(chain(root, path.parent().unwrap()).map(Path::to_path_buf));
            }
        }
        directories.extend(witnessed.iter().cloned());
        self.launch_warnings.clear();
        let mut synced: BTreeMap<PathBuf, ChainSync> = BTreeMap::new();
        for directory in directories {
            if witnessed.contains(&directory) {
                let evidence = self.chain_evidence(&directory, false);
                if let (Some(Err(error)), _) = &evidence {
                    self.launch_warnings.push((directory.clone(), error.kind()));
                }
                synced.insert(directory, evidence);
                continue;
            }
            if self.check_path(&directory).is_err() {
                continue;
            }
            if let Err(error) = self.sync_graph_directory(&directory) {
                self.launch_warnings.push((directory, error.kind()));
            }
        }
        let mut now = BTreeMap::new();
        (reads.into_iter())
            .map(|(path, read)| self.witness_end(&path, read, &synced, &mut now))
            .collect()
    }

    fn page_finish(&mut self, page: &str) {
        self.page_temps.remove(page);
        self.publications.remove(page);
    }

    fn read_page(&mut self, page: &str) -> IoResult<Text> {
        self.before(super::io::Phase::Read)?;
        #[cfg(test)]
        if let Some(kind) = (self.read_faults.get_mut(page)).and_then(|queue| queue.pop_front()) {
            return Err(failure(io::Error::new(kind, "injected page read failure")));
        }
        self.check_path(&self.page_path(page))?;
        match read_observed(&self.page_path(page)) {
            Ok((bytes, stamp)) => {
                self.stamp(page, stamp);
                Ok(Some(bytes.into()))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failure(error)),
        }
    }

    fn page_temp(&mut self, page: &str, bytes: &Text) -> IoResult<()> {
        self.before(super::io::Phase::PageTemp)?;
        self.creation_input(page, bytes);
        let target = self.page_path(page);
        self.graph_directory(target.parent().unwrap())?;
        let target = self.check_target(&target)?;
        let bytes = bytes.as_deref().ok_or(IoFailure {
            kind: ErrorKind::Io,
            completed: false,
            operation: None,
            os_error: None,
        })?;
        if let Some(store) = self.store.upgrade() {
            store.host_seam().note_page(
                &tine_names::PageId::from(self.spellings.spelling(page)),
                Some(bytes),
            );
        }
        let prepared = temp(&target, bytes).map_err(failure)?;
        self.page_temps.insert(page.into(), prepared);
        Ok(())
    }

    fn page_publish(&mut self, page: &str, expected: Option<&[u8]>) -> IoResult<PagePublished> {
        self.before(super::io::Phase::PageRename)?;
        let path = self.page_path(page);
        let mut prepared = self.page_temps.remove(page).ok_or(IoFailure {
            kind: ErrorKind::Io,
            completed: false,
            operation: None,
            os_error: None,
        })?;
        // The containment check, immediately before the rename.
        let mut refused = None;
        let published = prepared.publish_if(expected, || {
            if let Err(error) = self.check_target(&path) {
                refused = Some(error);
                return Err(io::Error::other("page path failed its check"));
            }
            self.durable_pages.remove(page);
            Ok(())
        });
        match published.map_err(|error| refused.unwrap_or_else(|| failure(error)))? {
            // `Kept`: the page holds the save; the version it displaced is a
            // conflict copy beside it.
            Published::Done | Published::Kept { .. } => {}
            Published::Changed { .. } => {
                self.page_temps.insert(page.into(), prepared);
                return Ok(PagePublished::Changed);
            }
        }
        // The publication read (GH #623): the bytes now at the path with
        // their handle's stamp, instead of the watcher's open and hash. A
        // failed read leaves the watcher its own stamp.
        let stamps = self
            .check_path(&path)
            .ok()
            .and_then(|_| read_published(&path).ok())
            .flatten();
        self.stamp(page, stamps.as_ref().map(|(before, _)| before.clone()));
        self.publications.insert(page.into(), stamps);
        Ok(PagePublished::Done)
    }

    fn page_sync(&mut self, page: &str) -> IoResult<Witness> {
        let path = self.page_path(page);
        // Sync acts on the parent, not the page. graph_sync checks that
        // directory and the root witness once at the actual sync boundary.
        let result = self
            .graph_sync(super::io::Phase::PageSync, path.parent().unwrap())
            .map_err(|error| (error, UncertainProof::DirectorySync))
            .and_then(|witness| {
                if let Some(published) = self.publications.get(page) {
                    // One metadata call, no payload read/hash. Parent loss or
                    // replacement after rename must take the Uncertain path,
                    // including a platform's tolerated/no-op directory sync.
                    // The path must still hold the file the publication read
                    // read, unchanged since that read ended: its post-read
                    // stamp (GH #811), on the handle whose pre-read stamp has
                    // the same identity.
                    let current = Stamp::of_path(&path);
                    // The toast names the failed check (GH #811: it named
                    // no step, as this failure has no OS error).
                    let changed = |expected: &Stamp, actual: &Stamp| {
                        (
                            "publication check: changed before directory sync",
                            UncertainProof::PublicationChanged(expected.change_to(actual)),
                        )
                    };
                    let (operation, proof) = match (published, &current) {
                        (None, _) => (
                            "publication check: no stamp after rename",
                            UncertainProof::PublicationUnread,
                        ),
                        (Some(_), None) => (
                            "publication check: no file after directory sync",
                            UncertainProof::PublicationMissing,
                        ),
                        (Some((before, after)), _) if !before.same_identity(after) => {
                            changed(before, after)
                        }
                        (Some((_, after)), Some(actual)) if !after.same_metadata(actual) => {
                            changed(after, actual)
                        }
                        _ => return Ok(witness),
                    };
                    return Err((
                        IoFailure {
                            kind: ErrorKind::Io,
                            completed: true,
                            operation: Some(operation),
                            os_error: None,
                        },
                        proof,
                    ));
                }
                Ok(witness)
            });
        match result {
            Ok(witness) => {
                self.creation_rules.remove(page);
                self.day_proposals.remove(page);
                if let Some(Some((_, after))) = self.publications.get(page) {
                    self.durable_pages.insert(page.into(), after.clone());
                }
                Ok(witness)
            }
            Err((error, proof)) => {
                self.storage_diag.uncertain_proof(proof);
                Err(error)
            }
        }
    }

    fn durable_page(&mut self, page: &str) -> bool {
        // One metadata call, and none without a stamp (a launch has none):
        // the file must be the one the own publication left (identity, size
        // and times), as for its directory sync.
        let Some(stamp) = self.durable_pages.get(page) else {
            return false;
        };
        let current = Stamp::of_path(&self.page_path(page));
        current.is_some_and(|now| stamp.same_metadata(&now))
    }

    fn source_witnessed(&mut self, page: &str, bytes: &Text) -> SourceWitness {
        // One handle's read, flush and reread, then every directory from
        // the page's up to the graph root synced now (a launch whose sync
        // failed, or a nested directory newly visible after an interrupted
        // publication, leaves an ancestor entry no later page save syncs),
        // then the path checked to name the same file. A failed step keeps
        // custody, so it is never dropped: the next decision witnesses again.
        let path = self.page_path(page);
        let read = self.witness_start(&path, bytes);
        let synced = match read {
            Ok(_) => self.sync_chain(
                chain(self.bound.root(), path.parent().unwrap())
                    .map(Path::to_path_buf)
                    .collect(),
            ),
            Err(_) => BTreeMap::new(),
        };
        self.witness_end(&path, read, &synced, &mut BTreeMap::new())
    }

    fn release_durable(&mut self, page: &str) {
        self.durable_pages.remove(page);
    }

    fn release_admission(&mut self, page: &str) {
        self.day_proposals.remove(page);
    }

    fn page_twin(&mut self, page: &str) -> IoResult<Option<String>> {
        self.check_path(&self.page_path(page))?;
        let page_id = tine_names::PageId::from(self.spellings.spelling(page));
        for alt in tine_names::collision_paths(&page_id) {
            match fs::symlink_metadata(self.bound.root().join(alt.as_str())) {
                Ok(_) => return Ok(Some(alt.as_str().to_owned())),
                Err(error) if tine_files::atomic_file::names_nothing(&error) => continue,
                Err(error) => return Err(failure(error)),
            }
        }
        Ok(None)
    }

    fn page_owner(
        &mut self,
        page: &str,
        bytes: &Text,
        source: Option<&str>,
    ) -> IoResult<Option<String>> {
        self.creating_owner(page, bytes, source)
    }

    fn trash_payload(&self, page: &str, id: &str) -> String {
        format!(
            ".recycle/{}",
            tine_store::host_seam::trash_payload(
                &self.spellings.spelling(page),
                &format!("{id}__")
            )
        )
    }

    fn valid_trash_payload(&self, payload: &str) -> bool {
        self.trash_target(payload).is_ok()
    }

    fn trash_move(&mut self, page: &str, payload: &str) -> MoveResult {
        let result = (|| {
            self.before(super::io::Phase::TrashMove)?;
            let source = self.page_path(page);
            self.check_path(&source)?;
            if !source.try_exists().map_err(failure)? {
                return Ok(None);
            }
            let target = self.trash_target(payload)?;
            self.graph_directory(&target.parent().expect("trash dir").to_path_buf())?;
            if let Some(store) = self.store.upgrade() {
                store.host_seam().note_page(
                    &tine_names::PageId::from(self.spellings.spelling(page)),
                    None,
                );
            }
            self.check_path(&source)?;
            let target = self.check_target(&target)?;
            tine_files::no_replace::move_file_noreplace(&source, &target).map_err(|error| {
                let collision = error.kind() == io::ErrorKind::AlreadyExists;
                IoFailure {
                    kind: if collision {
                        ErrorKind::Collision
                    } else {
                        ErrorKind::Io
                    },
                    ..failure(error)
                }
            })?;
            // Read the actual moved bytes, including an R1 external replacement
            // between the guard and move; never claim the guard's stale bytes.
            fs::read(target)
                .map(|bytes| Some(bytes.into()))
                .map_err(|_| IoFailure {
                    kind: ErrorKind::Io,
                    completed: true,
                    operation: None,
                    os_error: None,
                })
        })();
        match result {
            Ok(removed) => MoveResult {
                removed,
                result: Ok(()),
            },
            Err(error) => MoveResult {
                removed: None,
                result: Err(error),
            },
        }
    }

    fn trash_sync(&mut self, _page: &str, payload: &str) -> IoResult<Witness> {
        self.before(super::io::Phase::TrashSync)?;
        let target = self.trash_target(payload)?;
        self.check_path(&target)?;
        // The recorded basename locates the payload; the trash is never listed.
        // RO3 (a) (Martin 2026-10-11): the payload's data is not synced. Tine's
        // own saves synced it already; another program's unflushed bytes are
        // R-UNFLUSHED. A payload removed meanwhile owes nothing (R-PURGE).
        match std::fs::symlink_metadata(&target) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Witness::Durable),
            Err(error) => return Err(failure(error)),
        }
        let trash_dir = target.parent().expect("trash dir");
        let ids = chain_ids(self.bound.root(), trash_dir);
        let witnessed = ids.is_some() && self.trash_chains.get(trash_dir) == ids.as_ref();
        // The trash directory itself always: it holds the new payload name.
        let dirs: Vec<&Path> = if witnessed {
            chain(self.bound.root(), trash_dir).take(1).collect()
        } else {
            chain(self.bound.root(), trash_dir).collect()
        };
        let result = dirs.into_iter().try_fold(Witness::Durable, |result, dir| {
            self.check_path(dir)?;
            #[cfg(feature = "test-faults")]
            tine_base::cost_counters::fsync();
            #[cfg(test)]
            if let Some(&kind) = self.sync_faults.get(dir) {
                let err = io::Error::new(kind, "injected directory sync failure");
                return if durability::dir_sync_is_unsupported(&err) {
                    Ok(Witness::Unsupported)
                } else {
                    Err(sync_failure(err))
                };
            }
            let synced = durability::sync_directory_witness(dir).map_err(sync_failure)?;
            let synced = witness(synced);
            Ok(if synced == Witness::Unsupported {
                synced
            } else {
                result
            })
        });
        if !witnessed && matches!(result, Ok(Witness::Durable)) {
            if let Some(ids) = ids {
                self.trash_chains.insert(trash_dir.to_path_buf(), ids);
            }
        }
        result
    }

    fn custody_write(&mut self, name: &str, bytes: &[u8]) -> IoResult<()> {
        self.before(super::io::Phase::CustodyWrite)?;
        if !self.marker_files {
            self.unwritten.insert(name.to_owned());
            return Ok(());
        }
        let dir = self.custody().map_err(failure)?;
        temp(&dir.join(name), bytes)
            .and_then(|prepared| prepared.publish(true))
            .and_then(|()| {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::fsync();
                durability::sync_private_directory(&dir)
            })
            .map_err(failure)
    }

    fn custody_retire(&mut self, name: &str) -> IoResult<()> {
        self.before(super::io::Phase::CustodyRetire)?;
        if self.unwritten.remove(name) {
            return Ok(());
        }
        let dir = self.drafts.join(CUSTODY);
        remove_present(&dir.join(name)).map_err(failure)?;
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::fsync();
        durability::sync_private_directory(&dir).map_err(failure)
    }

    fn custody_markers(&mut self) -> Result<Vec<(String, Vec<u8>)>, String> {
        let report = |error: io::Error| format!("{CUSTODY}: {error}");
        self.before(super::io::Phase::CustodyList)
            .map_err(|_| report(io::Error::other("injected listing failure")))?;
        // A non-directory here was already quarantined by launch's draft scan
        // (it is no draft); the strict creation then succeeds.
        let dir = self.custody().map_err(report)?;
        let (mut markers, mut temps) = (vec![], false);
        for entry in fs::read_dir(&dir).map_err(report)? {
            let entry = entry.map_err(report)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".tmp") {
                // V2: an unpublished marker temp was never installed, so no
                // move followed it and no custody is owed. Best effort: one
                // that survives is reclaimed at the next listing. A second
                // instance's in-flight temp would make its deletion fail and
                // retry, never lose bytes (F7, step 3).
                temps |= remove_present(&entry.path()).is_ok();
            } else {
                // Unreadable means malformed: quarantined, never acted on.
                markers.push((name, fs::read(entry.path()).unwrap_or_default()));
            }
        }
        if temps {
            let _ = durability::sync_private_directory(&dir);
        }
        Ok(markers)
    }

    fn draft_files(&self, durable: bool) -> Vec<(String, Vec<u8>)> {
        let census = if durable {
            &self.durable
        } else {
            &self.readable
        };
        census
            .iter()
            .map(|(name, bytes)| (name.clone(), bytes.clone()))
            .collect()
    }

    fn draft_changes(&mut self) -> Vec<(String, Option<Vec<u8>>)> {
        std::mem::take(&mut self.changes)
    }

    fn draft_temp(&mut self, name: &str, bytes: &[u8]) -> IoResult<()> {
        self.draft_effect(Phase::DraftTemp, Some(name))?;
        self.draft_temps.insert(
            name.into(),
            temp(&self.drafts.join(name), bytes).map_err(failure)?,
        );
        self.draft_payloads.insert(name.into(), bytes.to_vec());
        Ok(())
    }

    fn draft_rename(&mut self, name: &str) -> IoResult<()> {
        if let Err(error) = self.draft_effect(Phase::DraftRename, Some(name)) {
            self.draft_temps.remove(name);
            self.draft_payloads.remove(name);
            return Err(error);
        }
        let prepared = self.draft_temps.remove(name).ok_or(IoFailure {
            kind: ErrorKind::Io,
            completed: false,
            operation: None,
            os_error: None,
        })?;
        if let Err(error) = prepared.publish(true) {
            self.draft_payloads.remove(name);
            return Err(failure(error));
        }
        let target = self.drafts.join(name);
        let bytes = self
            .draft_payloads
            .remove(name)
            .expect("prepared draft payload");
        self.paths.insert(name.into(), target);
        self.readable.insert(name.into(), bytes);
        self.unsynced.insert(name.into());
        Ok(())
    }

    fn draft_unlink(&mut self, name: &str) -> IoResult<()> {
        self.draft_effect(Phase::DraftUnlink, Some(name))?;
        self.draft_temps.remove(name);
        self.draft_payloads.remove(name);
        remove_present(&self.draft_path(name)).map_err(failure)?;
        self.readable.remove(name);
        self.unsynced.insert(name.into());
        // NotFound is only readable absence. Vehicle still requires DraftSync.
        Ok(())
    }

    fn draft_sync(&mut self) -> IoResult<Witness> {
        self.draft_effect(Phase::DraftSync, None)?;
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::fsync();
        durability::sync_private_directory(&self.drafts).map_err(sync_failure)?;
        // Only entries changed since the last sync differ between the two
        // censuses; every payload is not copied again (D-10).
        for name in std::mem::take(&mut self.unsynced) {
            let bytes = self.readable.get(&name).cloned();
            if bytes.is_none() {
                self.paths.remove(&name);
            }
            if self.durable.get(&name) != bytes.as_ref() {
                match &bytes {
                    Some(bytes) => self.durable.insert(name.clone(), bytes.clone()),
                    None => self.durable.remove(&name),
                };
                self.changes.push((name, bytes));
            }
        }
        Ok(Witness::Durable)
    }

    fn quarantine(&mut self, name: &str) -> IoResult<()> {
        // The one effect a vehicle left in place still takes: Retry's.
        self.draft_effect(Phase::Quarantine, None)?;
        let result = (|| {
            let unreadable = self.drafts.join("unreadable");
            durability::create_dir_all_with_sync(&unreadable, durability::sync_private_directory)
                .map_err(failure)?;
            if !self.quarantines.contains_key(name) {
                let source = self.draft_path(name);
                loop {
                    let target = unreadable.join(tine_files::atomic_file::prefixed_name(
                        &format!("{}-", uuid::Uuid::new_v4().simple()),
                        &source.file_name().unwrap().to_string_lossy(),
                    ));
                    match tine_files::no_replace::move_file_noreplace(&source, &target) {
                        Ok(()) => {
                            self.quarantines.insert(name.into(), (target, 0));
                            break;
                        }
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                        Err(error) => return Err(failure(error)),
                    }
                }
            }
            let (_, phase) = self.quarantines.get_mut(name).unwrap();
            if *phase == 0 {
                durability::sync_private_directory(&unreadable).map_err(failure)?;
                *phase = 1;
            }
            let source = self.draft_path(name);
            durability::sync_private_directory(source.parent().unwrap()).map_err(failure)
        })();
        if result.is_err() {
            // Launch goes on without it (§4): left in place, never touched.
            self.untouchable.insert(name.into());
            return result;
        }
        self.readable.remove(name);
        if self.durable.remove(name).is_some() {
            self.changes.push((name.into(), None));
        }
        self.unsynced.remove(name);
        self.paths.remove(name);
        self.quarantines.remove(name);
        self.untouchable.remove(name);
        Ok(())
    }

    fn draft_status(&self) -> DraftStatus {
        let drafts = self.drafts.display();
        DraftStatus {
            unavailable: self.down.as_ref().map(|down| match down {
                Down::Unlisted(error) => format!("{drafts}: {error}"),
                Down::Unsynced => format!("{drafts}: the recovered drafts could not be synced"),
                Down::Unowned => format!(
                    "{drafts}: this window could not take the graph's owner lock, so it keeps no crash-recovery copies"
                ),
            }),
            unreadable: self.untouchable.iter().cloned().collect(),
            unsaved: vec![],
        }
    }

    fn drafts_unsynced(&mut self) {
        self.down.get_or_insert(Down::Unsynced);
    }

    fn drafts_reprobe(&mut self) -> Result<(), String> {
        match self.down.take() {
            None => {}
            Some(Down::Unowned) => self.down = Some(Down::Unowned),
            Some(Down::Unsynced) => {
                if !matches!(self.draft_sync(), Ok(Witness::Durable)) {
                    self.down = Some(Down::Unsynced);
                }
            }
            // The census was never known. Only a listing that finds no
            // vehicle can bring draft I/O up in place; vehicles found now
            // are left untouched for the next launch to recover.
            Some(Down::Unlisted(_)) => match list(&self.drafts, true) {
                Ok(found) if found.is_empty() => {}
                Ok(found) => {
                    self.down = Some(Down::Unlisted(format!(
                        "{} draft file(s) from an earlier session are recovered when Tine restarts",
                        found.len()
                    )))
                }
                Err(error) => self.down = Some(Down::Unlisted(error.to_string())),
            },
        }
        self.draft_status().unavailable.map_or(Ok(()), Err)
    }
}
