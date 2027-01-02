use crate::act::Deciding;
use crate::added::{Adding, Touched};
use crate::backups::Backups;
use crate::beside::{Came, Done, Earlier, breaks_tine, tried};
use crate::errands::{Line, has_text};
use crate::kept::KeptTexts;
use crate::listeners::{Awaited, LONG};
use crate::lost::Lost;
use crate::prepare::Waiting;
use crate::rereading::Reread;
use crate::restore_cut::Cut;
use crate::restoring::OldTexts;
use crate::senders::{Answered, Senders};
use crate::settings::{SettingsFile, is_settings_file};
use crate::sheet::Sheet;
use crate::slip::Slip;
use crate::styles_file::{Saving, is_styles};
use crate::today::Today;
use crate::trash::Trash;
use crate::undo::Steps;
use crate::unused::Unused;
use crate::wishes::accepted;
use crate::{AtTheEnd, Closed, Snapshot, Standing, Work};
use acts::GoneBlocks;
use acts::{Accepted, Answers, BackupId, Cause, Cursor, Edited, Hello, News, Sender, Told, Who, Wish};
use page::{Day, Directory, GivenId, Moment, Settings};
use rules::{Change, Edit, Page, PageId, Pages, Stamps, TYPED_BEFORE, TYPED_NOW};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use store::{
    BackupWish, Entry, Errand, FilePath, KeptId, Logging, Number, Older, Opened, Reading, Store, Ticket, Unplaced,
    VersionId, Words,
};

/// The one holder of the pages of a graph.
pub struct Authority<W: Writer = Store> {
    pub(crate) store: W,
    pub(crate) time: Time,
    /// For what comes from files, and for new pages.
    pub(crate) stamps: Stamps,
    /// For what was typed here before the start: the letters are only found again by comparing.
    pub(crate) typed_before: Stamps,
    /// For what an act writes that no window has done before it.
    pub(crate) typed_now: Stamps,

    pub(crate) revision: u64,
    /// Goes up when a page becomes read-only, or is no longer, and when a file can't be read, or can again.
    pub(crate) standings: u64,
    pub(crate) pages: Pages,
    pub(crate) directory: Arc<Directory>,
    pub(crate) settings: Arc<Settings>,
    pub(crate) settings_file: SettingsFile,
    /// The settings file could never be read: nothing is written.
    pub(crate) has_no_settings: bool,
    /// Another process holds the graph now.
    pub(crate) is_replaced: bool,

    /// Until the settings are known there are no pages.
    pub(crate) opened: Option<Opened>,
    pub(crate) sheets: BTreeMap<PageId, Sheet>,
    pub(crate) paths: HashMap<FilePath, PageId>,
    /// Files that would be pages if the settings didn't say otherwise.
    pub(crate) no_pages: BTreeSet<FilePath>,
    /// All have been read once, so names lead somewhere.
    pub(crate) are_names_known: bool,
    /// So many times `News::Renamed` was told.
    pub(crate) renames: u64,
    /// Pages with something that is not in their file.
    pub(crate) owing: BTreeSet<PageId>,
    /// Pages with a foreign version nobody works on yet.
    pub(crate) to_take_in: BTreeSet<PageId>,
    /// Files still to be read for the first time.
    pub(crate) unread: BTreeSet<PageId>,
    /// Pages of which nobody knows what they say, as the last try to read their files failed, and why: mostly none. `is_readable`
    /// changes it, and an act that gives a page another file takes it along.
    pub(crate) not_read: BTreeMap<PageId, String>,
    pub(crate) recovered: Vec<PageId>,
    pub(crate) kept: KeptTexts,
    pub(crate) slip: Slip,
    pub(crate) old_texts: OldTexts,
    pub(crate) lost: Lost,
    pub(crate) cut_restore: Cut,
    /// What there is to say of the copy before the first write.
    pub(crate) first_copy: Option<acts::FirstCopy>,
    /// The folder with a log that can't be read whole, until a window hears of it.
    pub(crate) log_damaged: Option<String>,
    pub(crate) trash: Trash,
    pub(crate) unused: Unused,
    pub(crate) rereads: Vec<Reread>,
    pub(crate) adding: Vec<Adding>,
    /// The styles that are on their way into their file, one on the other.
    pub(crate) saving_styles: Vec<Saving>,
    /// For acts that wait for them: by the window and its number the way to the file, or that it did not come.
    pub(crate) brought: BTreeMap<(Sender, u64), Option<String>>,
    /// Those that come although their window has gone.
    pub(crate) still_come: BTreeSet<(Sender, u64)>,
    /// The folder outside the graph in which the user keeps his attachments and has agreed to (M2).
    pub(crate) approved: Option<PathBuf>,

