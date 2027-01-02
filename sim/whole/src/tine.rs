//! The program: the authority over the store, its queue, and the windows, which live and die with it (N3).

use crate::case::Case;
use crate::command::Command;
use crate::plugin::Plugin;
use crate::window::{Deed, Window};
use crate::words::{Words, words_and_rests, words_of};
use crate::{DRAWERS, GRAPH, PAGES};
use acts::{Accepted, Answers, Hello, News, OfCore, Step, UndoWhich, What};
use authority::{Authority, Closed, Message, Out, Time, Writer};
use page::{Day, Moment};
use rules::{Change, PageId};
use sim_world::{Clock, Env};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use store::{
    BackupWish, Entry, Errand, FilePath, Held, Hindrance, KeptId, Logging, NotOpened, Number, Older, Reading, Store,
    Ticket, Unplaced, VersionId, Why,
};

/// The store, and what the tests have to know of the entries it is given.
struct Watched {
    store: Store,
    on_the_way: Rc<RefCell<Entries>>,
}

#[derive(Default)]
struct Entries {
    /// The texts that are safe when this is flushed.
    logged: BTreeMap<Ticket, String>,
    /// Or when this is finished.
    loose: BTreeMap<Number, String>,
}

fn text_of(held: &Held) -> String {
    held.as_deref().map(|bytes| String::from_utf8_lossy(bytes).into_owned()).unwrap_or_default()
}

impl Writer for Watched {
    fn log(&self, entry: Entry) -> Logging {
        let texts = entry.errands.iter().map(|e| text_of(&e.to));
        let kept = entry.kept.iter().map(|k| text_of(&Some(k.text.clone())));
        let all: Vec<String> = texts.chain(kept).collect();
        let logging = self.store.log(entry);
        self.on_the_way.borrow_mut().logged.insert(logging.ticket, all.join("\n"));
        logging
    }
    fn void(&self, errands: &[Number]) -> Ticket {
        self.store.void(errands)
    }
    fn loose(&self, errand: Errand) -> Number {
        let text = text_of(&errand.to);
        let number = self.store.loose(errand);
        self.on_the_way.borrow_mut().loose.insert(number, text);
        number
    }
    fn hurry(&self, files: Option<&[FilePath]>) {
        self.store.hurry(files);
    }
    fn goes_on(&self, files: &[&FilePath], goes_on: bool) {
        self.store.goes_on(files, goes_on);
    }
    fn look(&self, files: &[FilePath]) -> Ticket {
        self.store.look(files)
    }
    fn look_everywhere(&self, first: &[FilePath]) {
        self.store.look_everywhere(first);
    }
    fn reread(&self, first: &[FilePath]) -> Ticket {
        self.store.reread(first)
    }
    fn read(&self, files: &[FilePath]) {
        self.store.read(files);
    }
    fn names_kept(&self) -> KeptId {
        self.store.names_kept()
    }
    fn keep_last_cut(&self, what: Unplaced) -> Ticket {
        self.store.keep_last_cut(what)
    }
    fn kept(&self) -> Ticket {
        self.store.kept()
    }
    fn renamed(&self, names: &[(String, String)]) {
        self.store.renamed(names);
    }
    fn forget(&self, text: KeptId) -> Ticket {
        self.store.forget(text)
    }
    fn trash(&self) -> Ticket {
        self.store.trash()
    }
    fn put_back(&self, name: &str, to: FilePath) -> Ticket {
        self.store.put_back(name, to)
    }
    fn discard(&self, path: FilePath) -> Ticket {
        self.store.discard(path)
    }
    fn add(&self, name: &str, content: Box<dyn std::io::Read + Send>, approved: Option<&std::path::Path>) -> Ticket {
        self.store.add(name, content, approved)
    }
    fn backup(&self, wish: BackupWish) -> Ticket {
        self.store.backup(wish)
    }
    fn backups(&self) -> Ticket {
        self.store.backups()
    }
    fn backups_of_others(&self) -> Ticket {
        self.store.backups_of_others()
    }
    fn remove_backups_of(&self, drawer: &str) -> Ticket {
        self.store.remove_backups_of(drawer)
    }
    fn read_backup(&self, drawer: Option<&str>, name: &str, only: Option<&FilePath>) -> Ticket {
        self.store.read_backup(drawer, name, only)
    }
    fn in_backups(&self, path: &FilePath) -> Ticket {
        self.store.in_backups(path)
    }
    fn versions(&self, path: &FilePath, reading: Reading) -> Ticket {
        self.store.versions(path, reading)
    }
    fn took_back(&self, all: Vec<Older>, words: fn(&FilePath, &[u8]) -> store::Words) -> Ticket {
        self.store.took_back(all, words)
    }
    fn read_version(&self, path: &FilePath, id: &VersionId) -> Ticket {
        self.store.read_version(path, id)
    }
    fn empty(&self, page: Option<&FilePath>, belongs_to: &str) -> Ticket {
        self.store.empty(page, belongs_to)
    }
    fn replace(&self, files: Vec<(FilePath, Arc<[u8]>)>, note: Arc<[u8]>) -> Ticket {
        self.store.replace(files, note)
    }
    fn strike_copy(&self) {
        self.store.strike_copy();
    }
    fn strike(&self) {
        self.store.strike();
    }
}

