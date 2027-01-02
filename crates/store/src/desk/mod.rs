//! What the store knows, and what is to be done next. No call to the system is made here: the lanes (`lanes.rs`) ask for
//! a job, do it, and tell what came of it. Here: what is known, what the caller asks for, and what is owed; for each
//! kind of lane there is a file of its own.

mod beside;
mod copying;
mod files;
mod known;
mod logbook;
mod looks;

pub(crate) use beside::{Adding, BackupJob, Emptying, FileWish, SlowJob, ToSort, UpTo};
pub(crate) use copying::CopyJob;
pub(crate) use known::{Whose, loosely};

use crate::errand::{Step, Work};
use crate::eyes::Ask;
use crate::graph::Stamp;
use crate::line::{AsideLine, Line, OwedLine, SeenLine};
use crate::text::Was;
use crate::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

/// Milliseconds on the clock that never jumps; below zero for what was before the graph was opened.
pub(crate) type Moment = i64;

const SECOND: Moment = 1000;
/// D10: after the last change; after the first one.
const PAUSE: Moment = SECOND / 2;
const LONGEST_PAUSE: Moment = 5 * SECOND;
const LONGEST_RETRY: Moment = 30 * SECOND;
/// D3 and D9.
const STANDS_STILL: Moment = 5 * SECOND;
/// D9: also of a file that never does.
const LONGEST_WAIT: Moment = 15 * SECOND;
/// D12: quiet for so long; or, without quiet, after so long.
const QUIET: Moment = SECOND / 10;
const LONGEST_UNREST: Moment = SECOND;
/// The history is sorted when the start is over; but if so many logs wait for it, as after many short lives, at once.
const LEISURE: Moment = 20 * SECOND;
const PILE: usize = 16;
/// When nothing is to be done; every change rings the bell.
const NEVER: Moment = 3600 * SECOND;
/// Files looked at in one go: what is found together is told together (T13).
const AT_ONCE: usize = 1000;
/// Files read in one go where each is read whole, so that neither another look nor a save waits long.
const READ_AT_ONCE: usize = 32;

/// What a lane does next.
pub(crate) enum Next<Job> {
    Do(Job),
    /// Nothing until the bell rings, or for so many milliseconds.
    Wait(Moment),
    End,
}

pub(crate) struct Desk {
    post: Box<dyn Fn(Message) + Send>,
    /// The number of the log this process began under, and how many numbers it has given.
    session: u32,
    count: u32,
    tickets: u64,

    files: known::Files,
    /// Those with something owed.
    owing: BTreeSet<FilePath>,
    /// The errands of each entry that are not done.
    acts: BTreeMap<Number, BTreeSet<Number>>,
    sightings: BTreeMap<SightingId, (FilePath, SeenLine, Found)>,
    asides: Vec<Aside>,
    /// What lies under these numbers has no meaning any more.
    drops: Vec<Number>,

    orders: VecDeque<Order>,
    lines: Vec<(u64, Line)>,
    line_answers: BTreeMap<u64, Result<(), Why>>,
    /// The highest number this process has given to a log file (D1).
    highest_log: u32,
    /// Oldest first, with the time of their youngest entry; the last one is written to.
    logs: Vec<(u32, Moment)>,
    /// A log is given up so long after its youngest entry (D11).
    young: Moment,
    /// After a failure, not before.
    give_up_from: Moment,
    to_sort: ToSort,
    /// Those that wait until nothing is owed for these pages.
    emptying: Vec<Emptying>,
    /// `Entry::moved`, as long as the first file is owed something or was swapped out.
    moved: Vec<(FilePath, FilePath)>,
    /// There is a log that takes lines. Without one only `loose` saves (M4).
    has_log: bool,
    /// No file of the graph is changed before (D1).
    may_write_from: Moment,
    /// Why no new log can be begun, and when to try again.
    stuck: Option<(Why, Moment)>,
    /// What was last saved without the log, until that knows it.
    loosely_saved: BTreeMap<FilePath, Arc<[u8]>>,
    /// What others had written there before, and nobody could log.
    loosely_replaced: Vec<(FilePath, Arc<[u8]>)>,
    /// Errands that somebody wants struck out, until that is answered.
    striking: Vec<(Ticket, Vec<Number>)>,

