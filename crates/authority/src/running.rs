use crate::authority::as_file;
use crate::history::{Acted, Recording};
use crate::styles_file::StylesSaved;
use crate::{Answered, AtTheEnd, Authority, Changed, Closed, Message, Out, Snapshot, Standing, Time, Touched, Work};
use acts::{
    Answers, BackupId, Cause, Cursor, Expects, Given, Hello, KeptId, MayChange, News, OldText, Sender, What, Who, Wish,
};
use page::{Answer, Day, Moment, Settings};
use rules::{Page, PageId, Run};
use std::collections::HashMap;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use store::FilePath;
use store::outside::Own;

/// The user's own styles for a graph (chapter 17), by its way from there.
pub const STYLES: &str = "logseq/custom.css";

/// The authority with its thread. Every call returns at once; the answers come in the stream of the connection.
#[derive(Clone)]
pub struct Running {
    shared: Arc<Shared>,
    own: Own,
}

/// Which files the graph holds, each with a print of its bytes, in the order of their paths.
pub struct Inventory {
    /// Nothing has changed meanwhile, nothing could not be read, and nothing waits to be saved.
    pub stable: bool,
    pub files: Vec<(String, String)>,
}

impl Inventory {
    /// Could an inventory on any device name this path?
    pub fn includes(path: &str) -> bool {
        store::Inventory::includes(path)
    }
}

/// A part of a file, and what the whole was known by when it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub bytes: Vec<u8>,
    pub size: u64,
    pub time: SystemTime,
}

/// Why a graph could not be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotOpened {
    /// By the process at this address, if it is known.
    HeldBy(Option<String>),
    /// This drive cannot lock files (N5).
    NoLocks,
    /// The folder of the graph, and what the system says of it.
    Graph(String),
    /// Tine's own folder on this device.
    Drawer(String),
}

impl NotOpened {
    fn of(why: store::NotOpened) -> Self {
        match why {
            store::NotOpened::HeldBy(address) => NotOpened::HeldBy(address),
            store::NotOpened::NoLocks => NotOpened::NoLocks,
            store::NotOpened::Graph(why) => NotOpened::Graph(why.detail),
            store::NotOpened::Drawer(why) => NotOpened::Drawer(why.detail),
        }
    }
}

pub struct Connection {
    pub hello: Hello,
    pub news: Receiver<News>,
}

impl Connection {
    /// A wish made now by one who has no window: a command. (Those of a window come from `near`.)
    pub fn wish(&self, what: What, from: Who, expects: Expects) -> Wish {
        Self::wish_of(&self.hello, what, from, expects)
    }
    pub fn wish_of(hello: &Hello, what: What, from: Who, expects: Expects) -> Wish {
        let given = Given {
            time: Running::now(),
            stamps: Run::none_of(hello.writer),
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        Wish { what, given, from, because_of: None, expects, may_change: MayChange::Everything }
    }
}

impl Running {
    /// `drawers`: Tine's own folder on this device. `may_lack_lock`: only the app may open a graph where nothing can be
    /// locked (N5).
    pub fn open(graph: &Path, drawers: &Path, may_lack_lock: bool) -> Result<Self, NotOpened> {
        let (queue, came) = mpsc::channel();
        let (store, opened) = store::open(graph, drawers, may_lack_lock, queue.clone()).map_err(NotOpened::of)?;
        let (own, clock) = (store.own(), Instant::now());
        let (authority, first) = Authority::new(store, opened, time(clock));
        let shared = Arc::new(Shared {
            queue: Mutex::new(queue.clone()),
            graph: Mutex::new(Graph::Held(Box::new(authority))),
            news: Mutex::default(),
            watchers: Mutex::default(),
            days: Mutex::default(),
            of_files: Mutex::default(),
            closed: Mutex::default(),
            is_closed: Condvar::new(),
        });
        let worker = Worker {
            shared: shared.clone(),
            came,
            helpers: helpers(&shared, HELPERS),
            writer: helpers(&shared, 1),
            clock,
        };
        thread::spawn({
            let shared = shared.clone();
            move || shared.guards(|| worker.run(first))
        });
        Ok(Running { shared, own })
    }

    /// Where the doors keep what belongs to this graph on this device.
    pub fn own(&self) -> &Own {
        &self.own
    }