/// What the last life believed at its end.
#[derive(Default, Debug)]
pub(crate) struct Ended {
    pub(crate) texts: BTreeMap<String, String>,
    pub(crate) lives: usize,
    pub(crate) not_opened: Vec<String>,
}

/// The words that one thing has brought onto the pages.
struct Brought {
    words: BTreeSet<String>,
    /// It was a kept text that was put back.
    was_kept: bool,
}

pub(crate) struct Tine {
    env: Env,
    authority: Authority<Watched>,
    on_the_way: Rc<RefCell<Entries>>,
    queue: Sender<Message>,
    came: Receiver<Message>,
    wake: Option<Duration>,
    closed: Option<Closed>,
    is_replaced: bool,
    /// Two that do not know of each other take in what the other one has saved in the middle of a word; and so does one that
    /// remembers no versions (D11).
    may_tear_words: bool,
    /// Each Undo and each deletion that has no answer yet, with all words that have stood there since it was wished: it may
    /// be done long before it is answered.
    taking_away: BTreeMap<(acts::Sender, u64), (What, BTreeSet<String>)>,
    /// The words that came onto the pages by each thing that was done in a window, a Redo or an Undo too: what is taken
    /// back is one of these, and never what another program wrote (T8).
    brought: Vec<Brought>,
    /// The pastes and the kept texts put back that have no answer yet: each may come beside what stands there still.
    puts: BTreeMap<(acts::Sender, u64), What>,
    /// The same of cuts; and the words that the last one took, which are kept until the next (C11).
    cuts: BTreeSet<(acts::Sender, u64)>,
    cut: BTreeSet<String>,
    /// Each cut that was done, as a step: one that is taken back brings something, or it is not used up (T8).
    cut_steps: BTreeSet<Step>,
    /// The revisions that left all text as it was. Their news come later, when they are in the log.
    idle: BTreeSet<u64>,
    windows: Vec<Window>,
    commands: Vec<Command>,
    plugin: Plugin,
    words: Words,
}

fn time(env: &Env) -> Time {
    Time { since_start: env.elapsed(), moment: moment(env) }
}
fn moment(env: &Env) -> Moment {
    let second = env.elapsed().as_secs() + 9 * 3600;
    let day = Day::new(2026, 3, 2 + (second / 86_400) as u8).unwrap();
    let [hour, minute, second] = [second / 3600 % 24, second / 60 % 60, second % 60].map(|n| n as u8);
    Moment { day, hour, minute, second }
}