    dirty: BTreeMap<FilePath, Unrest>,
    looks: VecDeque<Looking>,
    /// They begin when the graph has been listed anew, and go on with all files that were ever read.
    rereads: Vec<Looking>,
    reads: VecDeque<FilePath>,
    unexplored: BTreeMap<String, Moment>,
    is_exploring: bool,
    notices: u64,

    /// The copy of the whole folder before the first write, as long as there is something to do or to say about it.
    copying: Option<copying::Copying>,
    adding: VecDeque<Adding>,
    slow: VecDeque<SlowJob>,
    /// What waits until all logs that were given up are in the history.
    after_sorting: VecDeque<SlowJob>,

    /// D1: another process has taken over.
    replaced: bool,
    /// The drive tells of every change.
    has_notices: bool,
    closing: bool,
    lanes: usize,
    /// `Quiet` was sent, and nothing was owed since.
    quiet: bool,
}

/// What is known of one file.
struct File {
    /// What it held when last seen, or since we wrote it.
    was: Was,
    stamp: Option<Stamp>,
    /// The caller has its text, so changes are told.
    asked: bool,
    wants_read: bool,
    /// On the drive, as far as was told.
    listed: bool,
    owed: Vec<Owed>,
    /// Since when it lacks something.
    lacks_since: Moment,
    trouble: Option<Trouble>,
    /// A lane has it in hand.
    busy: bool,
    /// Changed in its place, and not taken in yet.
    sighted: Option<SightingId>,
    less: Option<Less>,
    /// Another program wrote it last (M5).
    may_be_unflushed: bool,
    /// A notice has come since the last look began, however short that was ago.
    noticed: bool,
    /// A notice has named it: what stands there is read, though its length and time may say that nothing has changed.
    named: bool,
    /// More than the last errand that stands in the log is on its way from the caller.
    goes_on: bool,
}

/// D9: a file that holds less than before, and may be only half of what is on its way.
struct Less {
    holds: Was,
    first: Moment,
    /// Then it is believed, if nothing changes.
    until: Moment,
}

struct Owed {
    number: Number,
    act: Number,
    errand: Errand,
    note: Arc<[u8]>,
    since: Moment,
    /// Without the pause of D10.
    hurry: bool,
    /// A try has failed, or was cut off by a crash: nobody knows how far it came.
    begun: bool,
    /// Something may lie under its number.
    left_behind: bool,
    /// What lies there is another program's (`Carried::WrittenInto`). It is one of the `asides`, and until that is over
    /// the errand waits.
    is_theirs: bool,
    /// That it was, and is taken in; it lies there still.
    taken_in: Option<Was>,
    /// *tried* stands in the log.
    tried: bool,
    loose: bool,
}

struct Trouble {
    why: Option<Why>,
    again: Moment,
    tries: u32,
}

/// Notices about a file, the first and the last.
struct Unrest {
    first: Moment,
    last: Moment,
}

/// What was swapped out, or moved to the trash: some program may still write into it (D3).
struct Aside {
    number: Number,
    path: Option<FilePath>,
    in_trash: bool,
    /// All that it held and that is no news: what was to come out, and what an entry has taken in.
    known: Vec<Was>,
    /// What it held at the last look.
    last: Option<Was>,
    /// Less than expected, and not told yet (D9).
    less: bool,
    sighting: Option<SightingId>,
    due: Moment,
    busy: bool,
    /// It came out while the log took nothing, so this may be the only place of its text: it stays until a log has it (D10).
    /// If Tine dies before, no log knows its number, and it goes to the kept texts.
    unlogged: bool,
}

pub(crate) enum Order {
    Entry {
        ticket: Option<Ticket>,
        entry: Box<Entry>,
        numbers: Vec<Number>,
        drops: Vec<Number>,
        doubtful: bool,
    },
    Void {
        ticket: Ticket,
        asked: Vec<Number>,
        struck: Vec<Number>,
        doubtful: bool,
    },
    Kept(Ticket),
    Forget(Ticket, KeptId),
    /// These pages have other names now: the old and the new ones, all at the same moment.
    Renamed(Vec<(String, String)>),
    Address(String),
    /// It has stood in this file, and the log does not know it. `aside`: it lies under this number, which can go then.
    Stood {
        path: FilePath,
        text: Arc<[u8]>,
        by: StoodBy,
    },
}

