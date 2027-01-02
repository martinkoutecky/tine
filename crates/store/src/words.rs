//! What `store` and its caller say to one another. Paths, bytes and numbers; nothing here knows what a text means.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// What a file holds. `None`: there is no file.
pub type Held = Option<Arc<[u8]>>;

/// The way to a file from the graph's folder, with `/` between the parts, spelled as the drive spells it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(Arc<str>);

impl FilePath {
    /// `None` if it does not lead to a file below the graph's folder, or leads to what is Tine's own there.
    pub fn new(path: &str) -> Option<FilePath> {
        let plain = |part: &str| !part.is_empty() && part != "." && part != ".." && !part.contains('\0');
        let own = [crate::TEMPS, crate::TRASH].iter().any(|own| Path::new(path).starts_with(own));
        (path.split('/').all(plain) && !own).then(|| FilePath(path.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<Path> for FilePath {
    fn as_ref(&self) -> &Path {
        Path::new(&*self.0)
    }
}

impl fmt::Display for FilePath {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Debug for FilePath {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The number of an errand, or of whatever else is called by the log it began under and a count (T2). Never given
/// twice in one drawer; later ones are greater.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Number {
    pub log: u32,
    pub count: u32,
}

impl Number {
    /// From how it is written in the names of files.
    pub(crate) fn from_name(name: &str) -> Option<Number> {
        let (log, count) = name.split_once('-')?;
        Some(Number { log: log.parse().ok()?, count: count.parse().ok()? })
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}-{}", self.log, self.count)
    }
}

impl fmt::Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self}")
    }
}

/// Which call a message answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticket(pub(crate) u64);

/// *Make this file, which holds A, hold B* (01). No file as B: what is there goes to the trash.
#[derive(Clone, Debug, PartialEq)]
pub struct Errand {
    pub path: FilePath,
    /// What the file is to hold by the errands owed so far; if none is owed, what it was last seen to hold. After a
    /// sighting was taken in: what was seen.
    pub from: Held,
    pub to: Held,
}

/// The answer to a wish, kept so that it can be given again (T2).
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub sender: Number,
    pub number: u64,
    pub bytes: Arc<[u8]>,
}

/// A text that has no file to go to (01).
#[derive(Clone, Debug, PartialEq)]
pub struct Unplaced {
    /// Its own from the beginning (`Store::names_kept`): handed in once more it is kept once.
    pub id: KeptId,
    /// In the caller's words.
    pub belongs_to: String,
    /// Likewise: in what language. Empty: nothing is said of it.
    pub written_as: String,
    pub text: Arc<[u8]>,
}

/// What stands or falls together (D4).
#[derive(Clone, Debug, Default)]
pub struct Entry {
    /// For the caller, who finds it again after a start; not looked at here.
    pub note: Arc<[u8]>,
    pub answers: Vec<Answer>,
    /// Flushed before anything else of the entry (D8).
    pub kept: Vec<Unplaced>,
    /// What files hold that were read for the first time, or are gone at the start, where that has cost text: the
    /// next start finds it as the last that was known, and does not say or keep the same once more.
    pub seen: Vec<(FilePath, Held)>,
    /// Kept likewise, and known as this one afterwards (D11).
    pub last_cut: Option<Unplaced>,
    /// The caller's note for the next start, in place of the last one: safe before anything of this entry counts, so that
    /// nothing is seen or done without it. Not looked at here.
    pub remembers: Option<Arc<[u8]>>,
    /// The sightings from which these errands follow (D3). What was owed for a file that was seen changed *in its
    /// place* is over with this entry.
    pub taken_in: Vec<SightingId>,
    /// The page that had the first of these files has the second from now on, because the user renamed it: its history goes
    /// along. With the errands for both.
    pub moved: Vec<(FilePath, FilePath)>,
    /// In this order they are carried out: files that gain text first. At most one for each file.
    pub errands: Vec<Errand>,
    /// So many of them, the last ones, only happen to be logged with the others: each is carried out as if it had an
    /// entry of its own. All others are one act.
    pub apart: usize,
    /// The files an act over several relies on besides those of its errands: one that says already what it is to say, or
    /// that goes along. If another program wrote one last, it is flushed before this is logged (M5).
    pub rests_on: Vec<FilePath>,
}