/// Opens the graph, lets hands work in the windows, waits until all is calm, compares, and closes.
pub(crate) fn tine(case: Case, words: Words, ended: Rc<RefCell<Ended>>) -> impl Fn(&Env) + 'static {
    move |env| {
        let mut opened = Tine::open(env, &case, &words);
        // on a full drive it says so and ends, and he starts it again when there is room
        while let Err(NotOpened::Drawer(Why { kind: Hindrance::Full, .. })) = opened {
            env.sleep(Duration::from_secs(10));
            opened = Tine::open(env, &case, &words);
        }
        let mut tine = match opened {
            Ok(tine) => tine,
            Err(why) => return ended.borrow_mut().not_opened.push(format!("{why:?}")),
        };
        for i in 0..case.windows {
            let names = case.shown.get(i).copied().unwrap_or(&PAGES).iter().map(|n| (*n).into()).collect();
            tine.opens_a_window((b'p' + i as u8) as char, case.losses, names);
        }
        tine.until(|t| t.windows.iter().all(Window::is_ready));
        tine.commands_add(case.adds);
        tine.hands(&case);
        // Others may still write, and what is owed has its pauses.
        tine.passes(case.rest);
        if case.walk_away {
            // a press waits for its plugin however long that takes (T17), also one whose first sending was lost
            tine.until(|t| t.plugin.is_calm() && !t.windows.iter().any(Window::has_pressed));
            let end = env.elapsed() + Duration::from_secs(10);
            // Give the messages already in flight time to arrive. A lost answer cannot move the deadline.
            tine.until(|t| t.env.elapsed() >= end || t.windows.iter().all(Window::is_calm));
            tine.passes(Duration::from_secs(2).min(end.saturating_sub(env.elapsed())));
            tine.check_files();
            tine.passes(end.saturating_sub(env.elapsed()));
            tine.check_files();
            assert!(tine.windows.iter().all(Window::is_calm), "a window still waits after the deadline");
        }
        tine.until(|t| {
            t.windows.iter().all(Window::is_calm) && t.commands.iter().all(|c| c.is_answered) && t.plugin.is_calm()
        });
        tine.windows_agree();
        let Some(texts) = tine.closes() else { return };
        let mut ended = ended.borrow_mut();
        ended.texts = texts;
        ended.lives += 1;
    }
}

impl Tine {
    fn open(env: &Env, case: &Case, words: &Words) -> Result<Self, NotOpened> {
        let (queue, came) = channel();
        let open =
            || store::open_in(env.clone(), Path::new(GRAPH), Path::new(DRAWERS), false, queue.clone(), case.sizes);
        // One call that fails may keep a graph shut, but not for a user who tries again.
        let (store, opened) = open().or_else(|_| open()).or_else(|_| open())?;
        let on_the_way = Rc::<RefCell<Entries>>::default();
        let store = Watched { store, on_the_way: on_the_way.clone() };
        let (mut authority, out) = Authority::new(store, opened, time(env));
        authority.backs_up_from(case.many);
        let (env, words) = (env.clone(), words.clone());
        words.begins_a_life();
        let plugin = Plugin::new(&env, authority.connect_command(), &words);
        let mut tine = Tine {
            env,
            authority,
            on_the_way,
            queue,
            came,
            wake: None,
            closed: None,
            is_replaced: false,
            may_tear_words: case.second || case.any_time(),
            taking_away: BTreeMap::new(),
            brought: vec![],
            puts: BTreeMap::new(),
            cuts: BTreeSet::new(),
            cut: BTreeSet::new(),
            cut_steps: BTreeSet::new(),
            idle: BTreeSet::new(),
            windows: vec![],
            commands: vec![],
            plugin,
            words,
        };
        tine.carries_out(out);
        Ok(tine)
    }

    fn opens_a_window(&mut self, sign: char, losses: usize, names: Vec<String>) {
        let hello: Hello = self.authority.connect();
        self.windows.push(Window::new(&self.env, hello, sign, self.words.clone(), losses, names, self.plugin.me));
    }

    // ---- The queue