/// Whose text it is, and where it waits as long as the log does not say it.
#[derive(Clone, Copy)]
pub(crate) enum StoodBy {
    /// `Desk::loosely_saved`.
    Tine,
    /// `Desk::loosely_replaced`.
    Others,
    /// It lies aside under this number.
    Aside(Number),
}

pub(crate) enum LogJob {
    /// The lines are of other lanes, which wait for them.
    Write {
        lines: Vec<(u64, Line)>,
        orders: Vec<Order>,
    },
    /// A new log, as there is none, or the last one is full.
    Begin,
    GiveUp {
        up_to: u32,
    },
    /// So that it is done even if this process ends before.
    NoteEmptying(Emptying),
    /// A new log, and whatever else is remembered goes: all of it, or of this page.
    Empty(Emptying, UpTo),
}

/// What has become of an order that was to be logged.
#[derive(Clone)]
pub(crate) enum Fate {
    Stands,
    Fails(Why),
    /// It may stand in the log that was left. It is tried again until a new log says what is true.
    Unknown(Why),
}

pub(crate) enum FileJob {
    CarryOut(Work),
    TakeBack(Work),
    LookAside(Number, Option<FilePath>, bool),
    Drop(Vec<Number>),
}

pub(crate) enum EyeJob {
    Look { files: Vec<Ask>, answers: Option<Looking> },
    Explore(Vec<String>),
}

pub(crate) struct Looking {
    ticket: Ticket,
    todo: VecDeque<FilePath>,
    done: Vec<(FilePath, Look)>,
}

impl Default for File {
    fn default() -> File {
        File {
            was: Was::of(&None),
            stamp: None,
            asked: false,
            wants_read: false,
            listed: false,
            owed: vec![],
            lacks_since: 0,
            trouble: None,
            busy: false,
            sighted: None,
            less: None,
            may_be_unflushed: false,
            noticed: false,
            named: false,
            goes_on: false,
        }
    }
}

impl File {
    /// Something of ours is under way with it that is not finished: what it holds may be our own doing.
    fn is_begun(&self) -> bool {
        self.owed.iter().any(|o| o.begun)
    }

    /// The caller knows a text of it, or we owe it one.
    fn has_text(&self) -> bool {
        self.asked && self.was.print.is_some() || self.owed.iter().any(|o| o.errand.to.is_some())
    }

    /// As far as we know there is a file; what one holds that nobody has asked for only the folder's listing says.
    fn stands(&self) -> bool {
        self.has_text() || self.listed && !self.asked
    }

    fn waits_for_theirs(&self) -> bool {
        self.owed.iter().any(|o| o.is_theirs)
    }
}

impl Aside {
    fn new(number: Number, path: Option<FilePath>, in_trash: bool, known: Vec<Was>, due: Moment) -> Aside {
        Aside {
            number,
            path,
            in_trash,
            known,
            last: None,
            less: false,
            sighting: None,
            due,
            busy: false,
            unlogged: false,
        }
    }
}

impl Order {
    /// Something of it goes into the log.
    pub(crate) fn has_line(&self) -> bool {
        match self {
            Order::Entry { entry, .. } => {
                let Entry { note, answers, seen, taken_in, errands, moved, .. } = &**entry;
                let is_nothing = seen.is_empty() && taken_in.is_empty() && errands.is_empty() && moved.is_empty();
                !(note.is_empty() && answers.is_empty() && is_nothing)
            }
            Order::Void { struck, .. } => !struck.is_empty(),
            Order::Stood { .. } => true,
            _ => false,
        }
    }

    pub(crate) fn is_doubtful(&self) -> bool {
        matches!(self, Order::Entry { doubtful: true, .. } | Order::Void { doubtful: true, .. })
    }
}