impl Entry {
    /// How many errands, the first ones, are one act over several files. One alone is none.
    pub(crate) fn act(&self) -> usize {
        act_of(self.errands.len(), self.apart)
    }
}

pub(crate) fn act_of(errands: usize, apart: usize) -> usize {
    Some(errands.saturating_sub(apart)).filter(|n| *n > 1).unwrap_or(0)
}

/// What has become of a call to `Store::log`: known at once are only the numbers.
#[derive(Clone, Debug)]
pub struct Logging {
    pub ticket: Ticket,
    /// One for each errand, in their order.
    pub errands: Vec<Number>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SightingId(pub(crate) u64);

/// A file holds what this Tine did not put there: a foreign version (D6). Nothing is written to the file until an entry
/// has taken it in; what changes meanwhile is told afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct Sighting {
    pub id: SightingId,
    pub path: FilePath,
    pub holds: Held,
    pub found: Found,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// It stands in the file now.
    InPlace,
    /// It stood there when this errand was carried out, or was written since into the old file, which some program still
    /// had open. The file holds what the errand wanted.
    SwappedOut(Number),
}

/// Why something could not be done, for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why {
    pub kind: Hindrance,
    /// In the system's words.
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hindrance {
    /// No room on the drive.
    Full,
    /// Not allowed, or the file is read-only.
    NotAllowed,
    /// Another program holds the file.
    Busy,
    /// The way leads out of the graph through a link, or a link stands where the file should be.
    LeadsOut,
    /// The way to the graph's folder does not lead to the one that was opened (M2). It is tried again like all else, and saved
    /// once it is there; if it is another one, only opening the graph again helps.
    FolderGone,
    /// The copy of the whole folder isn't made yet, before which nothing is written there (M7).
    NotCopied,
    /// A newer writer has taken over (D1).
    Replaced,
    /// Anything else: the drive does not answer, or answers with an error.
    Failed,
}

impl From<Hindrance> for Why {
    fn from(kind: Hindrance) -> Why {
        let detail = match kind {
            Hindrance::FolderGone => "the graph's folder is gone",
            Hindrance::NotCopied => "the first copy of the graph is not made yet",
            _ => "",
        };
        Why { kind, detail: detail.into() }
    }
}

impl From<io::Error> for Why {
    fn from(error: io::Error) -> Why {
        use io::ErrorKind::*;
        let kind = match error.kind() {
            _ if calls::is_link_in_the_way(&error) => Hindrance::LeadsOut,
            _ if calls::is_busy(&error) => Hindrance::Busy,
            StorageFull | QuotaExceeded | FileTooLarge => Hindrance::Full,
            PermissionDenied | ReadOnlyFilesystem => Hindrance::NotAllowed,
            CrossesDevices => Hindrance::LeadsOut,
            _ => Hindrance::Failed,
        };
        Why { kind, detail: error.to_string() }
    }
}

/// What a look found (T3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    Same,
    /// The sighting was sent before this answer.
    Changed,
    /// Less than before: believed only when it has stood still for five seconds (D9). Until then nothing is written.
    Waiting,
    CannotBeRead(Why),
    /// It is as it was, but could not be written.
    CannotBeWritten(Why),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeptId(pub Number);

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub age: Duration,
    pub what: Unplaced,
    pub is_last_cut: bool,
}