    pub(crate) line: Line,
    pub(crate) recording: Option<crate::history::Recording>,
    pub(crate) senders: Senders,
    /// In the order of asking; the count of all that were ever asked.
    pub(crate) waiting: Vec<Waiting>,
    pub(crate) asked: u64,
    /// `Opened::young`
    pub(crate) young: Duration,
    /// An act over so many files makes a backup first (D11).
    pub(crate) many: usize,
    /// Who has asked for the page of a name that no one knows yet.
    pub(crate) names: Vec<(Sender, String)>,
    /// The `id::` of blocks that somebody looks for.
    pub(crate) ids: Vec<(Sender, GivenId)>,
    pub(crate) steps: Steps,
    /// What is sent for a block that an act has taken away does not wake it (C11).
    pub(crate) gone_blocks: GoneBlocks,
    /// What the files held before the start, until their pages are read (T6).
    pub(crate) versions: HashMap<FilePath, Vec<Earlier>>,
    /// Commands that wait for the files.
    pub(crate) awaited: Vec<Awaited>,
    /// Those that were named, and whether they may come back.
    pub(crate) named_as_unsaved: BTreeSet<(PageId, bool)>,
    /// What joining a page with what another program had written before the start has to say: whoever shows it first hears it.
    pub(crate) untold: BTreeMap<PageId, Vec<Told>>,
    /// The names of those whose files another program deleted while Tine was closed, until somebody opens one.
    pub(crate) gone: Vec<String>,
    /// Windows asked at the end, and by which request.
    pub(crate) last_words: Option<(u64, Vec<Sender>)>,
    /// The act over several files that the queue waits for (T4).
    pub(crate) deciding: Option<Deciding>,
    /// The deletions that are being struck out of the log (D10). Only their pages wait for that: it may take as long as the
    /// drive likes.
    pub(crate) striking: Vec<(Ticket, PageId, Number)>,
    /// What came while the queue waited.
    pub(crate) later: VecDeque<Message>,

    pub(crate) watch: Watch,
    pub(crate) today: Today,
    pub(crate) backups: Backups,
    /// The graph is to be let go. What is owed is carried out before (T12); when it is in the log, the files have until then.
    pub(crate) ending: Option<Duration>,
    pub(crate) out: Out,
}

/// What a change is measured by.
pub(crate) struct Before {
    revision: u64,
    standings: u64,
    reading: bool,
    pages: Pages,
}

/// The graph has another revision, a file can or can't be read, or not all are still being read. It says all that those
/// need who answer questions, so that they take a snapshot only for an answer (T19).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// Nothing else has happened than that somebody typed; `false` when in doubt.
    pub by_letters: bool,
    /// As `Snapshot::reading`: another change comes soon.
    pub reading: bool,
    /// Those that are otherwise than before, there anew, or gone.
    pub pages: Vec<PageId>,
    /// Those of them whose files don't have it yet.
    pub unsaved: Vec<PageId>,
}

/// A user has typed or erased, and nothing else was done. (Told by what was accepted: a wish may have waited for a while.)
fn is_letters(news: &News) -> bool {
    let News::Accepted(Accepted { from: Who::Me, edit, .. }) = news else { return false };
    !edit.is_empty() && edit.0.iter().all(|change| matches!(change, Change::Type { .. } | Change::Erase { .. }))
}

/// When something has to be looked at again.
#[derive(Default)]
pub(crate) struct Watch {
    /// The drive tells of no changes, so while a window is in front all files are looked at (D12).
    pub(crate) by_looking: bool,
    pub(crate) last_look: Duration,
    pub(crate) read_again: Vec<(Duration, FilePath)>,
}