/// What a graph's logs and folders said when it was opened.
#[derive(Default)]
pub(crate) struct Start {
    pub(crate) session: u32,
    /// When the new log's name was made: a writer before sees it, but may be at its last call.
    pub(crate) named_at: Moment,
    /// Numbers given already.
    pub(crate) count: u32,
    pub(crate) files: Vec<FilePath>,
    /// Folders that would not be read.
    pub(crate) closed: Vec<String>,
    pub(crate) owed: Vec<(OwedLine, Moment)>,
    /// What each file held when it was last known.
    pub(crate) last: BTreeMap<FilePath, Held>,
    pub(crate) logs: Vec<(u32, Moment)>,
    /// Given up, and not in the history yet.
    pub(crate) past: Vec<u32>,
    /// `Sizes::young`
    pub(crate) young: Duration,
    pub(crate) asides: Vec<AsideLine>,
    pub(crate) moved: Vec<(FilePath, FilePath)>,
    /// What a process before was asked to empty and has not.
    pub(crate) emptying: Vec<Emptying>,
    /// What lies in the folder for temporary files.
    pub(crate) temps: Vec<Number>,
    pub(crate) lanes: usize,
    pub(crate) copying: Option<crate::drawer::Stage>,
    pub(crate) has_notices: bool,
}

impl Start {
    /// What was last known of files that are not there any more. Of what lies in a closed folder nothing is known.
    pub(crate) fn gone(&self) -> Vec<(FilePath, Arc<[u8]>)> {
        let there: BTreeSet<&FilePath> = self.files.iter().chain(self.owed.iter().map(|(o, _)| &o.path)).collect();
        let is_closed = |path: &FilePath| self.closed.iter().any(|f| Path::new(path.as_str()).starts_with(f));
        let is_gone = |path: &FilePath| !there.contains(path) && !is_closed(path);
        let last = self.last.iter().filter(|(path, _)| is_gone(path));
        last.filter_map(|(path, held)| Some((path.clone(), held.clone()?))).collect()
    }
}

impl Desk {
    pub(crate) fn new(start: Start, now: Moment, post: Box<dyn Fn(Message) + Send>) -> Desk {
        let mut desk = Desk {
            post,
            session: start.session,
            count: start.count,
            tickets: 0,
            files: known::Files::default(),
            owing: BTreeSet::new(),
            acts: BTreeMap::new(),
            sightings: BTreeMap::new(),
            asides: vec![],
            drops: vec![],
            orders: VecDeque::new(),
            lines: vec![],
            line_answers: BTreeMap::new(),
            highest_log: start.session,
            logs: start.logs,
            young: start.young.as_millis().try_into().unwrap_or(Moment::MAX),
            give_up_from: Moment::MIN,
            to_sort: ToSort { past: start.past, from: now + LEISURE, why: None },
            has_log: false,
            may_write_from: start.named_at + SECOND,
            stuck: None,
            loosely_saved: BTreeMap::new(),
            loosely_replaced: vec![],
            striking: vec![],
            dirty: BTreeMap::new(),
            looks: VecDeque::new(),
            reads: VecDeque::new(),
            unexplored: start.closed.into_iter().map(|folder| (folder, now + LONGEST_RETRY)).collect(),
            is_exploring: false,
            rereads: vec![],
            notices: 0,
            copying: start.copying.map(copying::Copying::from),
            adding: VecDeque::new(),
            emptying: start.emptying,
            moved: start.moved,
            slow: VecDeque::new(),
            after_sorting: VecDeque::new(),
            replaced: false,
            has_notices: start.has_notices,
            closing: false,
            lanes: start.lanes,
            quiet: start.owed.is_empty(),
        };
        for path in start.files {
            desk.files.of(&path).listed = true;
        }
        for (path, held) in &start.last {
            let file = desk.files.of(path);
            (file.was, file.may_be_unflushed) = (Was::of(held), true); // the last run may have found it so
        }
        for (line, since) in start.owed {
            let is_theirs = start.asides.iter().any(|a| a.number == line.number && start.temps.contains(&a.number));
            let begun = start.temps.contains(&line.number) || line.tried || line.to.is_none();
            let OwedLine { number, act, path, from, to, note, tried, .. } = line;
            let file = desk.files.of(&path);
            file.asked = true;
            if file.owed.is_empty() {
                (file.was, file.may_be_unflushed) = (Was::of(&from), true);
            }
            let errand = Errand { path, from, to };
            let (hurry, left_behind, loose) = (true, begun && !is_theirs, false);
            let taken_in = None;
            desk.owe(Owed {
                number,
                act,
                errand,
                note,
                since,
                hurry,
                begun,
                left_behind,
                is_theirs,
                taken_in,
                tried,
                loose,
            });
        }
        // A copy that was on its way into the trash: the errand itself holds the text, or it has arrived there.
        let is_copy = |n: &Number| {
            start.asides.iter().any(|a| a.number == *n && a.in_trash)
                || desk
                    .owing
                    .iter()
                    .flat_map(|path| &desk.files[path].owed)
                    .any(|o| o.number == *n && o.errand.to.is_none())
        };
        let copies: Vec<Number> = start.temps.iter().copied().filter(is_copy).collect();
        desk.drops.extend(copies);
        let is_known =
            |n| desk.acts.values().any(|numbers| numbers.contains(&n)) || start.asides.iter().any(|a| a.number == n);
        let strangers = start.temps.iter().filter(|n| !is_known(**n)).map(|n| Aside::new(*n, None, false, vec![], now));
        let strangers: Vec<Aside> = strangers.collect();
        let known = start.asides.into_iter().filter(|a| a.in_trash || start.temps.contains(&a.number));
        desk.asides = known.map(|a| Aside::new(a.number, Some(a.path), a.in_trash, a.known, now)).collect();
        desk.asides.extend(strangers);
        desk
    }