    fn carries_out(&mut self, out: Out) {
        for work in out.work {
            let queue = self.queue.clone();
            self.env.spawn(move |env| {
                env.pause();
                let _ = queue.send(Message::Done(work.run()));
            });
        }
        self.wake = out.wake;
        self.closed = out.closed.or(self.closed.take());
        for (sender, news) in out.news {
            if let Some(window) = self.windows.iter_mut().find(|w| w.me == sender) {
                window.is_told(news);
            } else if let Some(command) = self.commands.iter_mut().find(|c| c.me == sender) {
                command.is_told(&news);
            } else {
                let pages: BTreeSet<PageId> = self.windows.iter().flat_map(Window::shown_pages).collect();
                let pages: Vec<PageId> = pages.into_iter().collect();
                let words = self.plugin.is_told(&news, &pages, moment(&self.env));
                self.brought.extend(words.map(|words| Brought { words, was_kept: false }));
            }
        }
    }

    fn takes(&mut self, message: Message) {
        if let Message::Store(message) = &message {
            self.env.say(&format!("{message:?}"));
            self.is_replaced |= *message == store::Message::Replaced;
            let mut entries = self.on_the_way.borrow_mut();
            let safe = match message {
                store::Message::Flushed(ticket) => entries.logged.remove(ticket),
                store::Message::Finished(_, number, _) => entries.loose.remove(number),
                _ => None,
            };
            safe.iter().for_each(|text| self.words.is_safe(&self.env, text));
        }
        if let Message::Submit { sender, number, wish } = &message
            && matches!(wish.what, What::Paste(_) | What::OfCore(OfCore::PutBack(_)))
        {
            self.puts.insert((*sender, *number), wish.what.clone());
        }
        if let Message::Submit { sender, number, wish: acts::Wish { what: What::Cut(_), .. } } = &message {
            self.cuts.insert((*sender, *number));
        }
        if let Message::Submit { sender, number, wish } = &message
            && matches!(
                wish.what,
                What::OfCore(OfCore::Undo(_) | OfCore::Redo(_) | OfCore::Restore(_))
                    | What::Delete(_)
                    | What::DeletePage(_)
            )
        {
            self.taking_away.insert((*sender, *number), (wish.what.clone(), BTreeSet::new()));
        }
        let stood = self.all_text();
        let (there, rests) = words_and_rests(&stood);
        self.words.have_stood(&rests);
        let there: BTreeSet<String> = there.into_iter().collect();
        if !self.taking_away.is_empty() {
            self.taking_away.values_mut().for_each(|(_, before)| before.extend(there.iter().cloned()));
        }
        let revision = self.authority.snapshot().revision + 1;
        let out = self.authority.take(message, time(&self.env));
        if let Some(place) = sim_world::survived_panic() {
            panic!("Tine broke down at {place}");
        }
        if self.authority.snapshot().revision == revision && self.all_text() == stood {
            self.idle.insert(revision);
        }
        out.news.iter().for_each(|(_, news)| self.windows.iter().for_each(|window| window.is_decided(news)));
        out.news.iter().for_each(|(_, news)| self.brings_back(news, &there));
        out.news.iter().for_each(|(_, news)| self.comes_from_a_file(news));
        out.news.iter().for_each(|(_, news)| self.has_taken_away(news));
        out.news.iter().for_each(|(_, news)| self.wakes(news, &there));
        if out.news.iter().any(|(_, news)| self.is_done_here(news)) {
            let after = words_of(&self.all_text());
            self.has_cut(&out.news, &there, &after);
            let twice = |w: &String| after.iter().filter(|word| *word == w).count() > 1;
            let new: BTreeSet<String> = after.iter().filter(|w| !there.contains(*w)).cloned().collect();
            let mut was_kept = false;
            for (_, news) in &out.news {
                if let News::Accepted(Accepted { answers: Answers::Wish { sender, number }, edit, .. }) = news
                    && let Some(what) = self.puts.remove(&(*sender, *number))
                {
                    let put = edit.0.iter().filter_map(|c| match c {
                        Change::Put { blocks, .. } => Some(blocks),
                        _ => None,
                    });
                    let put: Vec<&str> = put.flatten().map(|b| &*b.text).collect();
                    put.iter().for_each(|text| self.words.are_put(text));
                    let put = put.into_iter().map(words_of);
                    let is_kept = matches!(what, What::OfCore(_));
                    // The first of them may have come only just before, with the same message. And who has typed in a row of a
                    // page that went, and is heard only after that page was put back, brings his row along.
                    self.words.stand_twice(put.flatten().filter(|w| is_kept || there.contains(w) || twice(w)));
                    was_kept |= is_kept;
                }
            }
            self.brought.extend((!new.is_empty()).then_some(Brought { words: new, was_kept }));
        }
        self.carries_out(out);
        self.words.are_seen(|| {
            let pages = &self.authority.snapshot().pages;
            pages.iter().filter_map(|p| self.authority.text_of(p.id)).collect()
        });
    }