/// What comes into the queue.
#[derive(Debug)]
pub enum Message {
    Submit {
        sender: Sender,
        number: u64,
        wish: Wish,
    },
    AskFor {
        sender: Sender,
        ticket: u64,
        wish: Wish,
    },
    /// What is known here is saved without a pause.
    Hurry,
    /// Answered by `News::Named`.
    PageOf {
        sender: Sender,
        name: String,
    },
    /// Answered by `News::Named`: a page is told by its name, also one that the sender doesn't show (W7).
    NameOf {
        sender: Sender,
        page: PageId,
    },
    /// Answered by `News::BlockIs`.
    PageOfBlock {
        sender: Sender,
        id: GivenId,
    },
    /// The pages this sender shows, all of them; each new one is sent whole.
    Listen {
        sender: Sender,
        pages: Vec<PageId>,
    },
    /// The user has done something in this window, and it may be that nothing of it is here yet: from now on it is asked before
    /// an Undo (T3). Once is enough until the next `News::YourLast` to it.
    Given {
        sender: Sender,
    },
    /// The answer to `News::YourLast`.
    LastNumber {
        sender: Sender,
        request: u64,
        number: u64,
    },
    /// The user waits no longer for the windows that owe an answer, in all he has wished for here (T17).
    Without {
        sender: Sender,
    },
    /// Whoever asked for this waits no longer: it is refused, unless it is done already.
    CallOff(Answers),
    /// Of a plugin: it does nothing more because of this press (T17).
    IsOver(Cause),
    Gone {
        sender: Sender,
    },
    /// Said before `Gone`: the app itself brings these to their end all the same.
    GoesWithout {
        sender: Sender,
        files: Vec<u64>,
    },
    /// What this window brings by this number stands beside the notes now, `None`: it never will. Its `Attach` waits for that.
    Brought {
        sender: Sender,
        number: u64,
        file: Option<String>,
    },
    /// A page that this window shows names the file, and there is none: it may be in the trash.
    Missed {
        sender: Sender,
        file: String,
    },
    /// The user has agreed that `assets` leads to this folder outside the graph (M2).
    Approves(PathBuf),
    /// Answered by `News::Kept`, now and whenever it changes.
    KeptTexts {
        sender: Sender,
    },
    /// Answered by `News::Slip`. `to`: that stands now in the field for the page of the box for captures.
    Slip {
        sender: Sender,
        to: Option<String>,
    },
    /// Answered by `News::Backups`, once.
    Backups {
        sender: Sender,
    },
    /// Answered by `News::Shelves`: the backups of other graphs. `without`: those of this one are removed first.
    Shelves {
        sender: Sender,
        without: Option<String>,
    },
    /// The restore that ended in the middle stays as it is.
    LeaveRestoreCut,
    /// He has read where the copy before the first write is, or goes on without it.
    LeaveFirstCopy,
    /// What deleting it would take away; answered by `News::WouldDelete`.
    WouldDelete {
        sender: Sender,
        page: PageId,
    },
    /// What restoring it would do; answered by `News::WouldRestore`.
    WouldRestore {
        sender: Sender,
        backup: BackupId,
    },
    /// Which texts this page had; answered by `News::OldTexts`.
    OldTexts {
        sender: Sender,
        page: PageId,
    },
    /// One of them, to be looked at; answered by `News::OldText`.
    OldText {
        sender: Sender,
        page: PageId,
        from: acts::OldText,
    },
    /// He looks at none any more.
    LooksNoMore {
        sender: Sender,
    },
    /// He looks at the older versions of this page: nobody has to tell him any more that words went.
    LookedBack(PageId),
    /// The history and the kept texts go, all or those of this page; answered by `News::Emptied`. What was swapped out goes, too,
    /// so it may take some seconds.
    Empty {
        sender: Sender,
        page: Option<PageId>,
    },
    /// So many backups are kept from now on.
    KeepBackups(usize),
    /// The user wants this kept text no more (D11).
    Forget {
        text: acts::KeptId,
    },
    /// Answered by `News::Trash`.
    Trash {
        sender: Sender,
    },
    /// A file is to leave the trash; answered by `News::FromTrash`. `name`: as `InTrash::name`.
    FromTrash {
        sender: Sender,
        name: String,
    },
    /// Something is on the clipboard now; if it is a cut of blocks, that wish follows.
    Copied,
    /// The days that were begun on this device: from now on each new one gets its template.
    Begun(Vec<Day>),
    /// A window came to the front, or went to the back.
    InFront {
        sender: Sender,
        front: bool,
    },
    Reread {
        sender: Sender,
    },
    Store(store::Message),
    /// Work beside is done.
    Done(crate::beside::Done),
    /// The time `Out::wake` asked for has come.
    Tick,
    /// `Out::closed` answers when everything is in the files; or in the log, if the files take longer than this.
    Close {
        patience: Duration,
    },
    /// The user wants a page back that was deleted, and whose file can't go: `Unsaved::may_come_back`.
    Undelete {
        page: PageId,
    },
}

impl From<store::Message> for Message {
    fn from(message: store::Message) -> Self {
        Message::Store(message)
    }
}

/// A time that only goes forward, and what the clock of the device shows.
#[derive(Clone, Copy, Debug)]
pub struct Time {
    pub since_start: Duration,
    pub moment: Moment,
}

/// What came of one message.
#[derive(Default)]
pub struct Out {
    pub news: Vec<(Sender, News)>,
    /// To be run anywhere; what each gives goes into the queue.
    pub work: Vec<Work>,
    /// For whoever shows files that are no notes.
    pub touched: Vec<Touched>,
    /// When a `Tick` is wanted at the latest.
    pub wake: Option<Duration>,
    pub closed: Option<crate::Closed>,
    /// Which days have been begun on this device; to be remembered, and said by `Message::Begun` at the next start.
    pub begun: Option<Vec<Day>>,
}

/// The orders of the authority to the one writer: `store::Store`, or a table in a test.
pub trait Writer {
    fn log(&self, entry: Entry) -> Logging;
    fn void(&self, errands: &[Number]) -> Ticket;
    fn loose(&self, errand: Errand) -> Number;
    fn hurry(&self, files: Option<&[FilePath]>);
    fn goes_on(&self, files: &[&FilePath], goes_on: bool);
    fn look(&self, files: &[FilePath]) -> Ticket;
    fn look_everywhere(&self, first: &[FilePath]);
    fn reread(&self, first: &[FilePath]) -> Ticket;
    fn read(&self, files: &[FilePath]);
    fn names_kept(&self) -> KeptId;
    fn keep_last_cut(&self, what: Unplaced) -> Ticket;
    fn kept(&self) -> Ticket;
    fn renamed(&self, names: &[(String, String)]);
    fn forget(&self, text: KeptId) -> Ticket;
    fn backup(&self, wish: BackupWish) -> Ticket;
    fn backups(&self) -> Ticket;
    fn backups_of_others(&self) -> Ticket;
    fn remove_backups_of(&self, drawer: &str) -> Ticket;
    fn read_backup(&self, drawer: Option<&str>, name: &str, only: Option<&FilePath>) -> Ticket;
    fn in_backups(&self, path: &FilePath) -> Ticket;
    fn versions(&self, path: &FilePath, reading: Reading) -> Ticket;
    fn took_back(&self, all: Vec<Older>, words: fn(&FilePath, &[u8]) -> Words) -> Ticket;
    fn read_version(&self, path: &FilePath, id: &VersionId) -> Ticket;
    fn empty(&self, page: Option<&FilePath>, belongs_to: &str) -> Ticket;
    fn replace(&self, files: Vec<(FilePath, Arc<[u8]>)>, note: Arc<[u8]>) -> Ticket;
    fn strike(&self);
    fn strike_copy(&self);
    fn trash(&self) -> Ticket;
    fn put_back(&self, name: &str, to: FilePath) -> Ticket;
    fn discard(&self, path: FilePath) -> Ticket;
    fn add(&self, name: &str, content: Box<dyn Read + Send>, approved: Option<&Path>) -> Ticket;
}