    pub(crate) fn post(&self, message: Message) {
        (self.post)(message);
    }

    fn ticket(&mut self) -> Ticket {
        self.tickets += 1;
        Ticket(self.tickets)
    }

    pub(crate) fn number(&mut self) -> Number {
        self.count += 1;
        Number { log: self.session, count: self.count }
    }

    fn file(&mut self, path: &FilePath) -> &mut File {
        self.files.of(path)
    }

    // ---- What the caller asks for

    pub(crate) fn log(&mut self, entry: Entry) -> Logging {
        let ticket = self.ticket();
        let errands: Vec<Number> = entry.errands.iter().map(|_| self.number()).collect();
        let numbers = errands.clone();
        self.order(Order::Entry {
            ticket: Some(ticket),
            entry: Box::new(entry),
            numbers,
            drops: vec![],
            doubtful: false,
        });
        Logging { ticket, errands }
    }

    fn order(&mut self, order: Order) {
        self.quiet = false;
        self.orders.push_back(order);
    }

    pub(crate) fn void(&mut self, errands: &[Number]) -> Ticket {
        let ticket = self.ticket();
        self.striking.push((ticket, errands.into()));
        self.order(Order::Void { ticket, asked: errands.into(), struck: vec![], doubtful: false });
        ticket
    }

    fn paths_of(&self, errands: &[Number]) -> Vec<FilePath> {
        let has = |path: &&FilePath| self.files[*path].owed.iter().any(|o| errands.contains(&o.number));
        self.owing.iter().filter(has).cloned().collect()
    }

    pub(crate) fn loose(&mut self, errand: Errand, now: Moment) -> Number {
        let number = self.number();
        if let Some(id) = self.file(&errand.path).sighted.take() {
            let text = self.sightings.remove(&id).and_then(|(_, seen, _)| seen.holds);
            self.is_replaced_loosely(&errand.path, text);
            self.end_owed(&errand.path, Number { log: u32::MAX, count: 0 });
        }
        if self.file(&errand.path).owed.is_empty() {
            self.is_replaced_loosely(&errand.path, errand.from.clone());
        }
        let note = Arc::from([]);
        let (hurry, begun, left_behind, is_theirs, tried, loose) = (true, false, false, false, false, true);
        self.owe(Owed {
            number,
            act: number,
            errand,
            note,
            since: now,
            hurry,
            begun,
            left_behind,
            is_theirs,
            taken_in: None,
            tried,
            loose,
        });
        number
    }

