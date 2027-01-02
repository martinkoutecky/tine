//! A small authority for the tests: pages are lists of lines, no two alike. It hands changes to the store as the real
//! one does, one entry at a time, and joins foreign versions by the simplest rule that loses nothing: what the file
//! holds, without the lines we removed, and with those we wrote.

use sim_world::{Clock, Env, Files, Place, Sim};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use store::*;
use unicode_normalization::UnicodeNormalization;

pub const GRAPH: &str = "/graph";
pub const DRAWERS: &str = "/home/drawers";

/// One deed of the user.
#[derive(Clone, Copy, Debug)]
pub enum Deed {
    /// A line at the end of the page, which is made if it is not there.
    Type(&'static str, &'static str),
    /// A line goes from one page to another: two files, one act.
    Move(&'static str, &'static str, &'static str),
    /// A line of each of two pages goes to the other, in one act: whichever file is saved first has given its line away.
    Swap((&'static str, &'static str), (&'static str, &'static str)),
    /// The whole page gets another name: a new file, and the old one goes to the trash. Also one act.
    NewName(&'static str, &'static str),
    Delete(&'static str),
    /// Its old text goes into the trash, and this line is the new page: one act, twice the same file.
    Anew(&'static str, &'static str),
    Pause(u64),
    /// Strikes out whatever is owed for this page.
    StrikeOut(&'static str),
    /// Is it as we know it (T3)?
    Look(&'static str),
    /// What follows is done in the next life, if there is one.
    NextLife,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Deletion {
    Wished,
    Owed(Number),
    Done(Number),
}

#[derive(Default, Clone, Debug)]
struct Page {
    now: Held,
    /// What the last entry that is flushed, or on its way, leads to.
    logged: Held,
    added: BTreeSet<String>,
    removed: BTreeSet<String>,
    /// What it held when the user deleted it.
    deleted: Vec<String>,
}

pub fn held(text: &str) -> Held {
    Some(text.as_bytes().into())
}

fn lines(held: &Held) -> Vec<String> {
    let text = held.as_deref().map(|bytes| String::from_utf8_lossy(bytes).into_owned()).unwrap_or_default();
    text.lines().filter(|l| !l.is_empty()).map(String::from).collect()
}

fn of_lines(lines: &[String]) -> Held {
    held(&lines.iter().map(|l| format!("{l}\n")).collect::<String>())
}

impl Page {
    /// Our change from one text to another.
    fn learn(&mut self, from: &Held, to: &Held) {
        // Who deletes a page removes no lines: they are in the trash.
        let (old, new) = (lines(from), if to.is_some() { lines(to) } else { lines(from) });
        for line in new.iter().filter(|l| !old.contains(l)) {
            self.removed.remove(line);
            self.added.insert(line.clone());
        }
        for line in old.iter().filter(|l| !new.contains(l)) {
            self.added.remove(line);
            self.removed.insert(line.clone());
        }
        if to.is_none() {
            self.added.clear();
            self.deleted = old;
        }
    }

    fn join(&self, theirs: &Held) -> Held {
        let mut all = lines(theirs);
        all.retain(|line| !self.removed.contains(line));
        all.extend(self.added.iter().filter(|line| !all.contains(line)).cloned().collect::<Vec<_>>());
        if theirs.is_none() && all.is_empty() { None } else { of_lines(&all) }
    }
}

/// What the caller believes at the end, to be compared with the files.
#[derive(Default, Debug)]
pub struct Believed {
    pub pages: BTreeMap<String, Option<String>>,
    pub messages: Vec<String>,
    /// Lives that came to their end, and those that could not open the graph.
    pub ends: usize,
    pub not_opened: Vec<String>,
    /// Lines of acts that were refused: they must not have moved.
    pub refused: Vec<(&'static str, &'static str, &'static str)>,
}

pub type Shared = Rc<RefCell<Believed>>;

pub struct Caller {
    env: Env,
    store: Store,
    news: Rc<Receiver<Message>>,
    inbox: Rc<RefCell<VecDeque<Message>>>,
    pages: BTreeMap<FilePath, Page>,
    /// Waiting for `Flushed`: the lines that are safe then.
    in_flight: Option<(Ticket, Vec<FilePath>)>,
    /// Saved without the log; safe when it is finished.
    loose: BTreeMap<FilePath, Number>,
    owed: BTreeMap<FilePath, Number>,
    stuck: bool,
    unread: BTreeSet<FilePath>,
    /// Entries on their way that take in what others wrote, and those that were refused.
    taking: BTreeMap<Ticket, Entry>,
    refused: Vec<Entry>,
    /// Of pages that the user has deleted.
    deletions: BTreeMap<FilePath, Deletion>,
    quiet: bool,
    stopped: bool,
    /// The drive does not tell of all changes; it was last looked at then.
    looks_itself: bool,
    looked: Duration,
    last_answer: Option<Message>,
    believed: Shared,
}

pub fn path(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// What a comparison with the model has to know besides the calls (`Env::note`).
#[allow(dead_code)] // not every test asks
pub enum Told {
    Logged(Logging),
    Loose(Number, Errand),
    Said(Message),
}

/// Room for all that a test says; and so little that new logs are begun all the time.
pub const SMALL: Sizes = Sizes { log: 4096, readers: 1, ..Sizes::USUAL };
pub const TINY: Sizes = Sizes { log: 700, readers: 1, ..Sizes::USUAL };

/// The program under test: does its deeds, and in each life brings to its end what is owed.
pub fn tine(sizes: Sizes, deeds: &'static [Deed], believed: Shared) -> impl Fn(&Env) + 'static {
    move |env| {
        let (sender, news) = channel::<Message>();
        // One call that fails may keep a graph shut, but not for the user who tries again.
        let open = || open_in(env.clone(), Path::new(GRAPH), Path::new(DRAWERS), false, sender.clone(), sizes);
        let mut opened = open().or_else(|_| open()).or_else(|_| open());
        // Where Tine has never been, it cannot begin on a full drive. The user makes room.
        if matches!(&opened, Err(NotOpened::Drawer(why)) if why.kind == Hindrance::Full) && !has_drawer(env) {
            env.sleep(Duration::from_secs(30));
            opened = open();
        }
        drop(sender);
        let (store, opened) = match opened {
            Ok(opened) => opened,
            Err(e) => {
                believed.borrow_mut().not_opened.push(format!("{e:?}"));
                return;
            }
        };
        let mut caller = Caller {
            env: env.clone(),
            store,
            news: Rc::new(news),
            inbox: Rc::default(),
            pages: BTreeMap::new(),
            in_flight: None,
            loose: BTreeMap::new(),
            owed: BTreeMap::new(),
            stuck: false,
            unread: BTreeSet::new(),
            taking: BTreeMap::new(),
            refused: vec![],
            deletions: BTreeMap::new(),
            quiet: true,
            stopped: false,
            looks_itself: !opened.notices,
            looked: env.elapsed(),
            last_answer: None,
            believed: believed.clone(),
        };
        caller.begin(opened);
        let mut lives = deeds.split(|deed| matches!(deed, Deed::NextLife));
        for deed in lives.nth(env.life() as usize).unwrap_or_default() {
            caller.act(*deed);
        }
        caller.end();
    }
}

fn has_drawer(env: &Env) -> bool {
    let is_whole = |name: &str| env.stat(&Path::new(DRAWERS).join(name).join("lock")).is_ok();
    env.list(Path::new(DRAWERS)).is_ok_and(|listed| listed.iter().any(|l| is_whole(&l.name)))
}

impl Caller {
    fn begin(&mut self, opened: Opened) {
        let mut before: BTreeMap<FilePath, Held> = BTreeMap::new();
        for v in opened.versions {
            let old = before.insert(v.path.clone(), v.holds.clone());
            let page = self.pages.entry(v.path).or_default();
            if let (true, Some(old)) = (v.ours, old) {
                page.learn(&old, &v.holds);
            }
        }
        for debt in opened.owed {
            self.quiet = false;
            self.owed.insert(debt.errand.path.clone(), debt.number);
            if debt.errand.to.is_none() {
                // also if the page is begun anew behind it
                self.deletions.insert(debt.errand.path.clone(), Deletion::Owed(debt.number));
            }
            let page = self.pages.entry(debt.errand.path).or_default();
            // The older logs may be forgotten.
            page.learn(&debt.errand.from, &debt.errand.to);
            (page.now, page.logged) = (debt.errand.to.clone(), debt.errand.to);
        }
        // M6: one file has one name, also after another program has changed its capitals.
        for path in opened.files.iter().filter(|path| !self.owed.contains_key(path)) {
            let is_twin = |other: &&FilePath| *other != path && loosely(other.as_str()) == loosely(path.as_str());
            let of_log = self.owed.keys().filter(|other| self.pages[*other].now.is_some());
            let twin = of_log.chain(&opened.files).find(is_twin);
            // Where the drive tells the names apart, the one that is only owed leads nowhere yet.
            let leads_somewhere = |twin: &&FilePath| self.env.stat(Path::new(&format!("{GRAPH}/{twin}"))).is_ok();
            let is_one = |twin: &&FilePath| leads_somewhere(twin) && is_one_name(&self.env, &format!("{GRAPH}/{path}"));
            if let Some(twin) = twin.filter(is_one) {
                panic!("{path} and {twin} are one file");
            }
        }
        let to_read: Vec<FilePath> = opened.files.into_iter().filter(|p| !self.owed.contains_key(p)).collect();
        let to_read: Vec<FilePath> = to_read.into_iter().filter(|p| p.as_str().ends_with(".md")).collect();
        self.unread = to_read.iter().cloned().collect();
        self.store.read(&to_read);
        self.until(|c| c.unread.is_empty());
    }

    // ---- What the user does

    fn page(&mut self, name: &str) -> &mut Page {
        self.pages.entry(path(name)).or_default()
    }

    fn act(&mut self, deed: Deed) {
        if self.stopped {
            return;
        }
        match deed {
            Deed::Type(name, line) => {
                let page = self.page(name);
                let old = page.now.clone();
                page.now = of_lines(&[lines(&old), vec![line.into()]].concat());
                let new = page.now.clone();
                page.learn(&old, &new);
                self.tick();
            }
            Deed::Move(line, from, to) => {
                self.until(|c| c.in_flight.is_none());
                if self.stopped || self.stuck || !lines(&self.page(from).now).iter().any(|l| l == line) {
                    return;
                }
                let without = |held: &Held| lines(held).into_iter().filter(|l| l != line).collect::<Vec<_>>();
                let gains = of_lines(&[without(&self.page(to).now), vec![line.into()]].concat());
                let loses = of_lines(&without(&self.page(from).now));
                if !self.is_done(vec![(to, gains), (from, loses)]) {
                    self.believed.borrow_mut().refused.push((line, from, to));
                }
                self.catch_up();
            }
            Deed::Swap((mine, a), (yours, b)) => {
                self.until(|c| c.in_flight.is_none());
                let has = |c: &mut Self, name, line: &str| lines(&c.page(name).now).iter().any(|l| l == line);
                if self.stopped || self.stuck || !has(self, a, mine) || !has(self, b, yours) {
                    return;
                }
                let new = |held: &Held, out: &str, new: &str| {
                    let stay = lines(held).into_iter().filter(|l| l != out);
                    of_lines(&stay.chain([new.into()]).collect::<Vec<_>>())
                };
                let of_a = new(&self.page(a).now, mine, yours);
                let of_b = new(&self.page(b).now, yours, mine);
                if !self.is_done(vec![(a, of_a), (b, of_b)]) {
                    self.believed.borrow_mut().refused.extend([(mine, a, b), (yours, b, a)]);
                }
                self.catch_up();
            }
            Deed::NewName(from, to) => {
                self.until(|c| c.in_flight.is_none());
                if self.stopped || self.stuck {
                    return;
                }
                let text = self.page(from).now.clone();
                let mut act = vec![(to, text), (from, None)];
                if to.to_lowercase() == from.to_lowercase() {
                    act.reverse(); // on some drives the new file can't be made before (M6)
                }
                self.is_done(act);
                self.catch_up();
            }
            Deed::Delete(name) => {
                self.until(|c| c.in_flight.is_none());
                let page = self.page(name);
                let old = std::mem::take(&mut page.now);
                page.learn(&old, &None);
                self.deletions.insert(path(name), Deletion::Wished);
                self.tick();
            }
            Deed::Anew(name, line) => {
                self.until(|c| c.in_flight.is_none());
                if self.stopped || self.stuck {
                    return;
                }
                self.is_done(vec![(name, None), (name, of_lines(&[line.into()]))]);
                self.catch_up();
            }
            Deed::NextLife => {}
            Deed::Pause(ms) => self.pause(Duration::from_millis(ms)),
            Deed::StrikeOut(name) => {
                self.until(|c| c.in_flight.is_none());
                let owed = self.store.owed();
                let acts: Vec<Number> = owed.iter().filter(|d| d.errand.path == path(name)).map(|d| d.act).collect();
                let numbers: Vec<Number> = owed.iter().filter(|d| acts.contains(&d.act)).map(|d| d.number).collect();
                let ticket = self.store.void(&numbers);
                self.last_answer = None;
                self.wait_for_answer(ticket);
                if let Some(Message::Void(_, struck)) = self.last_answer.take() {
                    assert!(struck.is_empty() || struck == numbers, "half of {numbers:?} is struck out: {struck:?}");
                    // The last first, so that each page ends as it was before its first one.
                    for debt in owed.into_iter().rev().filter(|d| struck.contains(&d.number)) {
                        let Errand { path, from, .. } = debt.errand;
                        let page = self.pages.get_mut(&path).unwrap();
                        let now = std::mem::replace(&mut page.now, from.clone());
                        page.learn(&now, &from);
                        page.logged = from;
                        lines(&now).iter().for_each(|line| self.env.removed(line));
                    }
                }
                self.catch_up();
            }
            Deed::Look(name) => {
                let ticket = self.store.look(&[path(name)]);
                self.last_answer = None;
                self.wait_for_answer(ticket);
                self.catch_up();
            }
        }
    }

    /// T4: an act over several pages, those that gain first, is waited for before anything else is done. `false`: refused.
    fn is_done(&mut self, act: Vec<(&str, Held)>) -> bool {
        let before = self.pages.clone();
        let mut errands = vec![];
        for (name, new) in act {
            let page = self.page(name);
            let old = std::mem::replace(&mut page.now, new.clone());
            page.learn(&old, &new);
            page.logged = new.clone();
            errands.push(Errand { path: path(name), from: old, to: new });
        }
        let ticket = self.log(Entry { errands, ..Entry::default() }).ticket;
        self.quiet = false;
        self.last_answer = None;
        self.wait_for_answer(ticket);
        let is_refused = matches!(self.last_answer, Some(Message::Failed(..)));
        if is_refused {
            self.pages = before;
        }
        !is_refused
    }

    /// Hands in what is not logged yet, all in one entry.
    fn tick(&mut self) {
        if self.in_flight.is_some() || self.stopped {
            return;
        }
        let new = |(_, page): &(&FilePath, &Page)| page.now != page.logged;
        let paths: Vec<FilePath> = self.pages.iter().filter(new).map(|(path, _)| path.clone()).collect();
        for path in paths {
            let page = self.pages.get_mut(&path).unwrap();
            let errand = Errand { path: path.clone(), from: page.logged.clone(), to: page.now.clone() };
            page.logged = page.now.clone();
            self.quiet = false;
            if self.stuck {
                self.save_loosely(errand);
            } else {
                let logging = self.log(Entry { errands: vec![errand], ..Entry::default() });
                self.in_flight = Some((logging.ticket, vec![path]));
                return;
            }
        }
    }

    fn log(&mut self, entry: Entry) -> Logging {
        let deleted: Vec<_> = entry.errands.iter().map(|e| e.to.is_none().then(|| e.path.clone())).collect();
        let logging = self.store.log(entry);
        for (path, number) in deleted.into_iter().zip(&logging.errands) {
            self.deletions.extend(path.map(|path| (path, Deletion::Owed(*number))));
        }
        self.env.note(Told::Logged(logging.clone()));
        logging
    }

    fn save_loosely(&mut self, errand: Errand) {
        let number = self.store.loose(errand.clone());
        self.deletions.extend(errand.to.is_none().then(|| (errand.path.clone(), Deletion::Owed(number))));
        self.loose.insert(errand.path.clone(), number);
        self.env.note(Told::Loose(number, errand));
    }

    fn safe(&mut self, path: &FilePath) {
        for line in lines(&self.pages[path].logged) {
            self.env.wrote(&line);
        }
    }

    // ---- What the store says

    fn take(&mut self, message: Message) {
        let text = match &message {
            Message::Changed(all) => format!("Changed {all:?}"),
            other => format!("{other:?}"),
        };
        self.env.say(&text);
        self.believed.borrow_mut().messages.push(text);
        self.env.note(Told::Said(message.clone()));
        match message {
            Message::Flushed(ticket) => {
                self.taking.remove(&ticket);
                if self.in_flight.as_ref().is_some_and(|f| f.0 == ticket) {
                    let (_, paths) = self.in_flight.take().unwrap();
                    paths.iter().for_each(|path| self.safe(path));
                    self.tick();
                }
            }
            Message::Failed(ticket, _) if self.in_flight.as_ref().is_some_and(|f| f.0 == ticket) => {
                let (_, paths) = self.in_flight.take().unwrap();
                self.stuck = true;
                for path in paths {
                    let page = self.pages.get_mut(&path).unwrap();
                    // As if it had never been handed in. What the file holds the store knows.
                    let errand = Errand { path: path.clone(), from: None, to: page.now.clone() };
                    page.logged = page.now.clone();
                    self.save_loosely(errand);
                }
            }
            Message::Failed(ticket, _) if self.taking.contains_key(&ticket) => {
                self.refused.extend(self.taking.remove(&ticket));
                self.take_in_again();
            }
            Message::Finished(path, number, new) => {
                if self.deletions.get(&path).is_some_and(|d| matches!(d, Deletion::Owed(n) if *n <= number)) {
                    self.deletions.insert(path.clone(), Deletion::Done(number));
                }
                if self.loose.get(&path).is_some_and(|n| *n <= number) {
                    self.loose.remove(&path);
                    self.safe(&path);
                }
                new.into_iter().for_each(|s| self.take_in(s));
            }
            Message::Changed(sightings) => sightings.into_iter().for_each(|s| self.take_in(s)),
            // As the authority: a page that it has written itself meanwhile is not read any more.
            Message::Read(path, _) if !self.unread.contains(&path) => self.env.say(&format!("{path} is known")),
            Message::Read(path, Ok(holds)) => {
                self.unread.remove(&path);
                let page = self.pages.entry(path.clone()).or_default();
                let joined = page.join(&holds);
                (page.now, page.logged) = (joined, holds);
                self.tick();
            }
            Message::Read(path, Err(why)) => {
                self.env.say(&format!("cannot read {path}: {why:?}"));
                self.env.sleep(Duration::from_millis(50)); // somebody may hold it
                self.store.read(&[path]);
            }
            Message::Listed { came, .. } => {
                let pages: Vec<FilePath> = came.into_iter().filter(|p| p.as_str().ends_with(".md")).collect();
                let is_known = |path: &FilePath| self.pages.get(path).is_some_and(|page| page.now.is_some());
                self.unread.extend(pages.iter().filter(|path| !is_known(path)).cloned());
                self.store.read(&pages);
            }
            Message::LogStuck(why) => {
                self.stuck = why.is_some();
                self.take_in_again();
            }
            Message::Quiet => self.quiet = true,
            Message::NoNotices => self.looks_itself = true,
            Message::Broken => panic!("a thread of the store has panicked"),
            Message::Replaced => self.stopped = true,
            Message::Late(_, _, why) => self.stopped |= self.is_gone(&why),
            _ => {}
        }
    }

    fn take_in(&mut self, sighting: Sighting) {
        let deletion = self.deletions.get(&sighting.path).copied();
        let is_owed = matches!(deletion, Some(Deletion::Wished | Deletion::Owed(_)));
        let page = self.pages.entry(sighting.path.clone()).or_default();
        let was_deleted = page.now.is_none();
        let mut kept = vec![];
        if was_deleted || (is_owed && sighting.found == Found::InPlace) {
            // D8: it has taken lines off the page that the user believes to be in the trash, also if he has begun it anew since.
            let there = lines(&sighting.holds);
            let gone: Vec<String> = page.deleted.iter().filter(|l| !there.contains(l)).cloned().collect();
            let text = of_lines(&gone).filter(|_| !gone.is_empty());
            kept.extend(text.map(|text| Unplaced {
                id: self.store.names_kept(),
                belongs_to: sighting.path.to_string(),
                written_as: String::new(),
                text,
            }));
        }
        let (from, to) = match sighting.found {
            // D3: a change doesn't stop a deletion, but goes to the trash with the page.
            Found::InPlace if page.now.is_none() && is_owed => (sighting.holds.clone(), None),
            Found::InPlace => {
                let to = page.join(&sighting.holds);
                (sighting.holds.clone(), to)
            }
            Found::SwappedOut(n) if page.now.is_none() => {
                let is_in_trash = matches!(deletion, Some(Deletion::Owed(d) | Deletion::Done(d)) if d == n);
                let mut new = lines(&sighting.holds);
                new.retain(|l| !is_in_trash && !page.removed.contains(l) && !page.deleted.contains(l));
                (None, of_lines(&new).filter(|_| !new.is_empty()))
            }
            Found::SwappedOut(_) => {
                let mut all = lines(&page.now);
                let new = lines(&sighting.holds);
                all.extend(
                    new.into_iter().filter(|l| !page.removed.contains(l) && !all.contains(l)).collect::<Vec<_>>(),
                );
                (page.logged.clone(), of_lines(&all))
            }
        };
        let changes = from != to;
        // What came out of an earlier errand has to go to the trash, too: the deletion is logged anew, from it (19).
        let again = was_deleted && is_owed && to.is_some() && matches!(sighting.found, Found::SwappedOut(_));
        (page.now, page.logged) = (to.clone().filter(|_| !again), to.clone());
        self.quiet = false;
        let errands = if changes { vec![Errand { path: sighting.path, from, to }] } else { vec![] };
        self.hand_in(Entry { errands, kept, taken_in: vec![sighting.id], ..Entry::default() });
        self.tick();
    }

    fn hand_in(&mut self, entry: Entry) {
        let ticket = self.log(entry.clone()).ticket;
        self.taking.insert(ticket, entry);
    }

    /// For good, as a test has put another in its place: a drive that errs may look so once, and is tried again.
    fn is_gone(&self, why: &Why) -> bool {
        why.kind == Hindrance::FolderGone && !self.env.files("/aside").is_empty()
    }

    /// As if it had never been handed in; meanwhile more may have been typed.
    fn take_in_again(&mut self) {
        for mut entry in if self.stuck { vec![] } else { std::mem::take(&mut self.refused) } {
            for errand in &mut entry.errands {
                errand.to = self.pages[&errand.path].now.clone();
            }
            self.hand_in(entry);
        }
    }

    // ---- Waiting

    /// Everything that has come so far.
    fn catch_up(&mut self) {
        while let Some(message) = self.next() {
            self.take(message);
        }
        if self.looks_itself && self.env.elapsed() >= self.looked + Duration::from_secs(3) {
            self.looked = self.env.elapsed();
            self.store.look_everywhere(&[]);
        }
    }

    fn next(&mut self) -> Option<Message> {
        let waiting = self.inbox.borrow_mut().pop_front();
        waiting.or_else(|| self.news.try_recv().ok())
    }

    fn wait(&self) {
        let (news, inbox) = (self.news.clone(), self.inbox.clone());
        self.env.wait_for(move || {
            inbox.borrow_mut().extend(news.try_recv().ok());
            !inbox.borrow().is_empty()
        });
    }

    fn until(&mut self, done: impl Fn(&Caller) -> bool) {
        self.catch_up();
        while !done(self) && !self.stopped {
            self.wait();
            self.catch_up();
        }
    }

    /// Other messages stay where they are, but for those that end everything.
    fn wait_for_answer(&mut self, wanted: Ticket) {
        let mut others = VecDeque::new();
        loop {
            while let Some(message) = self.next() {
                let is_it = match &message {
                    Message::Flushed(t) | Message::Failed(t, _) | Message::Void(t, _) | Message::Looked(t, _) => {
                        *t == wanted
                    }
                    _ => false,
                };
                self.stopped |= match &message {
                    Message::Replaced => true,
                    Message::Late(_, _, why) => self.is_gone(why),
                    _ => false,
                };
                if is_it {
                    self.env.say(&format!("{message:?}"));
                    self.env.note(Told::Said(message.clone()));
                    self.last_answer = Some(message);
                } else {
                    others.push_back(message);
                }
            }
            if self.last_answer.is_some() || self.stopped {
                break;
            }
            self.wait();
        }
        self.inbox.borrow_mut().extend(others);
    }

    fn pause(&mut self, time: Duration) {
        let until = self.env.elapsed() + time;
        while self.env.elapsed() < until {
            self.env.sleep((time / 20).max(Duration::from_millis(300)).min(until - self.env.elapsed()));
            self.catch_up();
        }
    }

    /// Until all is saved, and what was swapped out has stood still.
    fn end(mut self) {
        let mut is_calm = false;
        loop {
            self.until(|c| c.quiet && c.unread.is_empty() && c.in_flight.is_none() && c.loose.is_empty());
            let heard = self.believed.borrow().messages.len();
            self.pause(Duration::from_secs(65)); // what fails is tried every thirty seconds, and may fail twice
            if self.stopped || is_calm && self.believed.borrow().messages.len() == heard {
                break;
            }
            // a thread may have slept all the while with half a list in its hands
            if self.believed.borrow().messages.len() == heard {
                self.env.nobody_lags();
                is_calm = true;
                // no notice came of what another program wrote: Tine sees it when it comes to the front (D12)
                if self.env.has_missed_notices() {
                    self.store.look_everywhere(&[]);
                }
            }
        }
        // Whoever was replaced knows nothing of what came after.
        if self.stopped {
            return;
        }
        let text = |held: &Held| held.as_deref().map(|bytes| String::from_utf8_lossy(bytes).into_owned());
        let pages = self.pages.iter().map(|(path, page)| (path.to_string(), text(&page.now))).collect();
        self.believed.borrow_mut().pages = pages;
        let Caller { store, news, env, believed, .. } = self;
        store.close();
        let closed = Rc::new(RefCell::new(false));
        env.wait_for(move || {
            let mut closed = closed.borrow_mut();
            *closed |= news.try_iter().any(|m| m == Message::Closed);
            *closed
        });
        believed.borrow_mut().ends += 1;
    }
}

/// Where the user finds his texts: on pages, in the trash, among the kept texts. Not: in the log, or under a number.
pub fn places(sim: &Sim) -> Vec<Place> {
    let env = sim.env();
    let mut all: Vec<Place> =
        ["pages", "journals", "logseq/.recycle"].map(|f| Place::plain(&format!("{GRAPH}/{f}"))).into();
    let kept: BTreeSet<String> = env
        .files(DRAWERS)
        .into_iter()
        .filter_map(|f| f.split_once("/kept/").map(|(drawer, _)| format!("{drawer}/kept")))
        .collect();
    all.extend(kept.iter().map(|folder| Place::plain(folder)));
    all
}

/// The files hold what the caller believes and, if it has to be `tidy`, nothing of ours is left lying about.
/// What the file of this very name holds. A drive may open one that is spelled in other capitals, too.
pub fn text_of(env: &Env, path: &str) -> Option<String> {
    let (folder, name) = path.rsplit_once('/').unwrap();
    let names: Vec<String> = env.list(Path::new(folder)).unwrap_or_default().into_iter().map(|one| one.name).collect();
    let in_others = names.iter().any(|other| other.to_lowercase() == name.to_lowercase());
    if in_others && !names.iter().any(|other| other == name) { None } else { env.text(path) }
}

/// The same for names that some drives take for one.
fn loosely(name: &str) -> String {
    name.nfd().collect::<String>().to_lowercase()
}

fn is_one_name(env: &Env, path: &str) -> bool {
    let (folder, name) = path.rsplit_once('/').unwrap();
    let listed = env.list(Path::new(folder)).unwrap_or_default();
    listed.iter().filter(|one| loosely(&one.name) == loosely(name)).count() < 2
}

pub fn settled(sim: &Sim, believed: &Believed, tidy: bool) -> Result<(), String> {
    let env = sim.env();
    if !believed.not_opened.is_empty() {
        return Err(format!("not opened: {:?}", believed.not_opened));
    }
    if believed.ends == 0 {
        return Err("no life came to its end".into());
    }
    for (path, text) in &believed.pages {
        let alike = |other: &str| loosely(other) == loosely(path);
        let of_another = believed.pages.iter().any(|(other, text)| other != path && alike(other) && text.is_some());
        let place = format!("{GRAPH}/{path}");
        // Where the drive takes both names for one, the other page has the file, however it is spelled.
        let there = if text.is_none() && of_another && is_one_name(&env, &place) { None } else { env.text(&place) };
        if there != *text {
            return Err(format!("{path} holds {there:?}, but the caller believes {text:?}"));
        }
    }
    // T4: an act that was refused has not happened, and does not happen at a later start.
    for (line, from, to) in &believed.refused {
        let holds = |name| env.text(&format!("{GRAPH}/{}", path(name).as_str())).is_some_and(|t| t.contains(line));
        if holds(*to) || !holds(*from) {
            return Err(format!("the move of {line:?} from {from} to {to} was refused, and still it has happened"));
        }
    }
    // Half-written files go at the next start (14, M6).
    let mut left = env.files(&format!("{GRAPH}/logseq/.tine-tmp"));
    left.retain(|name| !name.ends_with(".part"));
    if tidy && !left.is_empty() {
        return Err(format!("left behind: {left:?}"));
    }
    Ok(())
}