    /// Something else is cut: what was cut before it and stands on no page is nobody's any more.
    fn has_cut(&mut self, news: &[(acts::Sender, News)], before: &BTreeSet<String>, after: &[String]) {
        for (_, news) in news {
            let News::Accepted(Accepted { answers: Answers::Wish { sender, number }, revision, .. }) = news else {
                continue;
            };
            // one that is sent twice is answered twice, the second time perhaps behind the paste
            if !self.cuts.remove(&(*sender, *number)) || !self.cut_steps.insert(Step(*revision)) {
                continue;
            }
            // what was typed there may have come only just before the cut, with the same message
            let all = before.iter().cloned().chain(self.words.forgotten());
            let went = all.filter(|w| !after.contains(w)).collect();
            let old = std::mem::replace(&mut self.cut, went);
            old.iter().filter(|w| !after.contains(w)).for_each(|w| self.words.is_gone(&self.env, w));
        }
    }

    /// Another program saves the copy it had read, with the beginning of a word that has its end here by now: both stay.
    fn comes_from_a_file(&self, news: &News) {
        let News::Accepted(Accepted { answers: Answers::Nobody, edit, .. }) = news else { return };
        for change in &edit.0 {
            match change {
                Change::Put { blocks, .. } => blocks.iter().for_each(|block| self.words.are_put(&block.text)),
                Change::Type { text, .. } => self.words.are_put(text),
                _ => {}
            }
        }
    }

    /// What was cut may have been pasted before the Undo of the cut is done: it is wished for at both places.
    fn brings_back(&self, news: &News, there: &BTreeSet<String>) {
        let News::Accepted(Accepted { answers: Answers::Wish { sender, number }, revision, .. }) = news else { return };
        let Some((What::OfCore(OfCore::Undo(UndoWhich { step, .. })), _)) = self.taking_away.get(&(*sender, *number))
        else {
            return;
        };
        let after = words_of(&self.all_text());
        let is_twice = |w: &&String| there.contains(*w) && after.iter().filter(|word| word == w).count() > 1;
        self.words.stand_twice(self.cut.iter().filter(is_twice).cloned());
        if let Some(step) = step {
            let is_idle = self.cut_steps.contains(step) && self.idle.contains(revision);
            assert!(!is_idle, "a cut is taken back, and nothing comes: {step:?}");
        }
    }

    /// A line that another program has taken away comes back when somebody writes in it. It may have put its words into a line
    /// of its own meanwhile (subagent-tasks/foreign-stories.md, R6).
    fn wakes(&self, news: &News, there: &BTreeSet<String>) {
        let News::Accepted(Accepted { answers: Answers::Wish { .. }, edit, .. }) = news else { return };
        if !edit.0.iter().any(|change| matches!(change, Change::Wake { blocks, .. } if !blocks.is_empty())) {
            return;
        }
        let after = words_of(&self.all_text());
        let is_twice = |w: &&String| after.iter().filter(|word| word == w).count() > 1;
        self.words.stand_twice(there.iter().filter(is_twice).cloned());
    }