/// The path of a file in the trash, by its name there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Was {
    At(FilePath),
    /// With `_` for `/`, and perhaps without its beginning: what Logseq put there, and names that were too long (M6).
    Like(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InTrash {
    /// Its own name there.
    pub name: String,
    pub was: Was,
    pub len: u64,
    /// Since it was changed last; when it was deleted no drive says.
    pub age: Duration,
    /// The number under which this device brought it there: the greater, the later.
    pub ours: Option<Number>,
}

/// What became of a file that was to go.
#[derive(Clone, Debug, PartialEq)]
pub enum Discarded {
    /// By its own name there.
    InTrash(String),
    /// There was none.
    Missing,
    /// It is where it was, as this file names it: by its way from the graph's folder, also one in the trash.
    NamedIn(String),
    /// It is where it was: in a folder outside of the graph, which others may use too.
    Outside,
}

/// What `Store` sends, all by the one channel it was given at opening.
/// Where a file that was put into the graph stands. `is_new: false`: it stood there before, byte for byte, by this name or one
/// like it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub path: FilePath,
    pub is_new: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    // Answers.
    /// `log`: it survives a crash from here on, and will be carried out.
    Flushed(Ticket),
    /// `log`: it is as if it had never been handed in, also after a crash. (`void`, `keep`, `forget`: not done.)
    Failed(Ticket, Why),
    /// `void`: these will never happen. The others of the call were already done.
    Void(Ticket, Vec<Number>),
    Looked(Ticket, Vec<(FilePath, Look)>),
    /// `read`, one for each file. If it could be read, changes of it are told from here on; else ask again.
    Read(FilePath, Result<Held, Why>),
    KeptTexts(Ticket, Vec<Kept>),
    Forgotten(Ticket),
    /// `add`: the file stands there whole. If it failed, one may lie there that nobody uses.
    Added(Ticket, Result<Added, Why>),
    Trash(Ticket, Result<Vec<InTrash>, Why>),
    /// `put_back`: it stands there now. If it failed, it is in the trash still.
    PutBack(Ticket, Result<FilePath, Why>),
    /// `discard`: if it failed, the file is where it was.
    Discarded(Ticket, Result<Discarded, Why>),
    /// `backup`: the files wished `first` are read, but for those that are one of these or lie in one: they can't be.
    BackupHolds(Ticket, Vec<String>),
    /// `backup`: it was read again after it was written.
    BackedUp(Ticket, Result<Backup, Why>),
    /// `backups`, `remove_backup`.
    Backups(Ticket, Result<Vec<Backup>, Why>),
    History(Ticket, Result<History, Why>),
    /// `versions`: the newest first.
    Versions(Ticket, Result<Vec<OldVersion>, Why>),
    /// Of the files that hold an older text of theirs: the words that Tine wrote after it and that went with it.
    TookBack(Ticket, Vec<Option<Words>>),
    /// `read_version`: the whole file as it was.
    VersionRead(Ticket, Result<Arc<[u8]>, Why>),
    Emptied(Ticket),
    /// Old texts can't be sorted into the history: they stay where they are, and it is tried again. `None`: it is over.
    HistoryLate(Option<Why>),
    /// Something that stood in the log can't be read: a text that was typed may be missing. All behind it counts, and what is
    /// damaged is kept in this folder.
    LogDamaged(PathBuf),
    BackupRead(Ticket, Result<BackedUp, Why>),
    /// `backups_of_others`, `remove_backups_of`.
    Shelves(Ticket, Result<Vec<Shelved>, Why>),
    /// `in_backups`: the newest first.
    InBackups(Ticket, Result<Vec<InBackup>, Why>),
    FilesReplaced(Ticket, Replaced),
    /// How it stands with the copy before the first write, whenever there is something to say. `None`: nothing any more.
    FirstCopy(Option<FirstCopy>),

    // Events.
    /// The file holds what this errand wanted, or a later one of the same file; that is in the log.
    /// With what another program had written there meanwhile, if the errand took that out; in one message, or the caller would
    /// think for a moment that all is done, and may end.
    Finished(FilePath, Number, Option<Sighting>),
    /// Not carried out at this try; it is tried again (D10).
    Late(FilePath, Number, Why),
    /// Other programs' changes, as many as were found at one look (T13).
    Changed(Vec<Sighting>),
    /// The file holds less than before, and is watched for five seconds (D9).
    Waiting(FilePath),
    /// Files the caller has never asked for came, or went. One that he asks for before he hears this is answered by `Read`.
    Listed {
        came: Vec<FilePath>,
        went: Vec<FilePath>,
        /// The drive says that somebody wrote these, as a program does that saves a picture anew; nobody has looked what
        /// is in them, and Tine's own additions may be among them. Without notices this is never said.
        touched: Vec<FilePath>,
    },
    /// From now on the drive does not tell of every change, as if `Opened::notices` had been false (D12).
    NoNotices,
    /// The log takes nothing: from now on only `loose` saves (D10). `None`: it does again.
    LogStuck(Option<Why>),
    /// Another process has taken over (D1). Nothing is written any more, nor logged.
    Replaced,
    /// Nothing is owed, and nothing waits to be logged. (What was swapped out may still be looked at once more.)
    Quiet,
    /// The lock is let go. The last message.
    Closed,
    /// A thread of the store has panicked: a fault of this program. Nothing can be relied on any more but what was said
    /// to be flushed.
    Broken,
}

