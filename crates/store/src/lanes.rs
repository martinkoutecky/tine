//! The threads of the store. Each asks the desk for its next job, makes the calls for it, and tells the desk what came
//! of it. One writes the log, one the files, some only look; so a slow save never holds up the log, nor a look.

use crate::backup::{Backups, Shelf, shelf_of};
use crate::desk::{
    BackupJob, CopyJob, Desk, Emptying, EyeJob, Fate, FileJob, FileWish, LogJob, Moment, Next, Order, SlowJob, UpTo,
};
use crate::drawer::{Drawer, Stage, emptied, note_emptying, note_replacing, remember, strike, strike_copy};
use crate::errand::{Carrying, Logbook};
use crate::eyes::{Rival, There};
use crate::first_copy::FirstCopy;
use crate::graph::Graph;
use crate::history::Shelves;
use crate::line::Line;
use crate::log::{Logs, NotAppended};
use crate::outside::{clear_shelf, shelved};
use crate::{
    Entry, FilePath, Hindrance, Kept, KeptId, Message, Number, Replaced, Ticket, Why, add, eyes, trash, unused,
};
use calls::{Bell, System};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

/// How long a lane sleeps at most. Every change rings the bell, but a watch has to be asked now and then.
const NAP: Duration = Duration::from_secs(30);

/// What all lanes and the caller share.
pub(crate) struct Shared {
    desk: Mutex<Desk>,
    bell: Arc<Bell>,
}

impl Shared {
    pub(crate) fn new(desk: Desk) -> Shared {
        Shared { desk: Mutex::new(desk), bell: Arc::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does something at the desk and tells all lanes that there may be something new to do. No call to the system may
    /// be made in it.
    pub(crate) fn at_desk<T>(&self, act: impl FnOnce(&mut Desk) -> T) -> T {
        let mut desk = self.lock();
        let result = act(&mut desk);
        desk.say_if_quiet();
        drop(desk);
        self.bell.ring();
        result
    }

    /// For what is said often: the lanes hear of it only if it answers that they have to.
    pub(crate) fn tell_desk(&self, act: impl FnOnce(&mut Desk) -> bool) {
        let is_news = act(&mut self.lock());
        if is_news {
            self.bell.ring();
        }
    }
}

/// Each lane holds one: if it panics, the caller hears of it.
pub(crate) struct Alarm(pub(crate) Arc<Shared>);

impl Drop for Alarm {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.lock().post(Message::Broken);
        }
    }
}

/// What every lane works with.
pub(crate) struct Hands<S> {
    pub(crate) system: S,
    pub(crate) graph: Arc<Graph<S>>,
    /// If the folder is copied before the first write.
    pub(crate) copy: Option<Arc<FirstCopy>>,
    pub(crate) shared: Arc<Shared>,
    /// The folder of the logs.
    pub(crate) logs: PathBuf,
    /// The folder of this graph's backups.
    pub(crate) backups: PathBuf,
    /// The folder of its history, and how many bytes that may take.
    pub(crate) history: (PathBuf, u64),
    pub(crate) save_takes: Duration,
}

impl<S: Clone> Clone for Hands<S> {
    fn clone(&self) -> Self {
        let Hands { system, graph, copy, shared, logs, backups, history, save_takes } = self;
        let (system, graph, shared) = (system.clone(), graph.clone(), shared.clone());
        let (logs, backups, history) = (logs.clone(), backups.clone(), history.clone());
        Hands { system, graph, copy: copy.clone(), shared, logs, backups, history, save_takes: *save_takes }
    }
}

pub(crate) fn moment_of<S: System>(system: &S) -> Moment {
    system.elapsed().as_millis() as Moment
}