    /// By the clock of the device.
    pub fn now() -> Moment {
        let now = jiff::ZonedDateTime::now();
        let day = Day::new(now.year() as u16, now.month() as u8, now.day() as u8).expect("a day of the calendar");
        Moment { day, hour: now.hour() as u8, minute: now.minute() as u8, second: now.second() as u8 }
    }

    /// The same in UTC.
    pub fn now_in_utc() -> Moment {
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::UTC);
        let day = Day::new(now.year() as u16, now.month() as u8, now.day() as u8).expect("a day of the calendar");
        Moment { day, hour: now.hour() as u8, minute: now.minute() as u8, second: now.second() as u8 }
    }

    /// Of a time as the clock of the device shows it: the milliseconds since 1970.
    pub fn since_1970(at: Moment) -> i64 {
        let Moment { day, hour, minute, second } = at;
        let [hour, minute, second] = [hour, minute, second].map(|n| n as i8);
        let shown =
            jiff::civil::DateTime::new(day.year as i16, day.month as i8, day.day as i8, hour, minute, second, 0);
        let there = shown.ok().and_then(|at| at.to_zoned_datetime(jiff::tz::TimeZone::system()).ok());
        there.map_or(0, |at| at.timestamp().as_millisecond())
    }

    /// Where a command finds the process that has this graph open.
    pub fn set_address(&self, address: &str) {
        if let Graph::Held(authority) = &*lock(&self.shared.graph) {
            authority.store.set_address(address);
        }
    }

    /// A window, which has to answer `News::YourLast`. If the graph was let go already, the stream of news has ended.
    pub fn connect(&self) -> Connection {
        self.connects(Authority::connect)
    }
    pub fn connect_command(&self) -> Connection {
        self.connects(Authority::connect_command)
    }

    fn connects(&self, connect: fn(&mut Authority) -> Hello) -> Connection {
        let (tell, news) = mpsc::channel();
        let hello = match &mut *lock(&self.shared.graph) {
            Graph::Held(authority) => {
                let hello = connect(authority);
                lock(&self.shared.news).insert(hello.sender, tell);
                hello
            }
            Graph::LetGo(last, _) => Hello {
                sender: Sender { log: 0, count: 0 },
                writer: 1,
                settings: Settings::clone(&last.settings),
                renames: 0,
            },
        };
        Connection { hello, news }
    }

    /// The next wish in the row of this sender (T2).
    pub fn submit(&self, sender: Sender, number: u64, wish: Wish) {
        self.say(Message::Submit { sender, number, wish });
    }
    /// A wish outside the row: of a command, or a slow one. `News::InFiles` follows when the files hold it.
    pub fn ask_for(&self, sender: Sender, ticket: u64, wish: Wish) {
        self.say(Message::AskFor { sender, ticket, wish });
    }
    /// `News::Named` answers.
    pub fn page_of(&self, sender: Sender, name: String) {
        self.say(Message::PageOf { sender, name });
    }
    /// `News::Named` answers.
    pub fn name_of(&self, sender: Sender, page: PageId) {
        self.say(Message::NameOf { sender, page });
    }
    /// `News::BlockIs` answers, as soon as all files have been read.
    pub fn page_of_block(&self, sender: Sender, id: page::GivenId) {
        self.say(Message::PageOfBlock { sender, id });
    }
    /// All pages this sender shows from now on; each new one comes whole, then its edits.
    pub fn listen(&self, sender: Sender, pages: Vec<PageId>) {
        self.say(Message::Listen { sender, pages });
    }
    /// The user has done something in this window; said before the window itself knows of it (T3).
    pub fn given(&self, sender: Sender) {
        self.say(Message::Given { sender });
    }
    /// Answers `News::YourLast`.
    pub fn last_number(&self, sender: Sender, request: u64, number: u64) {
        self.say(Message::LastNumber { sender, request, number });
    }
    /// What this window has wished for waits no longer for others.
    pub fn without(&self, sender: Sender) {
        self.say(Message::Without { sender });
    }
    /// Refused as called off, or answered as it was if it is done already.
    pub fn call_off(&self, answers: Answers) {
        self.say(Message::CallOff(answers));
    }
    /// What a plugin does because of this press is done, and every wish with this cause is answered. If nothing came of it, the
    /// press waits no longer, and Undo knows nothing of it.
    pub fn is_over(&self, cause: Cause) {
        self.say(Message::IsOver(cause));
    }
    pub fn gone(&self, sender: Sender) {
        self.say(Message::Gone { sender });
        lock(&self.shared.news).remove(&sender);
    }
    /// To be said before `gone`: `brought` will be said for these files all the same.
    pub fn goes_without(&self, sender: Sender, files: Vec<u64>) {
        self.say(Message::GoesWithout { sender, files });
    }
    /// Somebody wants to end: what is known here is saved now, whatever the windows still do (N13).
    pub fn hurry(&self) {
        self.say(Message::Hurry);
    }
    /// `News::Kept` answers, now and whenever it changes.
    pub fn kept_texts(&self, sender: Sender) {
        self.say(Message::KeptTexts { sender });
    }
    /// `News::Slip` answers. `to`: as in `Message::Slip`.
    pub fn slip(&self, sender: Sender, to: Option<String>) {
        self.say(Message::Slip { sender, to });
    }
    /// `News::Backups` answers, once.
    pub fn backups(&self, sender: Sender) {
        self.say(Message::Backups { sender });
    }