/// The copy of the whole folder that is made before Tine writes there for the first time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirstCopy {
    /// All is there, but for what is `missing`, as it can't be copied, and what lies behind `links` that lead out of the folder.
    /// Told at each start until `Store::strike_copy`.
    Whole { folder: PathBuf, missing: Vec<String>, links: Vec<String> },
    /// It can't go on, and is tried again. `has_notes`: they are copied already, and this is only about the attachments; else
    /// nothing is written until it goes on, or `Store::strike_copy`.
    Stuck { why: Why, has_notes: bool },
}

/// How far back the history goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    /// What it takes on the drive, and how much it may.
    pub bytes: u64,
    pub room: u64,
    pub texts: u64,
    /// Every text from then on is there; of one page, every one that Tine wrote. `None`: there is none yet.
    pub since: Option<SystemTime>,
    /// Logs whose texts are still to be sorted in; they are counted nowhere else here.
    pub waiting: usize,
}

/// A text of one page that stands in the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldVersion {
    pub id: VersionId,
    /// When Tine wrote it, or else wrote over it or took it in.
    pub at: SystemTime,
    /// Tine wrote it. `false`: it stood there, and nobody knows since when.
    pub ours: bool,
    pub len: u64,
    /// So many lines came with it and so many went, beside the version before; `None`: it is the oldest there is.
    pub changed: Option<(u64, u64)>,
    /// As `Reading::had` says.
    pub had: u32,
}

/// How the caller reads old texts: the store knows nothing of lines and words.
pub struct Reading {
    /// A print of each line.
    pub lines: fn(&[u8]) -> Vec<u64>,
    /// So many came and so many went, from the first of two texts to the second.
    pub changed: fn(&[u64], &[u64]) -> (u64, u64),
    /// Looked for: words, and how often each has to stand in a text.
    pub words: Words,
    /// So many of them the text has.
    pub had: fn(&Words, &[u8]) -> u32,
}

/// How often each word stands in a text, or has to.
pub type Words = BTreeMap<String, u32>;

/// What another program has put into a file: is it word for word an older text of it?
#[derive(Clone, Debug, PartialEq)]
pub struct Older {
    pub path: FilePath,
    pub holds: Arc<[u8]>,
    /// The words that went from the page as it came. `None`: nobody knows what stood there before but the history.
    pub gone: Option<Words>,
}

/// Of one page. It means the same text for ever, or none once that has been let go.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VersionId(pub String);

/// What the caller wants of a backup.
#[derive(Clone, Debug, PartialEq)]
pub struct BackupWish {
    /// In the caller's words; stands in the backup.
    pub why: String,
    /// It stays until the user removes it, as the one before a restore does (chapter 12).
    pub lasting: bool,
    /// So many that are not lasting are kept, this one among them. Once it is written the oldest go, but as long as there
    /// is another, not one of the newest three, nor the last one of its day.
    pub keep: usize,
    /// So long ago the user's day has begun, by his clock.
    pub since_midnight: Duration,
    /// This one does not go for it: somebody is about to read it.
    pub spares: Option<String>,
    /// These are read before all others. Once `BackupHolds` has come they may be changed: they are in the backup as they were,
    /// and it is finished also if the graph is closed meanwhile. None: nobody is told, and the caller waits for the whole.
    pub first: Vec<FilePath>,
}