    /// No entry says that this stood there. What Tine wrote there itself is known.
    fn is_replaced_loosely(&mut self, path: &FilePath, text: Held) {
        let Some(text) = text.filter(|text| self.loosely_saved.get(path) != Some(text)) else { return };
        let is_said = self.loosely_replaced.iter().rfind(|(of, _)| of == path).is_some_and(|(_, last)| *last == text);
        if !is_said {
            self.loosely_replaced.push((path.clone(), text));
        }
    }

    pub(crate) fn hurry(&mut self, files: Option<&[FilePath]>) {
        let these: Vec<FilePath> = files.map_or_else(|| self.owing.iter().cloned().collect(), <[FilePath]>::to_vec);
        for path in these {
            self.file(&path).owed.iter_mut().for_each(|o| o.hurry = true);
        }
    }

    /// Answers whether a file may be due now that was not before. A path that is not known stays so: this is only a hint.
    pub(crate) fn goes_on(&mut self, files: &[&FilePath], goes_on: bool) -> bool {
        let mut is_news = false;
        for path in files {
            let Some(file) = self.files.get_mut(path) else { continue };
            is_news |= std::mem::replace(&mut file.goes_on, goes_on) && !goes_on;
        }
        is_news
    }

    pub(crate) fn look(&mut self, files: &[FilePath]) -> Ticket {
        let ticket = self.ticket();
        self.looks.push_back(Looking { ticket, todo: files.to_vec().into(), done: vec![] });
        ticket
    }

    pub(crate) fn reread(&mut self, first: &[FilePath], now: Moment) -> Ticket {
        let ticket = self.ticket();
        self.rereads.push(Looking { ticket, todo: first.to_vec().into(), done: vec![] });
        self.unexplored.insert(String::new(), now);
        ticket
    }

    pub(crate) fn changes_so_far(&self) -> Option<(u64, u32)> {
        let can_tell = self.has_notices && !self.replaced && !self.closing && self.owing.is_empty();
        can_tell.then_some((self.notices, self.count))
    }

    pub(crate) fn look_everywhere(&mut self, first: &[FilePath], now: Moment) {
        // Due since long ago, the first ones since longest.
        for (i, path) in first.iter().enumerate() {
            let at = now - NEVER + i as Moment;
            self.dirty.insert(path.clone(), Unrest { first: at, last: at });
            self.file(path).noticed = true;
        }
        self.unexplored.insert(String::new(), now);
    }

    pub(crate) fn read(&mut self, files: &[FilePath]) {
        for path in files {
            self.file(path).wants_read = true;
            self.reads.push_back(path.clone());
        }
    }

    pub(crate) fn kept(&mut self) -> Ticket {
        let ticket = self.ticket();
        self.order(Order::Kept(ticket));
        ticket
    }

    pub(crate) fn forget(&mut self, text: KeptId) -> Ticket {
        let ticket = self.ticket();
        self.order(Order::Forget(ticket, text));
        ticket
    }

    pub(crate) fn renamed(&mut self, names: &[(String, String)]) {
        self.order(Order::Renamed(names.into()));
    }

    pub(crate) fn set_address(&mut self, address: &str) {
        self.order(Order::Address(address.into()));
    }

    pub(crate) fn owed(&self, now: Moment) -> Vec<Debt> {
        let files = self.owing.iter().map(|path| &self.files[path]);
        let mut all: Vec<Debt> = files.flat_map(|file| file.owed.iter().map(move |o| debt(file, o, now))).collect();
        all.sort_by_key(|d| d.number);
        all
    }

    pub(crate) fn close(&mut self) {
        self.closing = true;
    }

    pub(crate) fn is_closing(&self) -> bool {
        self.closing
    }

    // ---- What is owed

    fn owe(&mut self, owed: Owed) {
        let path = owed.errand.path.clone();
        self.quiet = false;
        self.owing.insert(path.clone());
        self.acts.entry(owed.act).or_default().insert(owed.number);
        let file = self.file(&path);
        if file.owed.is_empty() {
            file.lacks_since = owed.since;
        }
        file.asked = true;
        file.owed.push(owed);
    }