    fn is_done_here(&self, news: &News) -> bool {
        let News::Accepted(Accepted { answers: Answers::Wish { sender, .. }, .. }) = news else { return false };
        self.windows.iter().any(|w| w.me == *sender)
    }

    /// If an Undo or a deletion is done with this: the words that went may go. An Undo and a Redo take back what one thing
    /// done here has brought, and nothing else; a deletion takes only what its window has seen, also in a fold (C6).
    fn has_taken_away(&mut self, news: &News) {
        let News::Accepted(Accepted { answers: Answers::Wish { sender, number }, .. }) = news else { return };
        let Some((what, mut all)) = self.taking_away.remove(&(*sender, *number)) else { return };
        let after = words_of(&self.all_text());
        if matches!(what, What::OfCore(OfCore::Restore(_))) {
            all.clear(); // what stood there is in the backup made before, or is kept
        }
        if matches!(what, What::OfCore(OfCore::Undo(_) | OfCore::Redo(_))) {
            // what an Undo before this one has taken is no part of it
            all.retain(|w| !after.contains(w) && !self.words.has_gone(w));
            let of_all = |step: &&Brought| step.words.intersection(&all).count();
            // the kept text is kept again (C12)
            let step = self.brought.iter().max_by_key(of_all).filter(|step| !step.was_kept);
            let step = step.map(|step| step.words.clone()).unwrap_or_default();
            if matches!(what, What::OfCore(OfCore::Redo(_))) {
                self.cut.extend(all.difference(&step).cloned()); // of a cut: they are kept until the next (C11)
            }
            all.retain(|w| step.contains(w));
        }
        if !matches!(what, What::Delete(_)) {
            // The last letters came only just before the Undo, or come after it.
            all.extend(self.words.forgotten());
            all.extend(self.windows.iter().flat_map(Window::begun));
            self.words.is_refused();
        }
        all.iter().filter(|w| !after.contains(w)).for_each(|w| self.words.is_gone(&self.env, w));
    }

    fn all_text(&self) -> String {
        let ids: Vec<_> = self.authority.snapshot().pages.iter().map(|p| p.id).collect();
        ids.into_iter().filter_map(|id| self.authority.text_of(id)).collect()
    }

    /// Everything that can be done at this moment.
    fn goes_on(&mut self) {
        let mut ticks = 0;
        loop {
            let now = self.env.elapsed();
            if let Ok(message) = self.came.try_recv() {
                self.takes(message);
            } else if self.wake.is_some_and(|wake| wake <= now) {
                ticks += 1;
                assert!(ticks < 100, "the authority wants to be woken again and again, and nothing comes of it");
                self.takes(Message::Tick);
            } else if let Some(message) = self.windows.iter_mut().find_map(Window::arrives) {
                self.takes(message);
            } else if let Some(message) = self.commands.iter_mut().find_map(Command::arrives) {
                self.takes(message);
            } else if let Some(message) = self.plugin.arrives() {
                let is_off = matches!(message, Message::Gone { .. });
                self.takes(message);
                if is_off {
                    self.plugin.is_switched_on_again(self.authority.connect_command());
                    self.windows.iter_mut().for_each(|w| w.plugin = self.plugin.me);
                }
            } else {
                break;
            }
        }
        self.windows.iter_mut().for_each(Window::goes_on);
    }

    /// Time passes, at most until then.
    fn sleeps(&self, until: Duration) {
        let now = self.env.elapsed();
        // The store does not say when it has sent something.
        let looks = now + Duration::from_millis(25);
        let next = self
            .windows
            .iter()
            .filter_map(Window::next)
            .chain(self.plugin.next())
            .chain(self.wake)
            .chain([until, looks])
            .min()
            .unwrap();
        self.env.sleep(next.saturating_sub(now).max(Duration::from_millis(1)));
    }