/// A copy of all notes as they were at one moment (M7). Of one that is not whole only the name is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    /// Of its file; begins with the day and the time in UTC.
    pub name: String,
    pub state: BackupState,
    pub made: SystemTime,
    pub why: String,
    pub lasting: bool,
    pub files: usize,
    /// Files and folders that could not be read then.
    pub missing: Vec<String>,
}

/// The backups of one graph that this device has had open, whether it is still there or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelved {
    /// The name of its drawer, by which its backups are asked for.
    pub drawer: String,
    /// Where it lay when it was last opened. `None`: nobody knows any more.
    pub graph: Option<PathBuf>,
    /// It lies there still.
    pub is_there: bool,
    /// The oldest first.
    pub backups: Result<Vec<Backup>, Why>,
}

/// Each file with its text.
/// What was read from a backup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackedUp {
    pub files: Vec<(FilePath, Arc<[u8]>)>,
    /// Files and folders that stood there then and could not be read.
    pub missing: Vec<String>,
}

/// A text of one file, in a backup of this graph.
#[derive(Clone, Debug, PartialEq)]
pub struct InBackup {
    pub path: FilePath,
    /// The name of the backup; of several that hold the same one after the other, the newest.
    pub backup: String,
    pub made: SystemTime,
    pub len: u64,
}

/// What has become of `Store::replace`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Replaced {
    /// Those that hold something else than before.
    pub changes: Vec<Errand>,
    pub failed: Vec<(FilePath, Why)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupState {
    Whole,
    /// It does not count, and nothing is restored from it.
    Damaged,
    /// The system would not read it at this moment; that says nothing about it.
    Unreadable,
    /// Made by a newer Tine, in a way that this one does not know.
    Newer,
}

/// A version of a file that the log still knows.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub path: FilePath,
    pub holds: Held,
    /// It came through this Tine's wishes; else another program wrote it.
    pub ours: bool,
    /// The errand that brought it, or is to.
    pub number: Option<Number>,
    /// By the rule of D11: minutes are real ones.
    pub age: Duration,
    /// Of the entry that brought it.
    pub note: Arc<[u8]>,
}

/// An errand that is not finished.
#[derive(Clone, Debug, PartialEq)]
pub struct Debt {
    pub number: Number,
    /// The first errand of its entry: those of one act have it in common, and are struck out together (D10).
    pub act: Number,
    pub errand: Errand,
    pub note: Arc<[u8]>,
    /// Since when the file lacks something: through all errands that follow each other (D10).
    pub age: Duration,
    /// Why the last try failed.
    pub why: Option<Why>,
}

/// What is there when a graph is opened.
#[derive(Clone, Debug)]
pub struct Opened {
    /// Number of the log that begins now. Senders are called by it (T2).
    pub log: u32,
    /// All files of the graph, but for those in folders that begin with a dot and in `logseq`'s own stores.
    pub files: Vec<FilePath>,
    /// In their order. They are being carried out already (D5); from now on the page is what the last one says.
    pub owed: Vec<Debt>,
    /// Oldest first.
    pub versions: Vec<Version>,
    /// Files that held this when they were last known and are gone, which no entry has said yet.
    pub gone: Vec<(FilePath, Arc<[u8]>)>,
    pub answers: Vec<Answer>,
    /// No lock could be had for Tine's folder, and it was opened all the same (N5).
    pub without_lock: bool,
    /// The drive tells of changes. If not, `look_everywhere` every few seconds while a window is in front (D12).
    pub notices: bool,
    /// `Sizes::young`: what is older counts as read by everybody.
    pub young: Duration,
    /// The note of a `Store::replace` that nobody has struck.
    pub noted: Option<Arc<[u8]>>,
    /// The last of `Entry::remembers`.
    pub remembers: Option<Arc<[u8]>>,
}

#[derive(Debug)]
pub enum NotOpened {
    /// Another process has it. The address is what it has said by `Store::set_address`.
    HeldBy(Option<String>),
    /// Tine's folder is on a drive that knows no locks (N5).
    NoLocks,
    /// There is no such folder, or it cannot be read.
    Graph(Why),
    /// Tine's own folder cannot be used.
    Drawer(Why),
}