    /// The errands of this file up to this one are done, struck out, or over because another program changed it.
    fn end_owed(&mut self, path: &FilePath, up_to: Number) {
        let file = self.files.of(path);
        let from = file.owed.first().map(|o| Was::of(&o.errand.from));
        for over in file.owed.extract_if(.., |o| o.number <= up_to) {
            if let Some(numbers) = self.acts.get_mut(&over.act) {
                numbers.remove(&over.number);
                if numbers.is_empty() {
                    self.acts.remove(&over.act);
                }
            }
            if over.left_behind {
                let known = over.taken_in.into_iter().chain(from.clone()).chain([Was::of(&over.errand.to)]).collect();
                let in_trash = over.errand.to.is_none();
                self.asides.push(Aside::new(over.number, Some(path.clone()), in_trash, known, Moment::MIN));
            }
        }
        if file.owed.is_empty() {
            self.owing.remove(path);
            file.trouble = None;
            if file.wants_read {
                self.look_again(path, 0);
            }
        }
    }

    /// The errands of a file that can be carried out in one go, from the oldest on (D4, D10).
    fn together<'a>(&self, file: &'a File) -> &'a [Owed] {
        let is_deletion = |file: &File| file.owed.first().is_some_and(|o| o.errand.to.is_none());
        // A deletion under another spelling may take away what we write. It need not be of the same act any more (M6).
        let waits = |o: &Owed| {
            self.acts.get(&o.act).is_some_and(|act| act.first() < Some(&o.number))
                || o.errand.to.is_some() && self.files.twins(&o.errand.path).any(|twin| is_deletion(&self.files[twin]))
        };
        let mut n = 0;
        for owed in &file.owed {
            let alone = n > 0 && (owed.errand.to.is_none() || file.owed[n - 1].errand.to.is_none());
            if alone || waits(owed) {
                break;
            }
            n += 1;
        }
        &file.owed[..n]
    }

    /// Is this what an errand leads to? The look must not say yes where the errand, when it is tried, finds something else:
    /// the two would take turns for ever.
    fn is_wanted(&self, file: &File, holds: &Held) -> bool {
        let together = self.together(file);
        let tried = if together.is_empty() { &file.owed } else { together };
        tried.iter().any(|o| o.errand.to == *holds)
    }

    /// When the errands of a file are to be carried out.
    fn due(&self, file: &File) -> Option<Moment> {
        if file.busy || file.less.is_some() || file.waits_for_theirs() || self.is_striking(file) {
            return None;
        }
        let together = self.together(file);
        let (first, last) = (together.first()?, together.last()?);
        // A deletion takes along what another program has changed: it is found in the trash (D3).
        if file.sighted.is_some() && last.errand.to.is_some() {
            return None;
        }
        if !self.has_log && !last.loose {
            return None;
        }
        if let Some(trouble) = &file.trouble {
            return Some(trouble.again);
        }
        // What comes joins it, if it can: else it would wait behind a save of the text before.
        let waits = file.goes_on && last.errand.to.is_some() && together.len() == file.owed.len();
        let longest = first.since + LONGEST_PAUSE;
        let paused = if waits { longest } else { longest.min(last.since + PAUSE) };
        Some(if together.iter().any(|o| o.hurry) { Moment::MIN } else { paused })
    }

    fn is_striking(&self, file: &File) -> bool {
        self.striking.iter().any(|(_, asked)| file.owed.iter().any(|o| asked.contains(&o.number)))
    }

    fn work(file: &File, owed: &[Owed]) -> Work {
        let step = |o: &Owed| Step {
            number: o.number,
            to: o.errand.to.clone(),
            begun: o.begun,
            tried: o.tried,
            taken_in: o.taken_in.clone(),
            loose: o.loose,
        };
        let first = &file.owed[0].errand;
        Work { path: first.path.clone(), from: first.from.clone(), steps: owed.iter().map(step).collect() }
    }
}

fn debt(file: &File, owed: &Owed, now: Moment) -> Debt {
    Debt {
        act: owed.act,
        number: owed.number,
        errand: owed.errand.clone(),
        note: owed.note.clone(),
        age: Duration::from_millis((now - file.lacks_since).max(0) as u64),
        why: file.trouble.as_ref().and_then(|t| t.why.clone()),
    }
}

fn read_only() -> Why {
    std::io::Error::from(std::io::ErrorKind::PermissionDenied).into()
}