    fn until(&mut self, is_so: impl Fn(&Self) -> bool) {
        loop {
            self.goes_on();
            if is_so(self) || self.is_replaced {
                return;
            }
            self.sleeps(Duration::MAX);
        }
    }

    fn passes(&mut self, time: Duration) {
        let end = self.env.elapsed() + time;
        self.until(|t| t.env.elapsed() >= end);
    }

    // ---- The hands

    fn commands_add(&mut self, n: usize) {
        for _ in 0..n {
            self.until(|t| t.authority.snapshot().pages.iter().any(|p| p.name == PAGES[0]));
            let snapshot = self.authority.snapshot();
            let Some(page) = snapshot.pages.iter().find(|p| p.name == PAGES[0]) else { return };
            let hello = self.authority.connect_command();
            self.commands.push(Command::new(&self.env, hello, &self.words, page.id, moment(&self.env)));
            let pause = [1200, 0, 20, 200][self.env.choose(4)];
            self.passes(Duration::from_millis(pause));
        }
    }

    fn hands(&mut self, case: &Case) {
        let mut script = if self.env.life() == 0 { case.script.iter() } else { [].iter() };
        let mut by_chance = case.by_chance;
        loop {
            let (i, deed, row) = if let Some(step) = script.next() {
                *step
            } else if by_chance > 0 {
                by_chance -= 1;
                (self.env.choose(case.windows), Deed::ALL[self.env.choose(Deed::ALL.len())], self.env.choose(8))
            } else {
                break;
            };
            if self.is_replaced {
                return;
            }
            if deed == Deed::Waits {
                self.passes(Duration::from_secs(8));
                continue;
            }
            // One hand does one thing at a time.
            while self.windows[i].is_busy() && !self.is_replaced {
                self.hands_type();
            }
            let now = moment(&self.env);
            let done = self.windows[i].does(deed, row, now);
            self.env.say(&format!(
                "{} {deed:?} in row {row}{}",
                (b'p' + i as u8) as char,
                if done { "" } else { ": not possible" }
            ));
            let pause = [0, 40, 400, 1200][self.env.choose(4)];
            let end = self.env.elapsed() + Duration::from_millis(pause);
            while self.env.elapsed() < end && !self.is_replaced {
                self.hands_type();
            }
        }
        while self.windows.iter().any(Window::is_busy) && !self.is_replaced {
            self.hands_type();
        }
    }

    /// The next letter in every window, and a moment for all else.
    fn hands_type(&mut self) {
        let now = moment(&self.env);
        self.windows.iter_mut().for_each(|w| w.types_on(now));
        self.passes(Duration::from_millis(20));
    }

    // ---- The end

    /// What the pages are called now that are shown somewhere.
    fn names(&self) -> Vec<String> {
        let pages: BTreeSet<PageId> = self.windows.iter().flat_map(Window::shown_pages).collect();
        let directory = &self.authority.snapshot().directory;
        let names: BTreeSet<&str> = pages.into_iter().map(|page| directory.name_of(page).unwrap()).collect();
        names.into_iter().map(str::to_owned).collect()
    }

    /// Of a page that a new window does not show, as its name leads to another one, there is nothing but the name (B44).
    fn is_only_a_name(&self, page: PageId) -> bool {
        let snapshot = self.authority.snapshot();
        let page = snapshot.pages.get(page).unwrap();
        // or it got a file again, as somebody still wrote there when it had gone into the other: two of one name
        let leads_to = snapshot.directory.name_of(page.id).map(|name| snapshot.directory.page_named(name));
        if matches!(leads_to, Some(page::Answer::Is(Some(other))) if other != page.id) {
            return true;
        }
        page.file.is_none() && page.blocks().all(|b| b.text().trim().is_empty())
    }