impl Writer for Store {
    fn log(&self, entry: Entry) -> Logging {
        Store::log(self, entry)
    }
    fn void(&self, errands: &[Number]) -> Ticket {
        Store::void(self, errands)
    }
    fn loose(&self, errand: Errand) -> Number {
        Store::loose(self, errand)
    }
    fn hurry(&self, files: Option<&[FilePath]>) {
        Store::hurry(self, files);
    }
    fn goes_on(&self, files: &[&FilePath], goes_on: bool) {
        Store::goes_on(self, files, goes_on);
    }
    fn look(&self, files: &[FilePath]) -> Ticket {
        Store::look(self, files)
    }
    fn look_everywhere(&self, first: &[FilePath]) {
        Store::look_everywhere(self, first);
    }
    fn reread(&self, first: &[FilePath]) -> Ticket {
        Store::reread(self, first)
    }
    fn read(&self, files: &[FilePath]) {
        Store::read(self, files);
    }
    fn names_kept(&self) -> KeptId {
        Store::names_kept(self)
    }
    fn keep_last_cut(&self, what: Unplaced) -> Ticket {
        Store::keep_last_cut(self, what)
    }
    fn kept(&self) -> Ticket {
        Store::kept(self)
    }
    fn renamed(&self, names: &[(String, String)]) {
        Store::renamed(self, names);
    }
    fn forget(&self, text: KeptId) -> Ticket {
        Store::forget(self, text)
    }
    fn trash(&self) -> Ticket {
        Store::trash(self)
    }
    fn put_back(&self, name: &str, to: FilePath) -> Ticket {
        Store::put_back(self, name, to)
    }
    fn discard(&self, path: FilePath) -> Ticket {
        Store::discard(self, path)
    }
    fn add(&self, name: &str, content: Box<dyn Read + Send>, approved: Option<&Path>) -> Ticket {
        Store::add(self, name, content, approved)
    }
    fn backup(&self, wish: BackupWish) -> Ticket {
        Store::backup(self, wish)
    }
    fn backups(&self) -> Ticket {
        Store::backups(self)
    }
    fn backups_of_others(&self) -> Ticket {
        Store::backups_of_others(self)
    }
    fn remove_backups_of(&self, drawer: &str) -> Ticket {
        Store::remove_backups_of(self, drawer)
    }
    fn read_backup(&self, drawer: Option<&str>, name: &str, only: Option<&FilePath>) -> Ticket {
        Store::read_backup(self, drawer, name, only)
    }
    fn in_backups(&self, path: &FilePath) -> Ticket {
        Store::in_backups(self, path)
    }
    fn versions(&self, path: &FilePath, reading: Reading) -> Ticket {
        Store::versions(self, path, reading)
    }
    fn took_back(&self, all: Vec<Older>, words: fn(&FilePath, &[u8]) -> Words) -> Ticket {
        Store::took_back(self, all, words)
    }
    fn read_version(&self, path: &FilePath, id: &VersionId) -> Ticket {
        Store::read_version(self, path, id)
    }
    fn empty(&self, page: Option<&FilePath>, belongs_to: &str) -> Ticket {
        Store::empty(self, page, belongs_to)
    }
    fn replace(&self, files: Vec<(FilePath, Arc<[u8]>)>, note: Arc<[u8]>) -> Ticket {
        Store::replace(self, files, note)
    }
    fn strike(&self) {
        Store::strike(self);
    }
    fn strike_copy(&self) {
        Store::strike_copy(self);
    }
}

/// So long after a change it is in the log (D2); so long a wish waits for an answer from outside (T3).
pub(crate) const SOON: Duration = Duration::from_millis(300);
/// While no notices come, all files are looked at so often (D12).
const LOOKS: Duration = Duration::from_secs(3);

impl<W: Writer> Authority<W> {
    pub fn new(store: W, opened: Opened, time: Time) -> (Self, Out) {
        let mut authority = Authority {
            store,
            time,
            stamps: Stamps::of(0),
            typed_before: Stamps::of(TYPED_BEFORE),
            typed_now: Stamps::of(TYPED_NOW),
            revision: 0,
            standings: 0,
            pages: Pages::default(),
            directory: Arc::default(),
            settings: Arc::default(),
            settings_file: SettingsFile::default(),
            no_pages: BTreeSet::new(),
            are_names_known: false,
            renames: 0,
            has_no_settings: false,
            is_replaced: false,
            opened: None,
            sheets: BTreeMap::new(),
            paths: HashMap::new(),
            owing: BTreeSet::new(),
            to_take_in: BTreeSet::new(),
            unread: BTreeSet::new(),
            not_read: BTreeMap::new(),
            recovered: vec![],
            kept: KeptTexts::default(),
            slip: Slip::new(&opened.answers),
            old_texts: OldTexts::default(),
            lost: Lost::default(),
            cut_restore: Cut::default(),
            first_copy: None,
            log_damaged: None,
            trash: Trash::default(),
            unused: Unused::default(),
            rereads: vec![],
            adding: vec![],
            saving_styles: vec![],
            brought: BTreeMap::new(),
            still_come: BTreeSet::new(),
            approved: None,
            line: Line::default(),
            recording: None,
            senders: Senders::new(opened.log, &opened.answers),
            waiting: vec![],
            asked: 0,
            many: 10,
            young: opened.young,
            names: vec![],
            ids: vec![],
            steps: Steps::default(),
            gone_blocks: GoneBlocks::new(),
            versions: HashMap::new(),
            awaited: vec![],
            named_as_unsaved: BTreeSet::new(),
            untold: BTreeMap::new(),
            gone: vec![],
            last_words: None,
            deciding: None,
            striking: vec![],
            later: VecDeque::new(),
            watch: Watch { by_looking: !opened.notices, ..Watch::default() },
            today: Today::default(),
            backups: Backups::default(),
            ending: None,
            out: Out::default(),
        };
        authority.asks_what_is_kept();
        authority.finds_restore_cut(opened.noted.as_deref(), &opened.answers);
        authority.lost.of_before(opened.remembers.clone());
        authority.open(opened);
        let out = authority.finish();
        (authority, out)
    }

