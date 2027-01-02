//! What Tine knows, and what it decides, one thing at a time (T1). No calls here.

use crate::rule::{Rule, Rules};
use crate::store::{Job, Logs, Outcome, is_less, leave_behind};
use crate::text::{File, MINE, NOTHING, Text};
use crate::world::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Wish {
    /// This block written, or written anew.
    Write(Path, Text),
    Erase(Path, Text),
    Delete(Path),
    /// The block goes from the first page to the end of the other.
    Move(Text, Path, Path),
    /// All of the first page goes to the other name.
    Rename(Path, Path),
    /// Only capitals change, on a drive to which they are the same: one place, one page, and its file is made anew (M6).
    Recase(Path),
}

impl Wish {
    pub fn is_about(self, page: Path) -> bool {
        match self {
            Wish::Write(path, _) | Wish::Erase(path, _) | Wish::Delete(path) | Wish::Recase(path) => path == page,
            Wish::Move(_, a, b) | Wish::Rename(a, b) => a == page || b == page,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Page {
    pub now: File,
    /// What the file held when we last knew.
    pub file: File,
    /// The versions the file has had in the last ten minutes and one before them, oldest first.
    pub versions: Vec<File>,
    /// The last version is another program's, and Tine has not written over it.
    pub last_is_theirs: bool,
    /// Words of the last ten minutes, written here.
    pub young: Text,
    /// Words that left the page because another program had taken them away.
    pub taken: Text,
    /// Not in the log yet; with a number if they are on their way.
    pub pending: Vec<Errand>,
    pub owed: Vec<Errand>,
    /// D9: seen, not believed yet.
    pub waiting: Option<File>,
    /// D7: this file came; these words of the page stayed, and these of the file counted as old.
    pub came: Option<(File, Text, Text)>,
    /// What was read at the start, before anything was shown.
    pub first_reading: Option<File>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LogState {
    Good,
    /// An append failed: begin a new one.
    Left,
    /// And that failed too. It is tried again.
    Stuck,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Tine {
    pub rules: Rules,
    pub started: bool,
    pub log: u8,
    /// The first half of the numbers given now: the log's own, or, if a start could not make a file, still a new one.
    series: u8,
    pub log_state: LogState,
    numbers: u16,
    pub pages: [Page; 2],
    /// An action over several files, waiting for the flush of its entry. The queue waits with it (T1).
    pub act: Option<Vec<Errand>>,
    /// Refused, but perhaps in the log.
    pub strike: Vec<Number>,
    pub keep: Text,
    /// With what is taken in, something that the log calls owed is over.
    ends_owed: bool,
    /// Taken in, not in the log yet.
    pub taken_in: Vec<Sighting>,
    /// What was swapped out and has not stood still yet, and what of it was taken in last.
    pub looked_at: Vec<Sighting>,
    /// A call has failed, or a process has died: nobody knows what of the folders is on the medium.
    pub unsettled: bool,
    /// No log file could be made at the start.
    pub waits_for_room: bool,
    /// A deletion that failed at least once.
    pub failed: Option<Number>,
    pub forget: Vec<u8>,
    /// The last page that could not be saved without the log (D10).
    pub loose: Option<Errand>,
}

/// What the user learns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Told {
    Nothing,
    /// All that was done so far would survive a crash.
    Safe,
    ActDone,
    ActRefused,
    NotDeleted(Path, File),
}

impl Tine {
    pub fn new(rules: Rules) -> Tine {
        let page = Page {
            now: None,
            file: None,
            versions: vec![],
            last_is_theirs: false,
            young: NOTHING,
            taken: NOTHING,
            pending: vec![],
            owed: vec![],
            waiting: None,
            came: None,
            first_reading: None,
        };
        Tine {
            rules,
            started: false,
            log: 0,
            series: 0,
            log_state: LogState::Good,
            numbers: 0,
            pages: [page.clone(), page],
            act: None,
            strike: vec![],
            keep: NOTHING,
            ends_owed: false,
            taken_in: vec![],
            looked_at: vec![],
            unsettled: false,
            waits_for_room: false,
            failed: None,
            forget: vec![],
            loose: None,
        }
    }

    fn page(&mut self, path: Path) -> &mut Page {
        &mut self.pages[path as usize]
    }
    /// "Unsaved" means nothing else than "an errand is owed" (T9).
    pub fn is_saved(&self, path: Path) -> bool {
        let page = &self.pages[path as usize];
        self.act.is_none()
            && !self.unsettled
            && page.owed.is_empty()
            && page.pending.is_empty()
            && page.waiting.is_none()
    }

    // ---- wishes

    pub fn wish(&mut self, wish: Wish) -> Told {
        match wish {
            Wish::Write(path, block) => {
                let new = self.page(path).now.unwrap_or(NOTHING).with(block, MINE);
                self.page(path).young = self.page(path).young | (new & MINE & block.blocks());
                self.change(path, Some(new));
            }
            Wish::Erase(path, block) => {
                let now = self.page(path).now;
                self.change(path, now.map(|t| t - block.blocks()));
            }
            Wish::Delete(path) if self.page(path).now.is_none() => {}
            Wish::Delete(path) => return self.act(&[(path, None)]),
            Wish::Move(block, a, b) => {
                let moved = self.page(a).now.unwrap_or(NOTHING) & block.blocks();
                let gains = self.page(b).now.unwrap_or(NOTHING) | moved;
                let loses = self.page(a).now.map(|t| t - moved);
                return self.act(&[(b, Some(gains)), (a, loses)]);
            }
            Wish::Recase(path) if self.page(path).now.is_none() => {}
            Wish::Recase(path) => {
                let text = self.page(path).now;
                let told = self.act(&[(path, None), (path, text)]);
                self.act.iter_mut().flatten().skip(1).for_each(|e| e.from = None);
                return told;
            }
            Wish::Rename(a, b) => {
                let gains = self.page(a).now.unwrap_or(NOTHING) | self.page(b).now.unwrap_or(NOTHING);
                return self.act(&[(b, Some(gains)), (a, None)]);
            }
        }
        Told::Nothing
    }

    /// D4: all errands of one act are one entry; files that gain text come first. A deletion is an act, too: while the
    /// log takes nothing it is refused (D10).
    fn act(&mut self, wanted: &[(Path, File)]) -> Told {
        if self.log_state != LogState::Good {
            return Told::ActRefused;
        }
        let errand = |(path, to): &(Path, File)| {
            let from = self.pages[*path as usize].now;
            Errand { n: 0, path: *path, from, to: *to, loose: false, act: Some(0).filter(|_| wanted.len() > 1) }
        };
        self.act = Some(wanted.iter().map(errand).collect());
        Told::Nothing
    }

    /// The page becomes this. Later errands of one page that are not on their way yet are taken together (D3).
    fn change(&mut self, path: Path, to: File) {
        let page = self.page(path);
        let from = std::mem::replace(&mut page.now, to);
        match page.pending.last_mut() {
            Some(e) if e.n == 0 && e.to.is_some() && to.is_some() => {
                e.to = to;
            }
            _ if from == to => {}
            _ => page.pending.push(Errand { n: 0, path, from, to, loose: false, act: None }),
        }
    }

    // ---- what is to be done

    /// The next job of the queue: the log.
    pub fn log_job(&mut self) -> Option<Job> {
        if !self.started {
            return Some(Job::Start);
        }
        // M4: a refused act is left out of the new file; only if there can be none, it is struck out in the old one.
        let refusing = !self.strike.is_empty();
        let first_a_new_file = self.log_state == LogState::Left && self.rules.hold(Rule::RefuseByANewFile);
        if refusing && !first_a_new_file {
            return Some(Job::Strike(self.log, self.strike.clone()));
        }
        self.pages.iter_mut().for_each(|p| p.pending.retain(|e| e.from != e.to));
        let nothing = !refusing
            && !self.waits_for_room
            && self.act.is_none()
            && self.keep.is_empty()
            && self.taken_in.is_empty()
            && self.pages.iter().all(|p| p.pending.is_empty());
        if nothing {
            return (!self.forget.is_empty()).then(|| Job::Forget(self.forget.clone()));
        }
        let begin = self.log_state != LogState::Good;
        // A new log file has numbers of its own; if it can't be begun, the next try begins it anew.
        let (log, mut count) = if begin { (self.series + 1, 0) } else { (self.log, self.numbers) };
        let owed = self.pages.iter().flat_map(|p| &p.owed).copied().collect();
        let begin = begin.then(|| Memory { owed, tried: vec![], looked_at: self.looked_at.clone() });
        // An act over several files is built on what another program wrote last in one of them.
        let act = self.act.as_deref().filter(|act| act.len() > 1).unwrap_or_default();
        let moves_his = act.iter().any(|e| self.pages[e.path as usize].last_is_theirs);
        let mut act = None;
        let mut errands = vec![];
        for errand in self.pages.iter_mut().flat_map(|p| &mut p.pending).chain(self.act.iter_mut().flatten()) {
            count += 1;
            errand.n = log as Number * 100 + count;
            if errand.act == Some(0) {
                errand.act = Some(*act.get_or_insert(errand.n));
            }
            errands.push(*errand);
        }
        if begin.is_none() {
            self.numbers = count;
        }
        Some(Job::Log {
            log,
            begin,
            flush_first: self.ends_owed || moves_his,
            keep: self.keep,
            entry: Entry { taken_in: self.taken_in.clone(), errands },
        })
    }

    /// What can be done with the files now, in whatever order. `changed`: the page's file is not what we know.
    pub fn file_jobs(&self, changed: impl Fn(Path, File) -> bool, log_is_idle: bool) -> Vec<Job> {
        let mut jobs = vec![];
        if !self.started {
            return jobs;
        }
        // M4 (G5): what an older log owes waits until a new one is begun.
        let waits = self.waits_for_room && !self.rules.hold(Rule::GoOnWithoutRoom);
        // What is to be kept but still lies under a number is safe there.
        let lies_there = self.looked_at.iter().filter_map(|l| l.held).fold(NOTHING, |all, t| all | t);
        for path in PATHS {
            let page = &self.pages[path as usize];
            let errands = self.taken_together(path);
            if let Some(errand) = self.loose.filter(|e| e.path == path) {
                jobs.push(Job::SaveLoosely(self.log, errand)); // until it is clear how far it came
                continue;
            }
            if page.waiting.is_some() {
                jobs.push(Job::Look(path)); // D9; the scheduler lets five seconds pass
                continue;
            }
            // H42: his text lies under the number. It is looked at first, then the errand is begun anew.
            let is_his = |l: &Sighting| errands.iter().any(|e| l.name == Name::Temp(e.n));
            if !errands.is_empty() && !waits && !self.looked_at.iter().any(is_his) {
                // D10: only a deletion that stands alone is struck out, one in an act never.
                let alone = page.owed[0].act.is_none() || !self.rules.hold(Rule::ActsAreNotStruckHalf);
                if alone && page.owed.len() == 1 && page.pending.is_empty() && self.failed == Some(page.owed[0].n) {
                    jobs.push(Job::GiveUp(self.log, page.owed[0]));
                }
                jobs.push(Job::CarryOut(self.log, errands));
            } else if errands.is_empty() && changed(path, page.file) {
                jobs.push(Job::Look(path));
            }
            let stuck = self.log_state == LogState::Stuck;
            if stuck && log_is_idle && (self.keep - lies_there).is_empty() {
                let page = &self.pages[path as usize];
                let texts_only = page.owed.iter().chain(page.pending.first()).all(|e| e.to.is_some());
                if let Some(first) = page.pending.first()
                    && first.to.is_some()
                    && (page.owed.is_empty() || texts_only && !waits)
                {
                    let from = page.owed.first().unwrap_or(first).from;
                    let n = self.series as Number * 100 + self.numbers + 1;
                    let errand = Errand { n, path, from, to: first.to, loose: true, act: None };
                    jobs.push(Job::SaveLoosely(self.log, errand));
                }
            }
        }
        if self.unsettled && self.rules.hold(Rule::SettleFirst) {
            return vec![Job::Settle];
        }
        let logged =
            self.keep.is_empty() && self.taken_in.is_empty() && self.pages.iter().all(|p| p.pending.is_empty());
        let may_go = logged || !self.rules.hold(Rule::RemoveOnlyWhatIsLogged);
        let owed = |l: &Sighting| {
            let mut owed = self.pages.iter().flat_map(|p| &p.owed);
            owed.find(|e| Name::Temp(e.n) == l.name).and_then(|e| e.to)
        };
        jobs.extend(self.looked_at.iter().filter(|_| may_go).map(|what| Job::LookAgain(*what, owed(what))));
        jobs
    }

    /// The errands of one file from the oldest on, as far as they can be one: a deletion stays alone, and in an action
    /// each waits for those before it (D4).
    fn taken_together(&self, path: Path) -> Vec<Errand> {
        let waits = |e: &Errand| {
            let earlier = |o: &Errand| o.act == e.act && o.n < e.n;
            e.act.is_some()
                && self.rules.hold(Rule::EarlierFirst)
                && self.pages.iter().flat_map(|p| &p.owed).any(earlier)
        };
        let mut together: Vec<Errand> = vec![];
        for errand in &self.pages[path as usize].owed {
            let fits = together.last().is_none_or(|last| last.to.is_some() && errand.to.is_some());
            if !fits || waits(errand) {
                break;
            }
            together.push(*errand);
        }
        together
    }

    // ---- what comes back

    pub fn take(&mut self, job: &Job, outcome: Outcome) -> Told {
        match outcome {
            Outcome::Started { log, given, begun, logs, memory, pages, strangers } => {
                self.series = if begun { log } else { (given / 100) as u8 + 1 };
                self.remember(log, begun, &logs, memory, pages);
                if self.rules.hold(Rule::KeepStrangers) {
                    for (name, file) in strangers {
                        self.keep = self.keep | file.unwrap_or(NOTHING);
                        self.looked_at.push(Sighting { path: Path::P, name, held: file, foreign: false });
                    }
                }
                Told::Nothing
            }
            Outcome::Logged => {
                if let Job::Log { log, begin: Some(_), entry, .. } = job {
                    (self.log, self.series, self.numbers) = (*log, *log, entry.errands.len() as Number);
                }
                self.log_state = LogState::Good;
                self.waits_for_room = false;
                if let Job::Log { keep, .. } = job {
                    self.keep = self.keep - *keep;
                }
                for page in &mut self.pages {
                    page.owed.extend(page.pending.iter().filter(|e| e.n != 0 && e.from != e.to));
                    page.pending.retain(|e| e.n == 0);
                }
                let Job::Log { entry, .. } = job else { unreachable!() };
                for seen in self.taken_in.drain(..entry.taken_in.len()) {
                    self.looked_at.iter_mut().filter(|l| l.name == seen.name).for_each(|l| *l = seen);
                }
                self.ends_owed &= !self.taken_in.is_empty();
                if let Job::Log { begin: Some(_), .. } = job
                    && !std::mem::take(&mut self.strike).is_empty()
                {
                    return Told::ActRefused; // the new file does not hold it
                }
                let is_in_it = |act: &mut Vec<Errand>| entry.errands.contains(&act[0]);
                let Some(act) = self.act.take_if(is_in_it) else {
                    return Told::Safe; // an action wished for meanwhile has its own entry
                };
                for errand in act {
                    self.page(errand.path).now = errand.to;
                    if errand.from != errand.to {
                        self.page(errand.path).owed.push(errand);
                    }
                }
                Told::ActDone // T3: only now
            }
            Outcome::Struck => {
                self.strike.clear();
                Told::ActRefused
            }
            Outcome::CarriedOut { last, from, out } => {
                let page = &mut self.pages[last.path as usize];
                leave_behind(&page.owed, last.path, last.n, &mut self.looked_at);
                page.owed.retain(|e| e.n > last.n);
                page.file = last.to;
                page.versions.push(last.to);
                page.last_is_theirs = false;
                if let Job::SaveLoosely(..) = job {
                    page.owed.clear();
                    if let Some(first) = page.pending.first_mut() {
                        first.from = last.to;
                    }
                    page.pending.retain(|e| e.from != e.to);
                    self.loose = None;
                    self.numbers += 1;
                }
                if out.is_some() {
                    let name = if last.to.is_some() { Name::Temp(last.n) } else { Name::Trash(last.n) };
                    self.came_out(last.path, name, out, from);
                }
                Told::Nothing
            }
            Outcome::StillWritten(path, name, file) => {
                // "What of it was taken in last is the version read; and another look is no second coming."
                let look = *self.looked_at.iter().find(|l| l.name == name).unwrap();
                let again = look.foreign || !self.rules.hold(Rule::FirstTimeIsNoSecond);
                let seen = if again && !(look.held == Some(NOTHING) && self.rules.hold(Rule::EmptyIsNoVersion)) {
                    Seen::Again { name, last: look.held }
                } else {
                    Seen::SwappedOut { name, expected: look.held }
                };
                self.join(path, file, seen);
                Told::Nothing
            }
            Outcome::Seen(name) => {
                self.looked_at.retain(|l| l.name != name);
                Told::Nothing
            }
            Outcome::Settled => {
                self.unsettled = false;
                Told::Nothing
            }
            Outcome::NotSaved { tried } => {
                self.unsettled = true;
                self.loose = None;
                if tried && self.rules.hold(Rule::TriedOnce) {
                    self.numbers += 1; // "absent, with tried" says that it is finished
                }
                Told::Nothing
            }
            Outcome::Found(path, file) => {
                // D3: somebody else has done one of our errands. It is finished when it is carried out.
                let agree = self.rules.hold(Rule::LookAndErrandAgree);
                let ours = if agree { self.taken_together(path) } else { self.page(path).owed.clone() };
                let is_done = ours.iter().any(|e| e.to == file) && (agree || matches!(job, Job::Look(_)));
                let believes_first = self.rules.hold(Rule::FirstReadingIsBelieved);
                let page = self.page(path);
                let first = page.first_reading.take() == Some(file) && page.owed.is_empty();
                let slowly = self.rules.hold(Rule::LessIsBelievedSlowly) && !(first && believes_first);
                let page = self.page(path);
                if file == page.file || is_done {
                    page.waiting = None;
                } else if slowly && page.waiting != Some(file) && is_less(file, page.file) {
                    page.waiting = Some(file); // D9
                } else {
                    page.waiting = None;
                    self.join(path, file, Seen::InPlace);
                }
                Told::Nothing
            }
            Outcome::GivenUp(errand) => {
                let page = self.page(errand.path);
                page.owed.clear();
                page.now = errand.from;
                self.failed = None;
                Told::NotDeleted(errand.path, errand.from)
            }
            Outcome::TakenBack(errand, file) => {
                let name = Name::Temp(errand.n);
                self.join(errand.path, file, Seen::SwappedOut { name, expected: errand.to });
                self.looked_at.push(Sighting { path: errand.path, name, held: file, foreign: true });
                Told::Nothing
            }
            Outcome::Forgotten => {
                self.forget.clear();
                Told::Nothing
            }
            Outcome::NotBegun { made } => {
                if let Job::Log { log, entry, .. } = job
                    && made
                {
                    // Something may stand in it, so it is not begun a second time; but it is the newest, so the lines
                    // that must always fit go there.
                    (self.log, self.series, self.numbers) = (*log, *log, entry.errands.len() as Number);
                }
                self.failed(job)
            }
            Outcome::Failed => self.failed(job),
        }
    }

    /// D10: the errand stays owed and is tried again.
    fn failed(&mut self, job: &Job) -> Told {
        self.unsettled |= matches!(job, Job::CarryOut(..) | Job::SaveLoosely(..));
        match job {
            Job::Log { begin, entry, .. } => {
                self.log_state = if begin.is_some() { LogState::Stuck } else { LogState::Left };
                // The next try has new numbers: this entry may stand in the log, and the page may change meanwhile.
                for page in &mut self.pages {
                    for errand in std::mem::take(&mut page.pending) {
                        match page.pending.last_mut() {
                            Some(e) if e.to.is_some() && errand.to.is_some() => {
                                e.to = errand.to;
                            }
                            _ => page.pending.push(Errand { n: 0, ..errand }),
                        }
                    }
                }
                if let Some(act) = self.act.take_if(|act| entry.errands.contains(&act[0])) {
                    if !self.rules.hold(Rule::StrikeBeforeRefusing) {
                        return Told::ActRefused;
                    }
                    self.strike = act.iter().map(|e| e.n).collect();
                }
            }
            Job::SaveLoosely(_, errand) => self.loose = Some(*errand),
            Job::CarryOut(_, errands) if errands[0].to.is_none() => self.failed = Some(errands[0].n),
            _ => {}
        }
        Told::Nothing
    }

    /// D3, "Then look at what was swapped out. If it is not A": another program wrote in between.
    fn came_out(&mut self, path: Path, name: Name, out: File, expected: File) {
        let slowly = self.rules.hold(Rule::LessIsBelievedSlowly) && self.rules.hold(Rule::LookTwice);
        if out == expected || (slowly && is_less(out, expected)) {
            // if it still is less at the next look, it is believed (D9)
        } else {
            self.join(path, out, Seen::SwappedOut { name, expected });
        }
        self.looked_at.push(Sighting { path, name, held: expected, foreign: false });
        if !self.rules.hold(Rule::LookTwice) {
            self.looked_at.clear();
        }
    }

    /// D5: the memory is made again from the log; nothing is guessed. A page nothing is owed for is what the log says its
    /// file held last; if it holds something else now, that is noticed like any other change.
    fn remember(&mut self, log: u8, begun: bool, logs: &Logs, memory: Memory, files: [File; 2]) {
        let lines = || logs.iter().flat_map(|(_, lines)| lines);
        let Memory { owed, looked_at, .. } = memory;
        self.unsettled = true;
        self.waits_for_room = !begun;
        (self.started, self.log) = (true, log);
        self.log_state = if begun { LogState::Good } else { LogState::Stuck };
        for path in PATHS {
            let mut last_done = None;
            let mut last_is_theirs = true;
            let mut versions: Vec<File> = vec![];
            let mut written: Vec<Errand> = vec![];
            let (mut now, mut taken) = (None, NOTHING);
            for line in lines() {
                match line {
                    Line::Entry(entry) | Line::Begins(_, entry) => {
                        for seen in entry.taken_in.iter().filter(|s| s.path == path) {
                            if std::mem::take(&mut last_is_theirs) {
                                versions.pop();
                            }
                            versions.push(seen.held);
                            if seen.name == Name::Page(path) {
                                (last_done, last_is_theirs) = (Some(seen.held), true);
                            }
                        }
                        let mut then = entry.taken_in.iter().rev().find(|s| s.name == Name::Page(path)).map(|s| s.held);
                        then = entry.errands.iter().rev().find(|e| e.path == path).map(|e| e.to).or(then);
                        if let Some(then) = then.map(|file| file.unwrap_or(NOTHING)) {
                            let theirs = entry.taken_in.iter().any(|s| s.path == path);
                            let gone = now.filter(|_| theirs).unwrap_or(NOTHING) - then;
                            (now, taken) = (Some(then), (taken | gone) - then);
                        }
                        let before = if let Line::Begins(all, _) = line { &all.owed[..] } else { &[] };
                        for e in before.iter().chain(&entry.errands).filter(|e| e.path == path) {
                            now = now.or(e.from);
                            if last_done.is_none() {
                                (last_done, versions) = (Some(e.from), vec![e.from]);
                            }
                            written.push(*e);
                        }
                    }
                    Line::Finished(p, n) if *p == path => {
                        last_done = written.iter().rev().find(|e| e.n == *n).map(|e| e.to).or(last_done);
                        versions.extend(last_done);
                        last_is_theirs = false;
                    }
                    // "From there on the file is the truth": what the log knows of this page is older.
                    Line::Loose(p, _) if *p == path => {
                        (last_done, versions, last_is_theirs) = (None, vec![], true);
                        written.clear();
                    }
                    _ => {}
                }
            }
            versions.dedup();
            let file = files[path as usize];
            let page = self.page(path);
            page.first_reading = Some(file);
            page.owed = owed.iter().filter(|e| e.path == path).copied().collect();
            page.file = page.owed.first().map(|e| e.from).or(last_done).unwrap_or(file);
            page.now = page.owed.last().map_or(page.file, |e| e.to);
            page.young = versions
                .iter()
                .copied()
                .chain(written.iter().map(|e| e.to))
                .flatten()
                .fold(NOTHING, |all, v| all | (v & MINE));
            page.taken = taken;
            page.last_is_theirs = last_is_theirs;
            page.versions = if versions.is_empty() { vec![file] } else { versions };
        }
        // D3: what was swapped out stays under its number, over a restart too.
        if self.rules.hold(Rule::AlsoAfterARestart) {
            self.looked_at = looked_at;
        }
    }

    /// Ten minutes have passed in which nothing happened.
    pub fn ten_minutes(&mut self) {
        for page in &mut self.pages {
            page.versions = vec![page.file];
            page.last_is_theirs = true;
            page.young = NOTHING;
            page.taken = NOTHING;
            page.came = None;
        }
        self.forget = (1..self.log).rev().collect();
    }

    // ---- another program changed the file

    /// D6 to D8, T6, T7, T14.
    fn join(&mut self, path: Path, theirs: File, seen: Seen) {
        let rules = self.rules;
        let page = self.page(path);
        // A deletion moves what is there to the trash and looks then (D3). If something is owed before it, `theirs` is met
        // now: it goes to the trash as it is, and what is new in it stands on the page again (H43).
        let mut deletion = None;
        if matches!(seen, Seen::InPlace) && rules.hold(Rule::DeletionFirst) {
            let mut all = page.owed.iter().chain(&page.pending);
            match all.position(|e| e.to.is_none()) {
                Some(0) => return,
                Some(i) => deletion = page.owed.iter().chain(&page.pending).nth(i).copied(),
                None => {}
            }
        }
        let mine = page.now.unwrap_or(NOTHING);
        // What Tine wrote itself, come out from under a number: that is nobody's coming, no first one and no second (D7).
        let is_own = page.versions.contains(&theirs) && !matches!(seen, Seen::InPlace);
        let is_coming = !is_own || !rules.hold(Rule::OwnHalfIsNoVersion);

        let (new, stayed) = match theirs {
            None => (None, NOTHING), // T14: only a deletion leaves no file
            Some(theirs) => {
                let (read, sure) = match seen {
                    Seen::Again { last, .. } => (last.unwrap_or(NOTHING), last.unwrap_or(NOTHING)),
                    Seen::InPlace => which_version(&page.versions, theirs, rules),
                    // Exactly what Tine wrote: half of a torn rename, or nothing new in any case.
                    _ if page.versions.contains(&Some(theirs)) && rules.hold(Rule::OwnHalfIsNoVersion) => {
                        (theirs, theirs)
                    }
                    Seen::SwappedOut { expected, .. } => {
                        // It "began from A or an older one", never from what has just taken its place.
                        let mut before = page.versions.clone();
                        match before.iter().rposition(|v| *v == expected) {
                            Some(i) => before.truncate(i + 1),
                            // Never seen in the page's place: our text under a number, or deleted before. He had this one open.
                            None if expected != Some(NOTHING) => before = vec![expected],
                            None => before.push(expected), // an empty version is none, but may be the one that was read
                        }
                        which_version(&before, theirs, rules)
                    }
                };
                // A word stays if both have it, or if one has it and the version both began with had it not.
                let mut new = (mine & theirs) | (mine - read) | (theirs - read);
                // What was seen first may have been a piece: what the writer had read all the same is not new.
                if matches!(seen, Seen::Again { .. }) && rules.hold(Rule::PiecesAreNoVersion) {
                    new = new - (which_version(&page.versions, theirs, rules).0 - mine);
                }
                // D6: young words stay, unless the file shows that its writer had them.
                if rules.hold(Rule::YoungWordsStay) {
                    new = new | ((mine & page.young) - sure);
                }
                // Only what was removed here stays removed.
                if rules.hold(Rule::BroughtBackComesBack) {
                    new = new | (theirs & page.taken);
                }
                // D7: twice means it. Its writer had read all: no older version counts from then on.
                if !matches!(seen, Seen::Again { .. })
                    && let Some((file, words, old)) = page.came
                    && file == Some(theirs)
                    && is_coming
                    && page.file.unwrap_or(NOTHING).has(words)
                    && rules.hold(Rule::TwiceMeansIt)
                {
                    new = (new - (words - theirs)) | (theirs & old);
                    page.versions.clear();
                }
                let gone = page.now.is_none() && new.is_empty();
                (if gone { None } else { Some(new) }, (new & mine) - theirs)
            }
        };
        let has = new.unwrap_or(NOTHING);
        page.taken = (page.taken | (mine - has)) - has;
        // D8, T14: what leaves the page and is young, or was not in the file yet, goes to the kept texts.
        // Also what was typed and deleted again before it was in any file, if that deletion is dropped now.
        let mine = match seen {
            Seen::InPlace if rules.hold(Rule::DroppedDeletionKeeps) => {
                let dropped = page.owed.iter().chain(&page.pending).filter(|e| e.to.is_none() && e.act.is_none());
                dropped.filter_map(|e| e.from).fold(mine, |all, t| all | t)
            }
            _ => mine,
        };
        // And what a deletion was to take along, but had been overwritten by then.
        let mine = match seen {
            Seen::SwappedOut { expected, .. } if page.now.is_none() && rules.hold(Rule::DroppedDeletionKeeps) => {
                mine | (expected.unwrap_or(NOTHING) - theirs.unwrap_or(NOTHING))
            }
            _ => mine,
        };
        let not_in_file = mine - page.file.unwrap_or(NOTHING);
        let leaves = (mine - new.unwrap_or(NOTHING)) & ((page.young & MINE) | not_in_file);
        // D8: "each line of his that does not get onto the page". One that was changed here stands, with our words in it.
        let old = theirs.unwrap_or(NOTHING) - has.blocks();
        let leaves = if is_own || !rules.hold(Rule::HisOldLinesAreKept) { leaves } else { leaves | old };
        if is_coming {
            page.came = Some((theirs, stayed, old));
        }
        // T6: "those that Tine wrote or wrote over", and the last one.
        if page.last_is_theirs {
            page.versions.pop();
        }
        page.last_is_theirs = false;
        if theirs != Some(NOTHING) || !rules.hold(Rule::EmptyIsNoVersion) {
            page.versions.push(theirs);
            page.last_is_theirs = matches!(seen, Seen::InPlace);
        }
        let mut name = Name::Page(path);
        let mut ends = false;
        if let Seen::SwappedOut { name: number, .. } | Seen::Again { name: number, .. } = seen {
            name = number;
            self.change(path, new);
        } else {
            ends = !page.owed.is_empty() || page.pending.iter().any(|e| e.n != 0);
            page.file = theirs;
            page.now = new;
            let over = std::mem::take(&mut page.owed);
            page.pending = vec![Errand { n: 0, path, from: theirs, to: new, loose: false, act: None }];
            if let Some(old) = deletion.filter(|_| new.is_some() && theirs.is_some()) {
                page.pending[0] = Errand { n: 0, from: theirs, ..old };
                page.pending.push(Errand { n: 0, path, from: None, to: new, loose: false, act: None });
            }
            leave_behind(&over, path, Number::MAX, &mut self.looked_at);
        }
        self.taken_in.push(Sighting { path, name, held: theirs, foreign: true });
        self.ends_owed |= ends;
        if rules.hold(Rule::KeptTexts) {
            self.keep = self.keep | leaves;
        }
    }
}

/// Where another program's version was seen.
#[derive(Clone, Copy)]
enum Seen {
    InPlace,
    SwappedOut { name: Name, expected: File },
    Again { name: Name, last: File },
}

/// T6. The version the other program had read, and what it surely had read.
fn which_version(versions: &[File], theirs: Text, rules: Rules) -> (Text, Text) {
    let text = |i: usize| versions[i].unwrap_or(NOTHING);
    if versions.is_empty() {
        return (NOTHING, NOTHING);
    }
    if !rules.hold(Rule::WhichVersion) {
        return (text(versions.len() - 1), NOTHING);
    }
    // It shows each word of ours that was new in this version.
    let shown = |i: &usize| {
        let before = (0..*i).fold(NOTHING, |all, k| all | text(k));
        let new_words = (text(*i) - before) & MINE;
        !new_words.is_empty() && theirs.has(new_words)
    };
    let shown = (1..versions.len()).rev().find(shown);
    let nearest = (shown.unwrap_or(0)..versions.len()).min_by_key(|i| {
        let other = text(*i);
        ((other - theirs) | (theirs - other)).count()
    });
    (text(nearest.unwrap()), shown.map_or(NOTHING, text))
}