/// Milliseconds since 1970.
pub(crate) fn time_of_day<S: System>(system: &S) -> u64 {
    system.now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

impl<S: System> Hands<S> {
    fn now(&self) -> Moment {
        moment_of(&self.system)
    }

    /// Tells the desk what came of a job.
    fn tell(&self, what: impl FnOnce(&mut Desk, Moment)) {
        let now = self.now();
        self.shared.at_desk(|desk| what(desk, now));
    }

    /// One lane, until the graph is closed.
    fn work<Job>(&self, next: impl Fn(&mut Desk, Moment) -> Next<Job>, mut act: impl FnMut(Job)) {
        loop {
            let heard = self.shared.bell.heard();
            let now = self.now();
            let next = next(&mut self.shared.lock(), now);
            match next {
                Next::Do(job) => act(job),
                Next::Wait(time) => {
                    let time = Duration::from_millis(time.max(1) as u64);
                    self.system.wait(&self.shared.bell, heard, time);
                }
                Next::End => return self.shared.bell.ring(),
            }
        }
    }

    /// D1: whoever sees a log with a higher number than its own is replaced.
    fn is_replaced(&self) -> Result<bool, Why> {
        let numbers = Logs::numbers(&self.system, &self.logs)?;
        let highest = self.shared.lock().highest_log();
        Ok(numbers.last().is_some_and(|n| *n > highest))
    }

    // ---- Files

    pub(crate) fn write_files(&self) {
        self.graph.are_lasting();
        self.work(Desk::next_for_files, |job| match job {
            FileJob::CarryOut(work) => {
                let carried =
                    Carrying { graph: &self.graph, log: self, work: &work, takes: self.save_takes }.carry_out();
                self.tell(|desk, now| desk.carried(&work, carried, now));
            }
            FileJob::TakeBack(work) => {
                let carried =
                    Carrying { graph: &self.graph, log: self, work: &work, takes: self.save_takes }.take_back();
                self.tell(|desk, now| desk.carried(&work, carried, now));
            }
            FileJob::LookAside(number, path, in_trash) => {
                let place = match &path {
                    Some(path) if in_trash => self.graph.trash(number, path),
                    _ => self.graph.temp(number),
                };
                let holds = self.graph.read_now(&place).map_err(Why::from);
                self.tell(|desk, now| desk.looked_aside(number, holds, now));
            }
            FileJob::Drop(numbers) => {
                // One that stays is found at the next start, and looked at once more.
                numbers.into_iter().for_each(|n| drop(self.graph.inside.remove(&self.graph.temp(n))));
            }
        });
    }

    // ---- Looking

    pub(crate) fn look(&self) {
        self.work(Desk::next_for_eyes, |job| match job {
            EyeJob::Look { files, answers } => {
                let look = |ask: eyes::Ask| (ask.path.clone(), eyes::look(&self.graph, &ask));
                let mut seen: Vec<(FilePath, eyes::Sight)> = files.into_iter().map(look).collect();
                if seen.iter().any(|(_, sight)| sight.is_missing())
                    && let Some(why) = self.why_all_is_gone()
                {
                    let missing = seen.iter_mut().filter(|(_, sight)| sight.is_missing());
                    missing.for_each(|(_, sight)| *sight = eyes::Sight::Cannot(why.clone()));
                }
                self.tell(|desk, now| desk.looked(seen, answers, now));
            }
            EyeJob::Explore(places) => {
                for place in places {
                    let there = eyes::explore(&self.graph, &place).map_err(Why::from).and_then(|t| self.as_known(t));
                    let is_empty = there.as_ref().is_ok_and(There::is_empty);
                    let there = self.why_all_is_gone().filter(|_| is_empty).map_or(there, Err);
                    self.tell(|desk, now| desk.explored(&place, there, now));
                }
                self.tell(|desk, _| desk.may_explore());
            }
        });
    }

    /// Where the folder itself is gone, every file is; that says nothing about the files (M2).
    fn why_all_is_gone(&self) -> Option<Why> {
        self.graph.is_there().err().filter(|why| why.kind == Hindrance::FolderGone)
    }

    /// The files under the paths by which the caller knows them.
    fn as_known(&self, mut there: There) -> Result<There, Why> {
        let files = match &mut there {
            There::Nothing => &mut [][..],
            There::File(path) => std::slice::from_mut(path),
            There::Folder { files, .. } => files,
        };
        let rivals: Vec<Vec<Rival>> = {
            let desk = self.shared.lock();
            files.iter().map(|path| desk.rivals(path)).collect()
        };
        for (path, rivals) in files.iter_mut().zip(&rivals) {
            if let Some(owner) = eyes::owner(&self.graph, path, rivals)? {
                *path = owner.clone();
            }
        }
        Ok(there)
    }

    // ---- The copy before the first write

    pub(crate) fn copy_first(&self, copy: &FirstCopy, graph_id: &Option<String>) {
        let may_go_on = || {
            self.shared.lock().may_copy_on()?;
            self.graph.is_there()
        };
        let drawer = self.logs.parent().unwrap_or(&self.logs);
        self.work(Desk::next_to_copy, |job| match job {
            CopyJob::GoOn => {
                let result = copy.goes_on(&may_go_on);
                if result.as_ref().is_ok_and(|note| note.stage == Stage::Rest) {
                    self.graph.settle(&[], graph_id.clone());
                }
                self.tell(|desk, now| desk.copied(result, copy.folder(), now));
            }
            CopyJob::Strike { is_first } => {
                let result = strike_copy(&self.system, drawer).map_err(Why::from);
                if result.is_ok() {
                    copy.gives_room(is_first);
                }
                if is_first && result.is_ok() {
                    self.graph.settle(&[], graph_id.clone());
                }
                self.tell(|desk, now| desk.struck_copy(result, now));
            }
        });
    }

    // ---- What takes its time

    fn may_go_on(&self) -> Result<(), Why> {
        self.shared.lock().may_go_on()
    }

    pub(crate) fn add_files(&self) {
        // Nothing is written into a folder that is not the graph's any more (M2), nor by one who is replaced (D1).
        let may_go_on = || {
            self.may_go_on()?;
            self.graph.is_there()?;
            if self.is_replaced()? { Err(Hindrance::Replaced.into()) } else { Ok(()) }
        };
        let folder = self.logs.parent().unwrap_or(&self.logs);
        self.work(Desk::next_for_adding, |mut job| {
            let (graph, number, ticket) = (&self.graph, job.number, job.ticket);
            let answer = match &mut job.wish {
                FileWish::Add { name, content, approved } => {
                    Message::Added(ticket, add::add(graph, number, name, content, approved.as_deref(), &may_go_on))
                }
                FileWish::ListTrash => Message::Trash(ticket, trash::list(graph, &job.owed)),
                FileWish::PutBack { name, to } => {
                    Message::PutBack(ticket, trash::put_back(graph, number, name, to, &job.owed, &may_go_on))
                }
                FileWish::Discard(path) => {
                    // not if he goes on without the copy: then it may be that there is no room for this one
                    let copy = self.copy.as_ref().filter(|_| self.shared.lock().may_copy_on().is_ok());
                    let is_copied = copy.map_or(Ok(()), |copy| copy.has(path.as_ref()));
                    let discarded = is_copied.and_then(|()| unused::discard(graph, number, path, &may_go_on));
                    Message::Discarded(ticket, discarded)
                }
                FileWish::Replace { files, note } => {
                    let noted = may_go_on().and_then(|()| Ok(note_replacing(&self.system, folder, note)?));
                    let replaced = match noted {
                        Ok(()) => trash::replace(graph, number, files, &may_go_on),
                        Err(why) => Replaced {
                            changes: vec![],
                            failed: files.iter().map(|f| (f.0.clone(), why.clone())).collect(),
                        },
                    };
                    Message::FilesReplaced(ticket, replaced)
                }
                FileWish::Strike => {
                    // if it stays, the user hears once more of what is over
                    return drop(may_go_on().map(|()| strike(&self.system, folder)));
                }
            };
            self.shared.at_desk(|desk| desk.post(answer));
        });
    }

    /// Backups and the history. `damaged`: the logs of which it is said already.
    pub(crate) fn take_time(&self, session: u32, damaged: &BTreeSet<u32>) {
        let is_relied_on = Cell::new(false);
        let may_go_on = || {
            let desk = self.shared.lock();
            if is_relied_on.get() { desk.may_be_finished() } else { desk.may_go_on() }
        };
        let shelf = Shelf { system: &self.system, folder: &self.backups, may_go_on: &may_go_on };
        let backups = Backups { shelf, graph: &self.graph };
        let shelves = self.backups.parent().unwrap_or(Path::new(""));
        let drawers = shelves.parent().unwrap_or(Path::new(""));
        let of_others = || {
            let mut all = shelved(&self.system, drawers)?;
            all.retain(|one| self.backups.file_name().is_none_or(|own| own != one.drawer.as_str()));
            Ok(all)
        };
        let (system, logs, (folder, room)) = (&self.system, &self.logs, self.history.clone());
        let history = Shelves { system, logs, folder, session, room, may_go_on: &may_go_on };
        let folder = logs.parent().unwrap_or(logs);
        self.work(Desk::next_slow, |job| {
            let (ticket, job) = match job {
                SlowJob::Backup(ticket, job) => (ticket, job),
                SlowJob::SortIn { log, is_last } => {
                    let sorted = history.sort_in(log, None);
                    if sorted.as_ref().is_ok_and(|is_damaged| *is_damaged && !damaged.contains(&log)) {
                        self.shared.at_desk(|desk| desk.post(Message::LogDamaged(logs.clone())));
                    }
                    let sorted = sorted.and_then(|_| if is_last { history.keep_within() } else { Ok(()) });
                    return self.tell(|desk, now| desk.sorted_in(log, sorted, now));
                }
                SlowJob::HowFar { ticket, page, waiting } => {
                    let answer = Message::History(ticket, history.how_far(page.as_ref(), waiting));
                    return self.shared.at_desk(|desk| desk.post(answer));
                }
                SlowJob::Versions(ticket, page, reading) => {
                    let answer = Message::Versions(ticket, history.versions(&page, &reading));
                    return self.shared.at_desk(|desk| desk.post(answer));
                }
                SlowJob::TookBack(ticket, all, words) => {
                    let answer = Message::TookBack(ticket, history.took_back(&all, words));
                    return self.shared.at_desk(|desk| desk.post(answer));
                }
                SlowJob::Version(ticket, page, id) => {
                    let answer = Message::VersionRead(ticket, history.version(&page, &id));
                    return self.shared.at_desk(|desk| desk.post(answer));
                }
                SlowJob::Empty { emptying, up_to, past } => {
                    let result = history.empty(emptying.page.as_ref(), up_to.log, &past);
                    let result = result.and_then(|()| emptied(system, folder, up_to.number).map_err(Why::from));
                    if result.is_err() {
                        self.is_not_emptied(folder, &emptying, up_to);
                    }
                    return self.tell(|desk, _| desk.emptied(emptying, &past, result));
                }
            };
            let answer = match job {
                BackupJob::Make(wish) => {
                    let holds = |missing| {
                        is_relied_on.set(true);
                        self.shared.at_desk(|desk| desk.post(Message::BackupHolds(ticket, missing)));
                    };
                    let made = backups.make(&wish, &holds);
                    is_relied_on.set(false);
                    Message::BackedUp(ticket, made)
                }
                BackupJob::List => Message::Backups(ticket, backups.shelf.list()),
                BackupJob::Remove(name) => Message::Backups(ticket, backups.shelf.remove(&name)),
                BackupJob::ThatHold(path) => Message::InBackups(ticket, backups.shelf.that_hold(&path)),
                BackupJob::OfOthers => Message::Shelves(ticket, of_others()),
                BackupJob::RemoveAllOf(drawer) => {
                    Message::Shelves(ticket, clear_shelf(&self.system, drawers, &drawer).and_then(|()| of_others()))
                }
                BackupJob::Read(None, name, only) => {
                    Message::BackupRead(ticket, backups.shelf.read(&name, only.as_ref()))
                }
                BackupJob::Read(Some(drawer), name, only) => {
                    let read = |folder: PathBuf| Shelf { folder: &folder, ..backups.shelf }.read(&name, only.as_ref());
                    let folder = shelf_of(&self.system, shelves, &drawer).map_err(Why::from);
                    Message::BackupRead(ticket, folder.and_then(read))
                }
            };
            self.shared.at_desk(|desk| desk.post(answer));
        });
    }

    /// He is told that it failed, so nobody may carry it out later. Unless it did because Tine is being closed, or was asked for
    /// before this start: then he was told nothing, and the next start does it.
    fn is_not_emptied(&self, drawer: &Path, emptying: &Emptying, up_to: UpTo) {
        if self.may_go_on().is_ok() && emptying.ticket != Ticket(0) {
            // If even this fails, what goes later is still only what he wanted gone.
            let _ = emptied(&self.system, drawer, up_to.number);
        }
    }

    pub(crate) fn listen(&self, watch: &S::Watch) {
        while !self.shared.lock().is_closing() {
            if let Some(notice) = self.graph.inside.next_notice(watch, NAP) {
                self.tell(|desk, now| desk.noticed(notice, now));
            }
        }
    }
}

impl<S: System> Logbook for Hands<S> {
    fn append(&self, line: Line) -> Result<(), Why> {
        let number = self.shared.at_desk(|desk| desk.append(line));
        loop {
            let heard = self.shared.bell.heard();
            if let Some(answer) = self.shared.lock().answer_to(number) {
                return answer;
            }
            self.system.wait(&self.shared.bell, heard, NAP);
        }
    }

    fn is_replaced(&self) -> Result<bool, Why> {
        Hands::is_replaced(self)
    }
}

// ---- The log

/// The lane that writes the log: one append and its flush at a time (M4).
pub(crate) struct LogLane<S: System> {
    pub(crate) hands: Hands<S>,
    pub(crate) logs: Logs<S>,
    pub(crate) drawer: Drawer<S>,
    /// Names that pages have changed, each with the number before which their texts were kept: until these say so.
    pub(crate) renamed: Vec<(Number, Vec<(String, String)>)>,
}

/// The log of this process that has only its name yet.
pub(crate) struct First<S: System> {
    pub(crate) number: u32,
    pub(crate) named: io::Result<S::File>,
    /// That of the process before.
    pub(crate) last: Option<u32>,
}

/// What came of one append.
struct Appended {
    must: Result<(), Why>,
    entries: Fate,
}

impl<S: System> LogLane<S> {
    /// The first log is begun here and not when the graph is opened: until it stands nothing is told as flushed, and no file
    /// is changed, but the pages can be read, however slow the drive is.
    pub(crate) fn write_log(mut self, first: First<S>) {
        self.begin_first(first);
        let hands = self.hands.clone();
        hands.work(Desk::next_for_log, |job| match job {
            LogJob::Write { lines, orders } => self.write(lines, orders),
            LogJob::Begin => drop(self.begin(&[])),
            LogJob::GiveUp { up_to } => {
                let result = self.logs.give_up(up_to).map_err(Why::from);
                hands.tell(|desk, now| desk.gave_up_logs(up_to, result, now));
            }
            LogJob::NoteEmptying(emptying) => {
                let result = self.note_emptying(&emptying);
                hands.tell(|desk, _| desk.noted_emptying(emptying, result));
            }
            LogJob::Empty(emptying, up_to) => {
                let result = self.empty(&emptying, up_to);
                if result.is_err() {
                    hands.is_not_emptied(&self.drawer.folder, &emptying, up_to);
                }
                hands.tell(|desk, now| desk.half_empty(emptying, up_to, result, now));
            }
        });
        // The lock goes with the drawer (D1), and nothing is done after it.
        drop(self);
        hands.shared.lock().say_closed();
    }

    fn write(&mut self, lines: Vec<(u64, Line)>, orders: Vec<Order>) {
        let (hands, at) = (self.hands.clone(), time_of_day(&self.hands.system));
        let began = hands.now();
        let (mut orders, refused) = self.do_first(orders);
        let mut must: Vec<Line> = lines.iter().map(|(_, line)| line.clone()).collect();
        let mut entries = hands.shared.lock().lines_of(&mut orders, at);
        if orders.iter().any(|order| matches!(order, Order::Void { .. })) {
            must.append(&mut entries); // it comes alone
        }

        let appended = if must.is_empty() && entries.is_empty() {
            Appended { must: Ok(()), entries: Fate::Stands }
        } else {
            match self.append(&must, &entries, &orders) {
                Some(appended) => appended,
                None => return self.stop(lines),
            }
        };
        hands.tell(|desk, now| {
            for (number, line) in lines {
                desk.line_done(number, &line, appended.must.clone());
            }
            for (order, why) in refused {
                desk.order_done(order, Fate::Fails(why), began, now);
            }
            // What is not decided goes back to the front of the queue: hence the last one first.
            let is_unknown = matches!(appended.entries, Fate::Unknown(_));
            let orders: Vec<Order> = if is_unknown { orders.into_iter().rev().collect() } else { orders };
            for order in orders {
                let fate = match (&order, &appended.must) {
                    (order, _) if !order.has_line() => Fate::Stands,
                    (Order::Void { .. }, Ok(())) => Fate::Stands,
                    (Order::Void { .. }, Err(why)) if is_unknown => Fate::Unknown(why.clone()),
                    (Order::Void { .. }, Err(why)) => Fate::Fails(why.clone()),
                    _ => appended.entries.clone(),
                };
                desk.order_done(order, fate, began, now);
            }
        });
    }

    /// With a new log, so that no log has texts from before the wish and from after it.
    fn note_emptying(&mut self, emptying: &Emptying) -> Result<UpTo, Why> {
        let log = self.begin_after_all()?;
        let up_to = UpTo { log, number: self.hands.shared.lock().number() };
        let noted = note_emptying(&self.hands.system, &self.drawer.folder, emptying, up_to);
        if noted.is_err() {
            self.hands.is_not_emptied(&self.drawer.folder, emptying, up_to);
        }
        Ok(noted.map(|()| up_to)?)
    }

    /// The log of the wish may say what was owed then; the new one doesn't, so all before it can go: also those of other pages
    /// and those after the wish, but these into the history. Gives the last of them, and why a kept text of which nobody knows
    /// whose it is had to stay.
    fn empty(&mut self, emptying: &Emptying, up_to: UpTo) -> Result<(u32, Option<Why>), Why> {
        self.kept_follow()?;
        let last = self.begin_after_all()?;
        self.logs.give_up(last)?;
        let kept = self.drawer.kept()?;
        let (goes, left) = match emptying.page {
            None => (self.drawer.kept_ids()?, None),
            Some(_) => {
                let is_his = |kept: &Kept| (kept.what.belongs_to == emptying.belongs_to).then_some(kept.what.id);
                (kept.iter().filter_map(is_his).collect(), self.drawer.not_read(KeptId(up_to.number))?)
            }
        };
        for id in goes.into_iter().filter(|id| *id < KeptId(up_to.number)) {
            self.drawer.forget(id)?;
        }
        Ok((last, left))
    }

    /// If it fails it is tried again before anything is emptied: else that would take the texts of another page with the name.
    fn kept_follow(&mut self) -> io::Result<()> {
        while let Some((before, names)) = self.renamed.first() {
            for kept in self.drawer.kept()?.iter().filter(|k| k.what.id < KeptId(*before)) {
                if let Some((_, new)) = names.iter().find(|(old, _)| *old == kept.what.belongs_to) {
                    self.drawer.belongs_now_to(kept.what.id, new)?;
                }
            }
            self.renamed.remove(0);
        }
        Ok(())
    }

    /// A new log. Gives the last one before it.
    fn begin_after_all(&mut self) -> Result<u32, Why> {
        self.begin(&[]).map_err(|(why, _)| why)?;
        Ok(self.logs.current().map_or(0, |current| current - 1))
    }

    /// Nobody is told that anything is safe: the newer writer may not have read it (D1).
    fn stop(&self, lines: Vec<(u64, Line)>) {
        self.hands.shared.at_desk(|desk| {
            desk.gives_way();
            for (number, line) in lines {
                desk.line_done(number, &line, Err(Hindrance::Replaced.into()));
            }
        });
    }

    fn before(&self, entry: &Entry, others: &[Order]) -> io::Result<()> {
        let to_be_flushed = self.hands.shared.lock().to_be_flushed(entry, others);
        for path in &to_be_flushed {
            // One bad file must not keep the typing on all pages out of the log. The save that follows flushes it again.
            let _ = self.hands.graph.flush_file(path.as_ref());
            let _ = self.hands.graph.flush_folder(path.as_ref().parent().unwrap_or(Path::new("")));
        }
        // D8: before anything else forgets the text.
        let kept = entry.kept.iter().map(|text| (text, false)).chain(entry.last_cut.iter().map(|text| (text, true)));
        kept.into_iter().try_for_each(|(text, is_last_cut)| self.drawer.keep(text, is_last_cut))?;
        let note = entry.remembers.iter();
        note.into_iter().try_for_each(|note| remember(&self.hands.system, &self.drawer.folder, note))
    }

    /// What orders want besides the log, or instead of it. Gives those that go into the log now, and those that failed.
    fn do_first(&mut self, orders: Vec<Order>) -> (Vec<Order>, Vec<(Order, Why)>) {
        let (mut ready, mut refused) = (vec![], vec![]);
        for order in orders {
            let done = match &order {
                Order::Entry { doubtful: true, .. } | Order::Void { .. } => Ok(()),
                Order::Entry { entry, .. } => self.before(entry, &ready),
                Order::Renamed(names) => {
                    self.renamed.push((self.hands.shared.lock().number(), names.clone()));
                    self.kept_follow()
                }
                Order::Kept(ticket) => self.drawer.kept().map(|kept| self.hands.shared.lock().tell_kept(*ticket, kept)),
                Order::Forget(_, text) => self.drawer.forget(*text),
                Order::Address(address) => self.drawer.set_address(address),
                Order::Stood { .. } => Ok(()), // a line of the log is all
            };
            match done {
                Ok(()) => ready.push(order),
                Err(e) => refused.push((order, e.into())),
            }
        }
        (ready, refused)
    }

    /// Appends all these lines at once. `must`: they have to go in whatever happens (M4). `None`: a newer writer is
    /// there, and nobody may be told anything.
    fn append(&mut self, must: &[Line], entries: &[Line], orders: &[Order]) -> Option<Appended> {
        let all = [must, entries].concat();
        let mut is_unknown = orders.iter().any(Order::is_doubtful);
        let failure = match self.logs.append(&all, entries.is_empty()) {
            Ok(()) => return self.if_still_ours(Appended { must: Ok(()), entries: Fate::Stands }),
            // A new log does not help where a large line finds no place beside it.
            Err(NotAppended::Surely(why)) => why,
            Err(failure) => {
                is_unknown |= matches!(failure, NotAppended::Perhaps(_));
                match self.begin(&all) {
                    Ok(()) => return self.if_still_ours(Appended { must: Ok(()), entries: Fate::Stands }),
                    Err((why, _)) if why.kind == Hindrance::Replaced => return None,
                    Err((why, may_stand)) => {
                        is_unknown |= may_stand;
                        why
                    }
                }
            }
        };

        // The entries are refused. The old log goes on, if there is one, for the lines that must go in; and if an entry
        // may stand in it, for one line more, after which it never happens, whole or not (M4).
        let mut last = must.to_vec();
        let numbers: Vec<Number> = entries.iter().flat_map(Line::numbers).collect();
        if is_unknown && !numbers.is_empty() {
            last.push(Line::Void(numbers));
        }
        let done = if last.is_empty() { Ok(()) } else { self.logs.append(&last, true) };
        let must = done.map_err(|e| match e {
            NotAppended::Surely(why) | NotAppended::Perhaps(why) => why,
            NotAppended::NoRoom => failure.clone(),
        });
        let is_unknown = is_unknown && must.is_err();
        let entries = if is_unknown { Fate::Unknown(failure) } else { Fate::Fails(failure) };
        self.if_still_ours(Appended { must, entries })
    }

    /// D1: looked at after each flush, before anybody is told that something is safe.
    fn if_still_ours(&self, appended: Appended) -> Option<Appended> {
        // If Tine's own folder cannot even be listed: what was flushed is flushed.
        (!self.hands.is_replaced().unwrap_or(false)).then_some(appended)
    }

    /// D2: a new log with all that is owed and looked at, and these lines behind it. If it fails: whether it may stand
    /// there all the same.
    fn begin(&mut self, lines: &[Line]) -> Result<(), (Why, bool)> {
        let number = self.hands.shared.lock().next_log();
        let named = self.logs.name(number);
        self.begin_in(number, named, lines)
    }

    /// The first log of this process. If there is no room for it, the last one goes on for its four lines (M4).
    fn begin_first(&mut self, First { number, named, last }: First<S>) {
        // It is relied on until the new one has its first entry, or longer. What was read need not be on the medium.
        let last = last.filter(|last| self.logs.flush(*last).is_ok());
        let result = self.begin_in(number, named, &[]);
        if result.as_ref().is_err_and(|(why, may_stand)| why.kind != Hindrance::Replaced && !may_stand)
            && let Some(last) = last
            && self.logs.go_on_with(last).is_ok()
        {
            self.hands.shared.at_desk(Desk::log_goes_on);
        }
    }

    /// The names of the folders that lead to the log; each once in a process.
    fn flush_the_way(&mut self) -> io::Result<()> {
        while let Some((folder, must)) = self.drawer.to_be_flushed.pop_first() {
            let flushed = self.hands.system.flush_folder(&folder);
            if must && flushed.is_err() {
                self.drawer.to_be_flushed.insert(folder, must);
                return flushed;
            }
        }
        Ok(())
    }

    /// `named`: what came of making the file.
    fn begin_in(&mut self, number: u32, named: io::Result<S::File>, lines: &[Line]) -> Result<(), (Why, bool)> {
        let hands = self.hands.clone();
        let (now, at) = (hands.now(), time_of_day(&hands.system));
        let opening = hands.shared.lock().opening(now, at);
        let first = [vec![opening.clone()], hands.shared.lock().untold(&opening)].concat();
        let result = match named {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Err((Hindrance::Replaced.into(), false)),
            Err(e) => Err((e.into(), false)),
            Ok(file) => match self.flush_the_way() {
                Err(e) => {
                    self.logs.unname(number);
                    Err((e.into(), false))
                }
                Ok(()) => self.logs.begin(number, file, &[&first, lines].concat()).map_err(|e| match e {
                    NotAppended::Surely(why) => (why, false),
                    NotAppended::Perhaps(why) => (why, true),
                    NotAppended::NoRoom => (Hindrance::Full.into(), false),
                }),
            },
        };
        hands.shared.at_desk(|desk| match &result {
            Ok(()) => desk.begun_log(number, &opening, now),
            Err((why, _)) if why.kind == Hindrance::Replaced => desk.gives_way(),
            Err((why, _)) => {
                if self.logs.current().is_none() {
                    desk.has_no_log();
                }
                desk.set_stuck(Some(why.clone()), now);
            }
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message;

    #[test]
    fn the_caller_hears_of_a_panic() {
        let (sender, news) = std::sync::mpsc::channel();
        let desk = Desk::new(crate::desk::Start::default(), 0, Box::new(move |message| drop(sender.send(message))));
        let shared = Arc::new(Shared::new(desk));
        for panics in [false, true] {
            let alarm = Alarm(shared.clone());
            let thread = std::thread::spawn(move || {
                let _alarm = alarm;
                assert!(!panics, "for this test");
            });
            assert_eq!(thread.join().is_err(), panics);
            assert_eq!(news.try_iter().any(|message| message == Message::Broken), panics);
        }
    }
}