    /// A window.
    pub fn connect(&mut self) -> Hello {
        self.connects(true)
    }
    pub fn connect_command(&mut self) -> Hello {
        self.connects(false)
    }

    /// Of the first writer all is that comes from files.
    fn connects(&mut self, is_window: bool) -> Hello {
        let (sender, writer) = self.senders.connect(is_window);
        if !self.named_as_unsaved.is_empty() {
            self.out.news.push((sender, News::Unsaved(self.unsaved(LONG)))); // goes out with what it says first
        }
        if let Some(why) = self.line.refused.clone().filter(|_| is_window && self.cannot_log()) {
            let edited = Edited { edit: Edit::default(), cursor: Cursor::Stays, told: vec![Told::NoLog { why }] };
            self.out.news.push((sender, News::Accepted(accepted(self.revision, edited, None, Who::Tine, None))));
        }
        if is_window {
            self.tell_restore_cut(sender);
            self.tell_first_copy(sender);
            self.tells_of_the_damage();
            self.lost.window_came();
        }
        Hello { sender, writer, settings: Settings::clone(&self.settings), renames: self.renames }
    }

    fn tells_of_the_damage(&mut self) {
        let has_window = self.senders.iter().any(|(_, one)| one.is_window);
        if let Some(folder) = self.log_damaged.take_if(|_| has_window) {
            self.tell_all(vec![Told::LogDamaged { folder }]);
        }
    }

    pub fn take(&mut self, message: Message, time: Time) -> Out {
        self.time = time;
        if self.may_come(&message) {
            self.hear(message)
        } else {
            self.later.push_back(message)
        }
        self.finish()
    }

    /// What a ticket was answered, also before a restart, as long as the log keeps it (T2, N8).
    pub fn answered(&self, sender: Sender, ticket: u64) -> Option<Answered> {
        self.senders.answered(sender, crate::senders::Ask::Ticket(ticket))
    }

    /// From so many files on an act makes a backup first; ten, unless a test has fewer.
    pub fn backs_up_from(&mut self, files: usize) {
        self.many = files;
    }