    /// All show what a new window shows, and what the files will say has no torn word.
    fn windows_agree(&mut self) {
        if self.is_replaced {
            return; // the other one goes on from the log and the files
        }
        // As a user sees them, the cursors still in their rows; and once more when those are left.
        self.opens_a_window('m', 0, self.names());
        self.until(|t| t.windows.iter().all(Window::is_calm));
        let new = self.windows.last().unwrap();
        let pages = &self.authority.snapshot().pages;
        let is_on = |page, block| pages.get(page).is_some_and(|p| p.position(block).is_some());
        for (i, one) in self.windows.iter().enumerate() {
            assert!(one.shown_pages().all(|p| new.shown_pages().any(|n| n == p) || self.is_only_a_name(p)));
            let (is, is_to) = (one.shows(new), new.shows(one));
            assert!(
                one.shows_with_its_cursor(new, is_on),
                "window {i} shows, with its cursor, {is:?}, a new one {is_to:?}"
            );
        }
        let now = moment(&self.env);
        self.windows.iter_mut().for_each(|w| w.leaves(now));
        self.until(|t| t.windows.iter().all(Window::is_calm));
        self.opens_a_window('n', 0, self.names());
        self.until(|t| t.windows.iter().all(Window::is_calm));
        let new = self.windows.last().unwrap();
        for (i, one) in self.windows.iter().enumerate() {
            assert_eq!(one.shows(new), new.shows(one), "window {i} does not show what a new one shows");
        }
        let mut there = BTreeSet::new();
        for page in self.authority.snapshot().pages.iter() {
            let twice = page.blocks().find(|b| !there.insert(b.id));
            assert!(twice.is_none(), "{twice:?} of {:?} stands twice: {}", page.name, self.all_text());
            let is_saved = page.file.is_some() || page.head().text().is_empty() && page.blocks().next().is_none();
            assert!(is_saved, "no file is to hold what {:?} says: {page:?}", page.name);
        }
        if !self.may_tear_words
            && let Some(piece) = self.words.torn(&self.all_text())
        {
            panic!("{piece:?} is a piece of a word: {:?}", self.all_text());
        }
    }

    /// Neither a new request nor Close may supply a missing wake. Read the simulated disk directly, including
    /// unexpected files. A clean standing alone would miss a page wrongly counted as saved.
    fn check_files(&self) {
        let mut files = BTreeMap::new();
        for path in self.env.files(&format!("{GRAPH}/pages")) {
            files.insert(path.clone(), self.env.bytes(&path).unwrap());
        }
        let mut wanted = BTreeMap::new();
        for page in self.authority.snapshot().pages.iter() {
            if let Some(path) = &page.file {
                let path = format!("{GRAPH}/{path}");
                let bytes = self.authority.text_of(page.id).unwrap().into_bytes();
                // A name can still have a path after a merge without having a file (errands::entry_of).
                if !bytes.is_empty() || files.contains_key(&path) {
                    assert!(wanted.insert(path, bytes).is_none());
                }
            } else {
                assert!(page.head().text().is_empty() && page.blocks().next().is_none(), "{page:?} lacks a file");
            }
        }
        let owed = self.authority.standing().owed;
        assert_eq!(files, wanted, "before Close, wake {:?}, owed {owed:?}", self.wake);
        assert!(owed.is_empty(), "still owed before Close: {owed:?}");
    }

    /// What the pages say then. `None`: a second Tine has taken the graph over.
    fn closes(mut self) -> Option<BTreeMap<String, String>> {
        self.takes(Message::Close { patience: Duration::from_secs(3600) });
        self.until(|t| t.closed.is_some());
        if self.is_replaced {
            return None;
        }
        assert_eq!(self.closed, Some(Closed::Saved));
        if !self.may_tear_words {
            assert_eq!(self.words.forgotten(), [""; 0], "typed, and never safe");
        }
        let snapshot = self.authority.snapshot();
        let text_of = |p: &rules::Page| {
            p.file.as_ref().map(|file| (format!("{GRAPH}/{file}"), self.authority.text_of(p.id).unwrap_or_default()))
        };
        Some(snapshot.pages.iter().filter_map(|p| text_of(p)).collect())
    }
}