    /// Answered by `News::Shelves`. `without`: the backups of this graph are removed first.
    pub fn shelves(&self, sender: Sender, without: Option<String>) {
        self.say(Message::Shelves { sender, without });
    }

    pub fn leave_restore_cut(&self) {
        self.say(Message::LeaveRestoreCut);
    }

    pub fn leave_first_copy(&self) {
        self.say(Message::LeaveFirstCopy);
    }
    /// What there is to say of the copy before the first write.
    pub fn first_copy(&self) -> Option<acts::FirstCopy> {
        self.held(|graph| graph.first_copy.clone())
    }
    /// Nothing may be written into the graph yet, also by a door: it isn't copied.
    pub fn waits_for_copy(&self) -> bool {
        self.held(|graph| Some(graph.store.waits_for_copy())).unwrap_or(false)
    }
    /// The same for a door that was asked to write there: it waits for the copy, but not without end. Whether it may now.
    pub fn is_copied_within(&self, time: Duration) -> bool {
        let until = Instant::now() + time;
        while self.waits_for_copy() {
            if Instant::now() > until {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    }

    /// Answered by `News::WouldDelete`.
    pub fn would_delete(&self, sender: Sender, page: PageId) {
        self.say(Message::WouldDelete { sender, page });
    }
    /// Answered by `News::WouldRestore`.
    pub fn would_restore(&self, sender: Sender, backup: BackupId) {
        self.say(Message::WouldRestore { sender, backup });
    }

    /// Answered by `News::OldTexts`.
    pub fn old_texts(&self, sender: Sender, page: PageId) {
        self.say(Message::OldTexts { sender, page });
    }

    /// Answered by `News::OldText`.
    pub fn old_text(&self, sender: Sender, page: PageId, from: OldText) {
        self.say(Message::OldText { sender, page, from });
    }
    pub fn looks_no_more(&self, sender: Sender) {
        self.say(Message::LooksNoMore { sender });
    }
    /// The user looks at the older versions of this page.
    pub fn looked_back(&self, page: PageId) {
        self.say(Message::LookedBack(page));
    }
    /// Answered by `News::Emptied`.
    pub fn empty(&self, sender: Sender, page: Option<PageId>) {
        self.say(Message::Empty { sender, page });
    }
    /// So many are kept from now on; the first is made when all files are read.
    pub fn keep_backups(&self, so_many: usize) {
        self.say(Message::KeepBackups(so_many));
    }
    /// The user wants this kept text no more (D11).
    pub fn forget(&self, text: KeptId) {
        self.say(Message::Forget { text });
    }
    /// `News::Trash` answers.
    pub fn trash(&self, sender: Sender) {
        self.say(Message::Trash { sender });
    }
    /// A file is to leave the trash: its name there. `News::FromTrash` answers.
    pub fn from_trash(&self, sender: Sender, name: String) {
        self.say(Message::FromTrash { sender, name });
    }
    /// Something is on the clipboard now. Of a cut it is said before the wish.
    pub fn copied(&self) {
        self.say(Message::Copied);
    }
    /// What was cut last before Tine was closed, to be pasted if the clipboard is empty; `None`: something else was cut or
    /// copied since. Right after a start it waits until the store has looked.
    pub fn last_cut(&self) -> Option<String> {
        let until = Instant::now() + LOOKING_AT_KEPT_TEXTS;
        while Instant::now() < until {
            match &*lock(&self.shared.graph) {
                Graph::Held(authority) => match authority.last_cut() {
                    Answer::Is(cut) => return cut,
                    Answer::NotYet => {}
                },
                Graph::LetGo(..) => return None,
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
    /// From now on each day begins with its template, but for those that were `begun` on this device. Which ones were
    /// is told whenever there is another, to be remembered.
    pub fn begins_days(&self, begun: Vec<Day>) -> Receiver<Vec<Day>> {
        let (tell, days) = mpsc::channel();
        *lock(&self.shared.days) = Some(tell);
        self.say(Message::Begun(begun));
        days
    }
    /// Every file is read, whatever its length and time say. `Told::ReadAgain` when that is done.
    pub fn reread(&self, sender: Sender) {
        self.say(Message::Reread { sender });
    }

    /// When a window comes to the front all files are looked at (D12); when it goes to the back every wish is logged at once
    /// (N13). A new window is in front.
    pub fn in_front(&self, sender: Sender, front: bool) {
        self.say(Message::InFront { sender, front });
    }

    /// What a ticket was answered, also before a restart, as long as the log keeps it (T2, N8).
    pub fn answered(&self, sender: Sender, ticket: u64) -> Option<Answered> {
        match &*lock(&self.shared.graph) {
            Graph::Held(authority) => authority.answered(sender, ticket),
            Graph::LetGo(..) => None,
        }
    }
    /// The graph is another's by now, or free, so another can answer. Not if it has broken down here.
    pub fn is_let_go(&self) -> bool {
        matches!(&*lock(&self.shared.graph), Graph::LetGo(..))
            && !matches!(&*lock(&self.shared.closed), Some(Closed::BrokenDown))
    }
    /// Tells of each change from now on, for those who follow it with a snapshot; ends when the graph is let go.
    pub fn changes(&self) -> Receiver<Changed> {
        let (tell, changes) = mpsc::channel();
        if let Graph::Held(_) = &*lock(&self.shared.graph) {
            lock(&self.shared.watchers).push(tell);
        }
        changes
    }
    /// Tells from now on which files may be otherwise than they were; ends when the graph is let go.
    pub fn touched(&self) -> Receiver<Touched> {
        let (tell, touched) = mpsc::channel();
        if let Graph::Held(_) = &*lock(&self.shared.graph) {
            lock(&self.shared.of_files).push(tell);
        }
        touched
    }
    /// Puts a file beside the notes, under this name as the user's pattern makes it (`<name>`, `<date>`, `<time>`) or one like it. The answer is the way to it from the graph's folder, once
    /// it stands there whole, or why it doesn't; none comes if the graph is let go before. A link to it is written only then
    /// (12, C9). `content`: as for `Store::add`.
    pub fn add(&self, name: &str, pattern: &str, content: Box<dyn Read + Send>) -> Receiver<Result<String, String>> {
        match &mut *lock(&self.shared.graph) {
            Graph::Held(authority) => authority.add_file(name, pattern, content),
            Graph::LetGo(..) => mpsc::channel().1,
        }
    }
    /// A file that was removed with its picture: it lies in the trash, and comes back when a page names it.
    pub fn has_gone(&self, file: &str) -> bool {
        match &*lock(&self.shared.graph) {
            Graph::Held(authority) => authority.has_gone(file),
            Graph::LetGo(..) => false,
        }
    }
    /// A page that this window shows names it, and it isn't there.
    pub fn is_missed(&self, sender: Sender, file: String) {
        self.say(Message::Missed { sender, file });
    }
    /// What this window brings by this number has come so far, `None`: it will not come. Every number in an `Attach` needs this.
    pub fn brought(&self, sender: Sender, number: u64, file: Option<String>) {
        self.say(Message::Brought { sender, number, file });
    }
    /// The user has agreed that the attachments lie in this folder outside the graph, as `store::outside::attachments` has said it
    /// (M2): from now on it is read and added to, as long as the graph leads there.
    pub fn approves(&self, folder: PathBuf) {
        self.say(Message::Approves(folder));
    }
    pub fn snapshot(&self) -> Arc<Snapshot> {
        match &*lock(&self.shared.graph) {
            Graph::Held(authority) => authority.snapshot(),
            Graph::LetGo(last, _) => last.clone(),
        }
    }
    /// What `config.edn` says: it is read right after the opening. If that takes longer than `patience`, as if there were none.
    pub fn settings(&self, patience: Duration) -> Arc<Settings> {
        let begun = Instant::now();
        while begun.elapsed() < patience && self.held(|graph| graph.opened.as_ref().map(|_| ())).is_some() {
            thread::sleep(Duration::from_millis(1));
        }
        self.snapshot().settings.clone()
    }
    /// The whole file of a page, as it would be written now. `None`: it cannot be written, or the graph was let go.
    pub fn text_of(&self, page: PageId) -> Option<String> {
        let (page, look) = self.held(|graph| Some((graph.pages.get(page)?.clone(), graph.look_of(page)?)))?;
        as_file(&page, &look)
    }
    /// The whole file of the page as it was at some moment.
    pub fn as_file(&self, page: &Page) -> Option<String> {
        let look = self.held(|graph| graph.look_of(page.id))?;
        as_file(page, &look)
    }
    /// The queue stands still meanwhile, so whatever takes time is done with what this gives. `None` also: let go.
    fn held<T>(&self, take: impl FnOnce(&Authority) -> Option<T>) -> Option<T> {
        match &*lock(&self.shared.graph) {
            Graph::Held(authority) => take(authority),
            Graph::LetGo(..) => None,
        }
    }
    /// Tells from now on of each act over several files that is accepted, before its files hold it. For one who asks.
    pub fn acts(&self) -> Receiver<Acted> {
        let (tell, acts) = mpsc::channel();
        if let Graph::Held(authority) = &mut *lock(&self.shared.graph) {
            authority.recording = Some(Recording { tell, begun: None });
        }
        acts
    }
    /// The graph's folder is still the one that was opened. Asked of the drive.
    pub fn is_there(&self) -> bool {
        self.held(|graph| Some(graph.store.parts())).is_some_and(|parts| parts.is_there())
    }
    /// Chapter 14: lines for Git's list of what to ignore, at the graph's top. What stands there stays as it is, whoever
    /// writes there at the same moment.
    pub fn ignores(&self, rules: &[&str]) -> std::io::Result<()> {
        let parts = self.held(|graph| Some(graph.store.parts())).ok_or(std::io::ErrorKind::NotFound)?;
        parts.ignores(rules)
    }
    /// A part of a file of the graph that is no note (14, M9), read here, not in the queue. `None`: there is no such file, or
    /// the graph was let go.
    pub fn part(&self, file: &str, from: u64, length: u64) -> Option<Part> {
        let (parts, approved) = match &*lock(&self.shared.graph) {
            Graph::Held(authority) => (authority.store.parts(), authority.approved.clone()),
            Graph::LetGo(..) => return None,
        };
        let store::Part { bytes, size, time } =
            parts.read(&FilePath::new(file)?, from, length, approved.as_deref()).ok()?;
        Some(Part { bytes, size, time })
    }
    /// Nothing at all has this name; else it may be something that is not shown.
    pub fn is_missing(&self, file: &str) -> bool {
        let Some(parts) = self.held(|graph| Some(graph.store.parts())) else { return false };
        let Some(path) = FilePath::new(file) else { return false };
        parts.read(&path, 0, 0, None).is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
    }
    /// What the user's own styles for this graph hold (chapter 17), read here, not in the queue. As `store::Parts::whole`.
    pub fn styles(&self) -> std::io::Result<Option<Option<Arc<[u8]>>>> {
        let parts = self.held(|graph| Some(graph.store.parts())).ok_or(std::io::ErrorKind::NotConnected)?;
        parts.whole(&FilePath::new(STYLES).expect("a usual name"))
    }

    /// They are to hold this, if they still hold `from`; `None`: no such file. The answers come as soon as the drive has said it, and none
    /// if the graph is let go before.
    pub fn save_styles(&self, from: Option<String>, to: Option<String>) -> Receiver<StylesSaved> {
        let held = |text: Option<String>| text.map(|text| text.into_bytes().into());
        match &mut *lock(&self.shared.graph) {
            Graph::Held(authority) => authority.save_styles(held(from), held(to)),
            Graph::LetGo(..) => mpsc::channel().1,
        }
    }

    /// Reads every file twice, on the thread that asks. `None`: it was stopped, or the graph was let go.
    pub fn inventory(&self, stop: &dyn Fn() -> bool) -> Option<Inventory> {
        let changes = |a: &Authority| {
            if !a.owing.is_empty()
                || a.settings_file.owes()
                || a.deciding.is_some()
                || a.waiting.iter().any(|w| w.press().is_none()) // a press owes the files nothing
                || a.is_reading()
                || !a.not_read.is_empty()
            {
                return None;
            }
            a.store.changes_so_far()
        };
        let (parts, before) = self.held(|a| Some((a.store.parts(), changes(a))))?;
        let store::Inventory { stable, files } = parts.inventory(stop)?;
        let stable = stable && before.is_some() && before == self.held(changes);
        Some(Inventory { stable, files })
    }

    pub fn standing(&self) -> Standing {
        match &*lock(&self.shared.graph) {
            Graph::Held(authority) => authority.standing(),
            Graph::LetGo(_, last) => last.clone(),
        }
    }

    /// If it ended at this moment.
    pub fn at_the_end(&self) -> AtTheEnd {
        match &*lock(&self.shared.graph) {
            Graph::Held(authority) => authority.at_the_end(),
            Graph::LetGo(..) => AtTheEnd::default(),
        }
    }
    /// The same when the files have had their time, `patience`. The log has as long as it takes, unless it says that it can't.
    pub fn before_the_end(&self, patience: Duration) -> AtTheEnd {
        self.hurry();
        let until = Instant::now() + patience;
        loop {
            let now = self.at_the_end();
            let is_known = now.is_logged || now.cannot_log;
            if now.is_saved() || is_known && Instant::now() >= until {
                return now;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    /// Asks the windows for their last number, does what was sent, saves (T12). `patience`: so long the files have. What the log
    /// holds is carried out at the next start; for the log this waits as long as it takes, unless it says that it can't.
    pub fn close(&self, patience: Duration) -> Closed {
        self.say(Message::Close { patience });
        let closed = lock(&self.shared.closed);
        let closed = self.shared.is_closed.wait_while(closed, |closed| closed.is_none());
        closed.unwrap_or_else(PoisonError::into_inner).clone().expect("it was waited for")
    }
    /// The user wants this page back, which was deleted and whose file can't go.
    pub fn undelete(&self, page: PageId) {
        self.say(Message::Undelete { page });
    }

    fn say(&self, message: Message) {
        // nobody hears it any more if the graph was let go, and the stream of news has ended
        let _ = lock(&self.shared.queue).send(message);
    }
}

/// Longer than the second in which the store changes nothing after a start (D1).
const LOOKING_AT_KEPT_TEXTS: Duration = Duration::from_secs(3);
/// The store lets the lock go when the call it is at has ended.
const LETTING_GO: Duration = Duration::from_secs(5);
/// Threads that read, write and compare texts beside the queue.
const HELPERS: usize = 3;

struct Shared {
    queue: Mutex<mpsc::Sender<Message>>,
    graph: Mutex<Graph>,
    news: Mutex<HashMap<Sender, mpsc::Sender<News>>>,
    watchers: Mutex<Vec<mpsc::Sender<Changed>>>,
    days: Mutex<Option<mpsc::Sender<Vec<Day>>>>,
    of_files: Mutex<Vec<mpsc::Sender<Touched>>>,
    closed: Mutex<Option<Closed>>,
    is_closed: Condvar,
}

enum Graph {
    Held(Box<Authority>),
    /// What was known last.
    LetGo(Arc<Snapshot>, Standing),
}

impl Shared {
    /// If this breaks down, nobody is to go on typing into nothing: every stream of news ends.
    fn guards(&self, work: impl FnOnce()) {
        if catch_unwind(AssertUnwindSafe(work)).is_err() {
            let last = match &*lock(&self.graph) {
                Graph::Held(authority) => (authority.snapshot(), authority.standing()),
                Graph::LetGo(..) => return,
            };
            let broken = std::mem::replace(&mut *lock(&self.graph), Graph::LetGo(last.0, last.1));
            self.ends(Closed::BrokenDown);
            drop(broken);
        }
    }

    fn ends(&self, closed: Closed) {
        lock(&self.news).clear();
        lock(&self.watchers).clear();
        lock(&self.of_files).clear();
        lock(&self.closed).get_or_insert(closed);
        self.is_closed.notify_all();
    }
}

/// A thread that has panicked with a lock in its hand has left nothing half done that matters more than going on.
fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

fn time(clock: Instant) -> Time {
    Time { since_start: clock.elapsed(), moment: Running::now() }
}

fn helpers(shared: &Arc<Shared>, many: usize) -> mpsc::Sender<Work> {
    let (give, take) = mpsc::channel::<Work>();
    let take = Arc::new(Mutex::new(take));
    for _ in 0..many {
        let (take, queue, shared) = (take.clone(), lock(&shared.queue).clone(), shared.clone());
        let helps = move || {
            loop {
                let Ok(work) = lock(&take).recv() else { return };
                if queue.send(Message::Done(work.run())).is_err() {
                    return;
                }
            }
        };
        thread::spawn(move || shared.guards(helps));
    }
    give
}

/// The thread of the queue.
struct Worker {
    shared: Arc<Shared>,
    came: Receiver<Message>,
    helpers: mpsc::Sender<Work>,
    /// The queue may wait for a text that is to be written, so that doesn't wait for files to be read.
    writer: mpsc::Sender<Work>,
    clock: Instant,
}

impl Worker {
    fn run(self, first: Out) {
        let mut out = first;
        loop {
            let wake = out.wake;
            if let (Some(begun), Some(tell)) = (out.begun, &*lock(&self.shared.days)) {
                let _ = tell.send(begun);
            }
            self.carry_out(out.news, out.work);
            for touched in out.touched {
                lock(&self.shared.of_files).retain(|tell| tell.send(touched.clone()).is_ok());
            }
            if let Some(closed) = out.closed {
                return self.let_go(closed);
            }
            let wait = wake.map_or(Duration::MAX, |wake| wake.saturating_sub(self.clock.elapsed()));
            let message = match self.came.recv_timeout(wait) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => Message::Tick,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let mut graph = lock(&self.shared.graph);
            let Graph::Held(authority) = &mut *graph else { return };
            breaks_down_for_a_test(&message);
            let before = authority.moment();
            out = authority.take(message, time(self.clock));
            let changed = authority.changed_since(&before, &out.news);
            drop(graph);
            if let Some(changed) = changed {
                lock(&self.shared.watchers).retain(|tell| tell.send(changed.clone()).is_ok());
            }
        }
    }

    fn carry_out(&self, news: Vec<(Sender, News)>, work: Vec<Work>) {
        for work in work {
            let _ = if work.is_to_write() { &self.writer } else { &self.helpers }.send(work);
        }
        let mut listeners = lock(&self.shared.news);
        for (sender, news) in news {
            if listeners.get(&sender).is_some_and(|tell| tell.send(news).is_err()) {
                listeners.remove(&sender);
                let _ = lock(&self.shared.queue).send(Message::Gone { sender });
            }
        }
    }

    /// The next holder may open the graph as soon as `close` has returned.
    fn let_go(&self, closed: Closed) {
        {
            let mut graph = lock(&self.shared.graph);
            let Graph::Held(authority) = &*graph else { return };
            let last = Graph::LetGo(authority.snapshot(), authority.standing());
            *graph = last;
        }
        let until = Instant::now() + LETTING_GO;
        while let Ok(message) = self.came.recv_timeout(until.saturating_duration_since(Instant::now())) {
            if matches!(message, Message::Store(store::Message::Closed)) {
                break;
            }
        }
        self.shared.ends(closed);
    }
}

/// `TINE_TEST_FAULT=word`: a wish with this word in it is one too many. Not in a program that is given to users.
fn breaks_down_for_a_test(message: &Message) {
    static FAULT: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("TINE_TEST_FAULT").ok());
    if let (true, Some(word)) = (cfg!(debug_assertions), &*FAULT) {
        let is_wish = matches!(message, Message::Submit { .. } | Message::AskFor { .. });
        assert!(!is_wish || !format!("{message:?}").contains(word.as_str()), "TINE_TEST_FAULT");
    }
}