    /// Cheap: a page is copied when it changes next, the directory when somebody says something new to others.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        let mut pages = self.pages.clone();
        self.slip.page.into_iter().for_each(|slip| pages.remove(slip));
        Arc::new(Snapshot {
            revision: self.revision,
            pages,
            directory: self.directory.clone(),
            settings: self.settings.clone(),
            settings_broken: self.settings_file.is_broken || self.has_no_settings,
            reading: self.is_reading(),
            not_read: self.not_read.iter().map(|(page, why)| (*page, why.clone())).collect(),
        })
    }
    /// To be compared with a later moment by `changed_since`.
    pub(crate) fn moment(&self) -> Before {
        let (revision, standings, reading) = (self.revision, self.standings, self.is_reading());
        Before { revision, standings, reading, pages: self.pages.clone() }
    }
    /// What has happened since to those who answer questions (T19). `news`: what was said meanwhile.
    pub(crate) fn changed_since(&self, before: &Before, news: &[(Sender, News)]) -> Option<Changed> {
        let reading = self.is_reading();
        let mut pages = self.pages.differing(&before.pages);
        pages.extend(before.pages.differing(&self.pages).into_iter().filter(|page| self.pages.get(*page).is_none()));
        let is_same = (self.revision, self.standings, reading) == (before.revision, before.standings, before.reading);
        pages.retain(|page| !self.is_slip(*page)); // no answer has it
        if is_same && pages.is_empty() {
            return None;
        }
        let by_letters = self.revision == before.revision + 1 && news.iter().any(|(_, news)| is_letters(news));
        let unsaved = pages.iter().filter(|page| self.owing.contains(page)).copied().collect();
        Some(Changed { by_letters, reading, pages, unsaved })
    }
    pub(crate) fn is_reading(&self) -> bool {
        self.opened.is_some() || !self.unread.is_empty()
    }

    /// The whole file, as it would be written now. `None`: there is no such page, or it cannot be written (P3).
    pub fn text_of(&self, page: PageId) -> Option<String> {
        as_file(self.pages.get(page)?, &*self.look_of(page)?)
    }

    /// With this whoever has the page writes its file out for himself.
    pub(crate) fn look_of(&self, page: PageId) -> Option<Arc<page::Look>> {
        self.sheets.get(&page).map(|sheet| sheet.look.clone())
    }

    pub fn standing(&self) -> Standing {
        Standing {
            owed: self.unsaved(Duration::ZERO),
            read_only: self.sheets.iter().filter_map(|(p, s)| Some((*p, s.read_only.clone()?))).collect(),
            kept_texts: self.kept.count(),
            recovered: self.recovered.clone(),
            waiting: self.acts_that_wait(),
        }
    }

    pub(crate) fn now(&self) -> Duration {
        self.time.since_start
    }

    /// T1: the queue waits for two things, and lets through only what they wait for.
    fn may_come(&self, message: &Message) -> bool {
        let is_tick = matches!(message, Message::Tick);
        if self.opened.is_some() {
            is_tick || matches!(message, Message::Store(store::Message::Read(..)))
        } else if self.deciding.is_some() {
            use store::Message::{Failed, Flushed, LogStuck};
            let is_answer = matches!(message, Message::Store(Flushed(_) | Failed(..) | LogStuck(_)));
            is_tick || is_answer || matches!(message, Message::Done(Done(Came::Written(_))))
        } else {
            true
        }
    }

    pub(crate) fn hear(&mut self, message: Message) {
        match message {
            Message::Submit { sender, number, mut wish } => {
                self.undo_here(sender, &mut wish);
                self.hear_submit(sender, number, wish);
            }
            Message::AskFor { sender, ticket, wish } => self.hear_ask(sender, ticket, wish),
            Message::PageOf { sender, name } => self.names.push((sender, name)),
            Message::PageOfBlock { sender, id } => self.ids.push((sender, id)),
            Message::NameOf { sender, page } => {
                self.out.news.push((sender, News::Named { name: self.name(page), page }));
            }
            Message::Listen { sender, pages } => self.listen(sender, pages),
            Message::Given { sender } => self.senders.is_given(sender),
            Message::LastNumber { sender, request, number } => self.hear_last_number(sender, request, number),
            Message::Without { sender } => self.waits_for_no_window(sender),
            Message::CallOff(answers) => self.calls_off_asked(answers),
            Message::IsOver(cause) => self.is_over(cause),
            Message::Gone { sender } => {
                self.senders.gone(sender);
                self.asks_no_more(sender);
                self.has_said_the_last(sender, None);
                self.brings_no_more(sender);
                self.calls_off_plugin(sender);
            }
            Message::GoesWithout { sender, files } => self.still_come.extend(files.iter().map(|n| (sender, *n))),
            Message::Brought { sender, number, file } => {
                if self.still_come.remove(&(sender, number)) || self.senders.done(sender).is_some() {
                    self.brought.insert((sender, number), file);
                    if self.comes_for_nothing(sender, number) {
                        self.came_for_nothing(sender, &[number]);
                    }
                }
            }
            Message::Missed { sender, file } => self.is_missed(sender, &file),
            Message::Approves(folder) => {
                self.approved = Some(folder);
                self.out.touched.push(Touched::Any); // what lies there was as good as missing
            }
            Message::Hurry => self.hurry(),
            Message::KeptTexts { sender } => self.wants_kept(sender),
            Message::Slip { sender, to } => self.hear_slip(sender, to),
            Message::Backups { sender } => self.wants_backups(sender),
            Message::Shelves { sender, without } => self.wants_shelves(sender, without),
            Message::LeaveRestoreCut => self.leaves_restore_cut(),
            Message::LeaveFirstCopy => self.store.strike_copy(),
            Message::WouldDelete { sender, page } => self.would_delete(sender, page),
            Message::WouldRestore { sender, backup } => self.wants_to_weigh(sender, backup),
            Message::OldTexts { sender, page } => self.wants_old_texts(sender, page),
            Message::OldText { sender, page, from } => self.wants_old_text(sender, page, from),
            Message::LooksNoMore { sender } => self.looks_no_more(sender),
            Message::LookedBack(page) => self.words_are_known(Some(page)),
            Message::Empty { sender, page } => self.empties(sender, page),
            Message::KeepBackups(so_many) => self.backups.keep = so_many,
            Message::Forget { text } => self.forget(text),
            Message::Trash { sender } => self.trash.lists.push((self.store.trash(), sender)),
            Message::FromTrash { sender, name } => self.puts_back_file(sender, name),
            Message::Copied => self.clipboard_is_replaced(),
            Message::Begun(days) => self.hear_begun(days),
            Message::Reread { sender } => self.reads_again(sender),
            Message::InFront { sender, front } => self.in_front(sender, front),
            Message::Store(message) => self.hear_store(message),
            Message::Done(Done(came)) => match came {
                Came::Read(read) => self.first_read(*read),
                Came::Written(pages) => self.hear_written(pages),
                Came::TakenIn(taken) => self.hear_taken_in(*taken),
                Came::Sought(asked, found) => self.hear_uses(asked, found),
                Came::Brought(asked, brought) => self.hear_brought(asked, brought),
                Came::AreBack(asked, are_back) => self.hear_are_back(asked, are_back),
                Came::Compared(asked, compared) => self.hear_compared(asked, compared),
                Came::Broke(sighting) => {
                    if let Some(page) = self.waits_for(&sighting) {
                        self.is_not_taken_in(page, &sighting, breaks_tine());
                    }
                }
            },
            Message::Tick => {}
            Message::Close { patience } => self.end(self.now() + patience),
            Message::Undelete { page } => self.undeletes(page),
        }
    }

    fn hear_store(&mut self, message: store::Message) {
        use store::Message::*;
        match message {
            Flushed(ticket) => {
                self.flushed(ticket);
                self.cut_is_handed_on(ticket, true);
            }
            Failed(ticket, why) if self.hear_emptied(ticket, Some(&why)) => {}
            Emptied(ticket) => {
                self.hear_emptied(ticket, None);
            }
            Failed(ticket, why) => {
                self.hear_void(ticket, &[]);
                self.failed(ticket, &why);
                self.cut_is_handed_on(ticket, false);
            }
            LogStuck(why) => self.is_stuck(why),
            Looked(ticket, answers) => {
                self.hear_reread(ticket, &answers);
                self.hear_look(ticket, answers);
            }
            Read(path, holds) => self.hear_read(&path, holds),
            Changed(sightings) => sightings.into_iter().for_each(|s| self.see(s)),
            Listed { came, went, touched } => {
                let all = came.iter().chain(&went).chain(&touched);
                self.out.touched.extend(all.map(|path| Touched::File(path.as_str().into())));
                self.hear_list(came, &went);
            }
            Finished(path, number, new) if is_settings_file(&path) => {
                self.settings_file.finished(number);
                new.into_iter().for_each(|s| self.see(s));
            }
            Late(path, number, why) if is_settings_file(&path) => self.settings_file.late(number, why.detail),
            Finished(path, number, new) if is_styles(&path) => {
                self.styles_are_saved(number);
                new.into_iter().for_each(|s| self.see(s));
            }
            Late(path, number, why) if is_styles(&path) => self.styles_are_late(number, &why.detail),
            Finished(path, number, new) => {
                let now = self.now();
                self.with_sheet(&path, |sheet| sheet.finished(number, now));
                new.into_iter().for_each(|s| self.see(s));
            }
            Late(path, _, why) => self.with_sheet(&path, |sheet| sheet.late(why)),
            BackupHolds(ticket, missing) => self.hear_backup_holds(ticket, missing),
            BackedUp(ticket, made) => self.hear_backup(ticket, made),
            Backups(ticket, all) => self.hear_backups(ticket, all),
            BackupRead(ticket, read) => self.hear_backup_read(ticket, read),
            Shelves(ticket, all) => self.hear_shelves(ticket, all),
            InBackups(ticket, all) => self.hear_in_backups(ticket, all),
            Versions(ticket, all) => self.hear_versions(ticket, all),
            TookBack(ticket, all) => self.hear_took_back(ticket, all),
            VersionRead(ticket, read) => self.hear_version_read(ticket, read),
            FilesReplaced(ticket, replaced) => self.hear_replaced(ticket, replaced),
            Void(ticket, numbers) => self.hear_void(ticket, &numbers),
            KeptTexts(ticket, texts) => self.hear_kept(ticket, texts),
            Trash(ticket, listed) if self.hear_looked_for(ticket, &listed) => {}
            Trash(ticket, listed) => self.hear_trash(ticket, listed),
            PutBack(ticket, back) if self.hear_wanted_back(ticket, &back) => {}
            PutBack(ticket, back) => self.hear_from_trash(ticket, back),
            Discarded(ticket, discarded) => self.hear_discarded(ticket, discarded),
            Replaced => self.is_replaced = true,
            LogDamaged(folder) => {
                self.log_damaged = Some(folder.display().to_string());
                self.tells_of_the_damage();
            }
            HistoryLate(why) => {
                self.tell_all(why.into_iter().map(|why| Told::NoHistory { why: why.detail }).collect());
            }
            FirstCopy(stands) => self.hear_first_copy(stands),
            NoNotices => self.watch.by_looking = true,
            Broken => panic!("a thread of the store has broken down"),
            Added(ticket, added) => self.hear_added(ticket, added),
            // Nobody asks for these yet.
            History(..) => {}
            Forgotten(_) | Waiting(_) | Quiet | Closed => {}
        }
    }

    fn with_sheet(&mut self, path: &FilePath, change: impl FnOnce(&mut Sheet)) {
        let Some(page) = self.paths.get(path).copied() else { return };
        if let Some(sheet) = self.sheets.get_mut(&page) {
            change(sheet);
        }
        self.count(page);
    }

    /// Does everything that can go on now, and says when it wants to be asked again.
    fn finish(&mut self) -> Out {
        let mut rounds = 0;
        loop {
            rounds += 1;
            debug_assert!(rounds < 10_000, "it goes on without an end; what waits: {:?}", self.acts_that_wait());
            while let Some(message) = self.later.pop_front_if(|_| self.opened.is_none() && self.deciding.is_none()) {
                self.hear(message);
            }
            if self.opened.is_none() {
                self.tell_renamed();
                self.tell_steps_gone();
                self.answer_names();
                self.answer_ids();
                self.take_in_next();
                self.begins_today();
                let went_on = self.go_on();
                self.log_what_is_due();
                if went_on || (!self.later.is_empty() && self.deciding.is_none()) {
                    continue;
                }
            }
            break;
        }
        self.look_after();
        self.out.wake = self.next_time();
        std::mem::take(&mut self.out)
    }

    /// What only the time brings.
    fn look_after(&mut self) {
        let now = self.now();
        let again: Vec<FilePath> = self.watch.read_again.extract_if(.., |r| r.0 <= now).map(|r| r.1).collect();
        if !again.is_empty() {
            self.store.read(&again);
        }
        if self.looks_itself() && now >= self.watch.last_look + LOOKS {
            self.look_everywhere();
        }
        self.tells_what_was_reread();
        self.tell_in_files();
        self.tell_unsaved();
        self.asks_the_history();
        self.tell_what_went();
        self.tells_of_the_cut_before();
        self.shows_old_texts_anew();
        self.empties_what_is_saved();
        self.lets_unused_go();
        self.tell_late_settings();
        self.backs_up();
        self.forget_what_is_back();
        self.forgets_old_slips();
        self.tells_what_has_begun();
        self.end_if_done();
    }

    fn looks_itself(&self) -> bool {
        self.watch.by_looking && self.senders.has_window_in_front()
    }

    fn next_time(&self) -> Option<Duration> {
        let look = self.looks_itself().then(|| self.watch.last_look + LOOKS);
        let read = self.watch.read_again.iter().map(|r| r.0).min();
        let end = self.ending.filter(|until| *until > self.now()); // later it depends on the log alone
        let own = [self.next_entry(), self.next_wish(), self.next_word(), end, self.next_late_settings()];
        [look, read, self.next_reread(), self.next_backup(), self.next_day()]
            .into_iter()
            .chain(own)
            .flatten()
            .min()
            .map(|t| t.max(self.now()))
    }

    fn in_front(&mut self, sender: Sender, front: bool) {
        if let Some(window) = self.senders.get(sender) {
            window.is_at_the_back = !front;
        }
        if front {
            self.look_everywhere();
        } else {
            self.line.is_urgent = true; // N13
        }
    }

    fn look_everywhere(&mut self) {
        let first = self.looks_at_all();
        self.store.look_everywhere(&first);
    }

    /// Whatever makes the store look at all files says so here, and learns which are shown, and so come first.
    pub(crate) fn looks_at_all(&mut self) -> Vec<FilePath> {
        self.out.touched.push(Touched::Any);
        self.watch.last_look = self.now();
        let shown = self.senders.shown();
        shown.iter().filter_map(|p| self.sheets.get(p)?.path.clone()).collect()
    }

    // --- the end

    /// Nothing that was typed can get lost any more.
    fn is_logged(&self) -> bool {
        self.line.is_free()
            && self.line.kept.is_empty()
            && self.sheets.values().all(|s| s.changed.is_none() && s.taking.is_empty())
            && !self.settings_file.waits_for_log()
    }

    /// A deletion that the drive refuses is none of these pages: no text hangs on it (Q72).
    pub fn at_the_end(&self) -> AtTheEnd {
        let pages = self.unsaved(Duration::ZERO).into_iter().filter(|p| !p.may_come_back).collect();
        AtTheEnd {
            pages,
            to_keep: self.to_keep().cloned().collect(),
            why_not: self.line.refused.clone().unwrap_or_default(),
            owes_settings: self.settings_file.owes(),
            is_logged: self.is_logged(),
            cannot_log: self.cannot_log(),
        }
    }

    fn end(&mut self, until: Duration) {
        self.ending = Some(until);
        self.calls_off_what_waits();
        self.hurry(); // no window is waited for before that (N13)
        self.last_words = Some(self.ask_windows(None));
    }

    /// Everything goes into the log and the files without a pause.
    pub(crate) fn hurry(&mut self) {
        self.line.is_urgent = true;
        self.line.is_hurried = true;
        self.store.hurry(None);
    }

    fn end_if_done(&mut self) {
        let Some(until) = self.ending else { return };
        self.line.is_urgent = true;
        let is_deciding = self.deciding.is_some() || !self.striking.is_empty();
        if self.windows_owe_an_answer() || !self.waiting.is_empty() || is_deciding {
            return;
        }
        let is_logged = self.is_logged();
        let is_saved = self.owing.is_empty()
            && !self.settings_file.owes()
            && self.saving_styles.is_empty()
            && self.to_keep().next().is_none();
        let is_late = self.now() >= until;
        if is_saved && !is_late && self.are_on_their_way() {
            return;
        }
        // the user has been asked and ends all the same (`at_the_end`), or nobody can be asked
        let has_no_log = is_late && (self.line.is_stuck || !is_logged && self.cannot_log());
        if is_logged && (is_saved || is_late) || has_no_log {
            if !has_no_log && !self.hands_on_the_cut() {
                return;
            }
            self.ending = None;
            let left = || AtTheEnd { pages: self.unsaved(Duration::ZERO), ..self.at_the_end() };
            self.out.closed = Some(if is_saved { Closed::Saved } else { Closed::StillUnsaved(left()) });
        }
    }
}

/// A page as it was at some moment, as its whole file.
pub(crate) fn as_file(page: &Page, look: &page::Look) -> Option<String> {
    if page.file.is_none() && !has_text(page) {
        return Some(String::new()); // it was deleted, or never begun
    }
    let mut closing = Stamps::of(0); // these letters stand on no page
    let written = tried(|| page::write(page, look, &mut closing))?.ok()?;
    String::from_utf8(written.bytes).ok()
}
