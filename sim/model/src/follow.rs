//! The real store beside the model, step by step. A test tells what the store does, as it does it (`Seen`); the model's
//! own jobs (`store.rs`) say whether that may come next. Reading, flushing of files and folders and writing `n.part` are
//! not told: the jobs make these calls silently in between, at every moment at which they can have been made.
//!
//! What the caller logs is taken as it is; what follows from it for the files is checked, and what a new log file begins
//! with. One writer only; two of them are searched in the model alone.

use crate::rule::Rules;
use crate::store::{Calls, Job, Outcome, Stop, recall};
use crate::text::{File, Text};
use crate::world::*;
use std::collections::HashSet;
use std::fmt;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Seen {
    /// A whole text has got the number: `n.part` was renamed to `n`.
    Whole(Number, Text, Luck),
    /// `RenameOver`, `RenameIfFree`, `Swap`, `Remove` of pages, numbers and trash; `MakeLog`, `Append`, `FlushLog`,
    /// `FlushLogFolder`, `DropLog`, `Keep`.
    Call(Call, Luck),
    /// The caller wants this saved without the log (D10).
    Loose(Errand),
    /// The store says: the entry with this errand is safe.
    Flushed(Number),
    /// The store says: this errand is carried out.
    Finished(Number),
    /// Another program has written, or removed, a page or a file under a number.
    Other(Name, File),
    /// The process died; a new one starts.
    Killed,
    /// The power went, and this is left. A new process starts.
    PowerLost { files: Vec<(Name, Text)>, logs: Vec<(u8, Vec<Line>)> },
}

#[derive(Debug)]
pub struct Disagreement {
    pub seen: Seen,
    pub why: &'static str,
    /// What the model would have done next, whichever way it had come here.
    pub instead: Vec<Call>,
}

/// A job, and what its calls were answered so far.
type Position = (Job, Vec<Answer>);

pub struct Follow {
    /// The files as they are, from what was seen.
    world: World,
    life: Life,
    now: Process,
}

/// What ends with a process.
#[derive(Default)]
struct Process {
    /// Everywhere where the model can be now. It can also have given up, and begin anew.
    positions: HashSet<Position>,
    loose: Vec<Errand>,
    /// What came out where these were saved. The log does not know that.
    looked_at: Vec<Sighting>,
    /// Lines appended since the last flush, also by the process before.
    unflushed: Vec<Line>,
    /// And those of that flush.
    last_flushed: Vec<Line>,
    /// The name of the newest log file is flushed too (H7).
    is_named: bool,
    /// That file was flushed at least once, and the store was told so.
    is_used: bool,
    /// The store was told that a line about these errands had failed. Whether it stands there, it can't know.
    unsure: Vec<Number>,
    /// It has a log file it can write to.
    begun: bool,
    /// So many of its calls on logs have failed.
    log_failures: u8,
    /// And these lines would stand there, if it had one.
    unwritten: Vec<Line>,
}

impl Follow {
    pub fn new(pages: [File; 2], swap: bool) -> Follow {
        let drive = Drive { swap, journal: false, tears: false }; // what a loss of power leaves is told
        Follow { world: World::new(drive, true, pages), life: 1, now: Process::default() }
    }

    pub fn saw(&mut self, seen: Seen) -> Result<(), Disagreement> {
        self.go_on_silently();
        let answer = match &seen {
            Seen::Whole(n, text, luck) => self.whole(*n, *text, *luck),
            Seen::Call(call, luck) => self.call(call, *luck),
            Seen::Loose(errand) => {
                self.now.loose.retain(|e| e.path != errand.path && e.n != errand.n);
                self.now.loose.push(*errand);
                Ok(())
            }
            Seen::Flushed(n) => {
                let is_it = |line: &Line| matches!(line, Line::Entry(e) | Line::Begins(_, e) if e.errands.iter().any(|e| e.n == *n));
                let is_there = self.is_flushed(is_it) && self.now.is_named;
                is_there.then_some(()).ok_or("D2: said to be safe, but its entry is not flushed")
            }
            Seen::Finished(n) => {
                if self.is_without_log() {
                    let loose = self.now.loose.iter().filter(|e| e.n == *n).map(|e| Line::Loose(e.path, *n));
                    let owed = self.memory().owed;
                    let owed = owed.iter().filter(|e| e.n == *n).map(|e| Line::Finished(e.path, *n));
                    let lines: Vec<_> = loose.chain(owed).collect();
                    self.now.unwritten.extend(lines);
                }
                if let Some(e) = self.now.loose.iter().find(|e| e.n == *n) {
                    self.now.looked_at.push(Sighting {
                        path: e.path,
                        name: Name::Temp(*n),
                        held: e.from,
                        foreign: false,
                    });
                }
                // Without any line there has never been room for one.
                let is_it = |line: &Line| matches!(line, Line::Finished(_, m) | Line::Loose(_, m) if m == n);
                let is_there = self.is_flushed(is_it) || self.is_without_log() || !self.is_flushed(|_| true);
                is_there.then_some(()).ok_or("D3: said to be finished before the line is flushed")
            }
            Seen::Other(name, file) => {
                self.world.set(*name, *file);
                Ok(())
            }
            Seen::Killed => {
                self.world.forget_failed_flushes();
                self.new_life();
                self.now.unflushed = self.world.unflushed_lines(); // the new process reads them all the same
                Ok(())
            }
            Seen::PowerLost { files, logs } => {
                self.world = World::left(self.world.drive, files, logs);
                self.new_life();
                Ok(())
            }
        };
        answer.map_err(|why| {
            let mut instead: Vec<Call> = self.now.positions.iter().filter_map(|p| self.next_call(p)).collect();
            instead.retain(|call| !self.is_silent(call));
            instead.sort_by_key(|call| format!("{call:?}"));
            instead.dedup();
            Disagreement { seen, why, instead }
        })
    }

    fn new_life(&mut self) {
        self.life += 1;
        self.now = Process::default();
    }

    /// What the log says that is on the medium.
    fn memory(&self) -> Memory {
        if !self.is_without_log() {
            return recall(&self.world.flushed_logs(), &self.world.numbers());
        }
        let mut logs = self.world.logs();
        logs.push((0, self.now.unwritten.clone()));
        recall(&logs, &self.world.numbers())
    }
    /// Neither could the old log be flushed nor a new one begun: it goes on with what it has read, and writes no lines (M4).
    fn is_without_log(&self) -> bool {
        !self.now.begun && self.now.log_failures >= 2
    }
    fn is_older(&self, log: u8) -> bool {
        let newest = self.world.flushed_logs().pop();
        newest.is_some_and(|(k, lines)| k > log && matches!(lines[..], [Line::Begins(..), ..]))
    }
    fn is_flushed(&self, line: impl Fn(&Line) -> bool) -> bool {
        self.world.flushed_logs().iter().flat_map(|(_, lines)| lines).any(line)
    }

    // ---- the calls that are told

    fn call(&mut self, call: &Call, luck: Luck) -> Result<(), &'static str> {
        if let Call::Append(_, lines, _) = call
            && let [Line::Entry(entry) | Line::Begins(_, entry)] = &lines[..]
        {
            for seen in &entry.taken_in {
                self.now.looked_at.iter_mut().filter(|l| l.name == seen.name).for_each(|l| l.held = seen.held);
            }
        }
        match call {
            Call::MakeLog(k, _) => {
                self.make(&Call::MakeLog(*k, self.life), luck);
                return Ok(());
            }
            Call::Append(k, lines, _) => match &lines[..] {
                // What a dead process left in an older log is read, but says nothing any more (H1).
                _ if luck == Luck::FailsYetDone && self.is_older(*k) => {}
                // "A second *finished n* means nothing" (M4): the first one was reported as failed.
                [line @ (Line::Finished(..) | Line::Loose(..) | Line::Tried(_))] if self.is_flushed(|l| l == line) => {
                    self.step(call, luck);
                }
                [Line::Entry(_)] if self.now.begun => {}
                [Line::Entry(_)] => return Err("D2: an entry before this process has begun its log"),
                [Line::Begins(memory, entry)] => self.begins_with(memory, entry)?,
                [Line::Void(numbers)] => {
                    self.may_strike(numbers)?;
                    self.step(call, luck); // a deletion is given up by a job
                }
                _ => return self.must_step(call, luck),
            },
            Call::FlushLog(_) => {
                self.step(call, luck);
                self.now.begun |= luck == Luck::Good;
            }
            Call::DropLog(log) => {
                // Or it is one in which this process has never got a line that it could trust.
                let is_unused = !self.now.is_used && self.world.logs().last().is_some_and(|(k, _)| k == log);
                if !self.is_older(*log) && !is_unused {
                    return Err("D11: no newer log file stands in for this one");
                }
            }
            Call::Keep(_) | Call::FlushLogFolder => {}
            // The store may try, and hear that there is nothing.
            Call::Remove(name) if luck != Luck::Good && self.world.holds(*name).is_none() => return Ok(()),
            Call::Remove(Name::Temp(n)) => {
                let held = self.world.holds(Name::Temp(*n));
                let is_kept = held.is_none_or(|text| self.world.kept.has(text));
                let memory = self.memory();
                let is_known = memory.owed.iter().any(|e| e.n == *n)
                    || memory.looked_at.iter().chain(&self.now.looked_at).any(|l| l.name == Name::Temp(*n));
                // The errand is over, and there lies what it wrote or what it wrote over: no news, and nobody needs it.
                let is_outdated = !memory.owed.iter().any(|e| e.n == *n) && self.holds(*n, |e| [e.from, e.to]);
                if (is_known || !is_kept) && !is_outdated {
                    return self.must_step(call, luck);
                }
            }
            _ => return self.must_step(call, luck),
        }
        self.make(call, luck);
        Ok(())
    }

    fn make(&mut self, call: &Call, luck: Luck) -> Answer {
        let owed = self.memory().owed; // a call that is said to fail may have ended some of them
        let answer = self.world.call(call, luck);
        let is_of_logs =
            matches!(call, Call::MakeLog(..) | Call::Append(..) | Call::FlushLog(_) | Call::FlushLogFolder);
        self.now.log_failures += u8::from(is_of_logs && luck != Luck::Good && !self.now.begun);
        if let Call::Append(_, lines, _) = call {
            self.now.unflushed.extend(lines.iter().cloned());
        }
        if matches!(call, Call::Append(..) | Call::FlushLog(_) | Call::FlushLogFolder) && luck != Luck::Good {
            let lines = if *call == Call::FlushLogFolder { &self.now.last_flushed } else { &self.now.unflushed };
            for line in lines {
                match line {
                    Line::Entry(entry) | Line::Begins(_, entry) => {
                        self.now.unsure.extend(entry.errands.iter().map(|e| e.n));
                        let ended = |e: &&Errand| entry.taken_in.iter().any(|s| s.name == Name::Page(e.path));
                        self.now.unsure.extend(owed.iter().filter(ended).map(|e| e.n));
                    }
                    Line::Finished(path, n) | Line::Loose(path, n) => {
                        self.now.unsure.extend(owed.iter().filter(|e| e.path == *path && e.n <= *n).map(|e| e.n));
                    }
                    Line::Void(numbers) => self.now.unsure.extend(numbers),
                    Line::Tried(_) => {}
                }
            }
        }
        match call {
            Call::MakeLog(..) => (self.now.is_named, self.now.is_used) = (false, false),
            Call::FlushLogFolder => self.now.is_named |= luck != Luck::Fails,
            Call::FlushLog(k) => {
                let is_newest = self.world.logs().last().is_some_and(|(newest, _)| newest == k);
                self.now.is_used |= luck == Luck::Good && is_newest;
                self.now.last_flushed = std::mem::take(&mut self.now.unflushed);
            }
            _ => {}
        }
        answer
    }

    fn whole(&mut self, n: Number, text: Text, luck: Luck) -> Result<(), &'static str> {
        let known = self.memory().owed.into_iter().chain(self.now.loose.iter().copied()).find(|e| e.n == n);
        let Some(errand) = known else { return Err("D2: a file for an errand that is not in the log") };
        if errand.to.or(errand.from) != Some(text) {
            return Err("D3: not the errand's text");
        }
        let is_it = |call: &Call| matches!(call, Call::RenameOver(Name::Part(m, _), Name::Temp(_)) if *m == n);
        // The text of a deletion goes to the trash; that it lies under its number before is the store's way.
        let on_the_way =
            |call: &Call| matches!(call, Call::RenameOver(Name::Part(m, _) | Name::Temp(m), Name::Trash(_)) if *m == n);
        let at_it: Vec<Position> =
            self.now.positions.iter().filter(|p| self.next_call(p).is_some_and(|c| is_it(&c))).cloned().collect();
        let waiting: Vec<Position> =
            self.now.positions.iter().filter(|p| self.next_call(p).is_some_and(|c| on_the_way(&c))).cloned().collect();
        if at_it.is_empty() && waiting.is_empty() {
            return Err("D3, D5: nothing is to be written under this number now");
        }
        let answer = if luck == Luck::Good { Answer::Well } else { Answer::Failed };
        let went_on = at_it.into_iter().map(|p| with(p, answer.clone()));
        self.now.positions = went_on.chain(waiting).collect();
        if luck != Luck::Fails {
            self.world.set(Name::Temp(n), Some(text));
        }
        Ok(())
    }

    /// D5 and H1: a new log file begins with all that the older ones say is owed, tried and looked at.
    fn begins_with(&self, memory: &Memory, entry: &Entry) -> Result<(), &'static str> {
        let known = self.memory();
        let what = |e: &Errand| (e.n, e.path, e.from, e.to);
        // One that is being saved without the log may be in it from now on. It is only safer so.
        let ends = |e: &Errand| self.is_flushed(|line| matches!(line, Line::Loose(_, n) if *n == e.n));
        let is_loose = |n| self.now.loose.iter().any(|e| e.n == n && !ends(e));
        // What the same line takes in from the page's file ends what was owed there.
        let ended = |e: &&Errand| entry.taken_in.iter().any(|s| s.name == Name::Page(e.path));
        // One without a log may be carried out already, though that was not told yet.
        let is_over = |e: &Errand| self.now.positions.iter().any(|p| self.has_carried_out(p, e));
        let sure = |e: &&Errand| !self.now.unsure.contains(&e.n) && !is_loose(e.n) && !ended(e) && !is_over(e);
        let owed =
            |m: &Memory, path| m.owed.iter().filter(|e| e.path == path).filter(sure).map(what).collect::<Vec<_>>();
        if PATHS.iter().any(|path| owed(&known, *path) != owed(memory, *path)) {
            return Err("H1: a new log file does not begin with what is owed");
        }
        let was_tried = |e: &&Errand| is_loose(e.n) && self.is_flushed(|line| *line == Line::Tried(e.n));
        let tried = memory.owed.iter().filter(was_tried).map(|e| e.n);
        let is_owed = |n: &Number| memory.owed.iter().any(|e| e.n == *n);
        if tried.chain(known.tried).filter(is_owed).any(|n| !memory.tried.contains(&n)) {
            return Err("G3: a new log file forgets that an errand was tried");
        }
        let is_known = |name: Name| {
            memory.looked_at.iter().any(|m| m.name == name) || memory.owed.iter().any(|e| e.n == name.number())
        };
        let is_forgotten = |l: &Sighting| matches!(l.name, Name::Temp(_)) && !is_known(l.name);
        if known.looked_at.iter().any(is_forgotten) {
            return Err("D3: a new log file forgets what is still looked at");
        }
        Ok(())
    }

    /// D10: all of an act or nothing, and nothing that has happened.
    fn may_strike(&self, numbers: &[Number]) -> Result<(), &'static str> {
        let logs = self.world.logs();
        let errands = logs.iter().flat_map(|(_, lines)| lines).flat_map(|line| match line {
            Line::Entry(entry) => entry.errands.clone(),
            Line::Begins(memory, entry) => [&memory.owed[..], &entry.errands].concat(),
            _ => vec![],
        });
        for errand in errands {
            let is_struck = |n| numbers.contains(&n);
            let of_the_act = errand.act.is_some_and(is_struck);
            if of_the_act && !is_struck(errand.n) {
                return Err("D10: an act is struck out whole or not at all");
            }
            let ends = |line: &Line| matches!(line, Line::Finished(path, n) if *path == errand.path && *n >= errand.n);
            let is_done = self.is_flushed(ends) || self.world.holds(Name::Trash(errand.n)).is_some();
            if is_struck(errand.n) && is_done {
                return Err("D10: struck out, though it has been done");
            }
        }
        Ok(())
    }

    // ---- the jobs

    /// What the model can begin to do now.
    fn jobs(&self) -> Vec<Job> {
        let log = 1; // in any: see `is_same`
        let is_empty = self.world.logs().last().is_none_or(|(_, lines)| lines.is_empty());
        let memory = self.memory();
        let mut jobs: Vec<Job> = self.now.loose.iter().map(|e| Job::SaveLoosely(log, *e)).collect();
        if is_empty || self.is_without_log() {
            // Perhaps the store was told that it could not be made, and has none (0).
            jobs.extend(self.now.loose.iter().map(|e| Job::SaveLoosely(0, *e)));
        }
        jobs.extend(memory.looked_at.iter().chain(&self.now.looked_at).map(|l| {
            let to = memory.owed.iter().find(|e| Name::Temp(e.n) == l.name).and_then(|e| e.to);
            Job::LookAgain(*l, to)
        }));
        let log = if self.is_without_log() { 0 } else { log };
        for path in PATHS.into_iter().filter(|_| self.now.begun || log == 0) {
            let owed: Vec<Errand> = memory.owed.iter().filter(|e| e.path == path).copied().collect();
            // D4: files that gain text first. The store may not know the newest entry yet.
            let waits = |e: &Errand| e.act.is_some() && memory.owed.iter().any(|o| o.act == e.act && o.n < e.n);
            for i in 0..owed.len() {
                if waits(&owed[i]) || i > 0 && (owed[i].to.is_none() || owed[i - 1].to.is_none()) {
                    break;
                }
                jobs.push(Job::CarryOut(log, owed[..=i].to_vec()));
            }
            jobs.extend(owed.last().filter(|e| e.to.is_none()).map(|e| Job::GiveUp(log, *e)));
        }
        jobs
    }

    fn next_call(&self, (job, answers): &Position) -> Option<Call> {
        let mut calls =
            Calls { rules: Rules::ALL, swap: self.world.drive.swap, life: self.life, answers: answers.iter() };
        match job.run(&mut calls) {
            // A text on its way to the trash may lie under its number before; `Whole` has told that.
            Err(Stop::Next(Call::RenameOver(Name::Part(n, _), to @ Name::Trash(_))))
                if self.world.holds(Name::Temp(n)).is_some() =>
            {
                Some(Call::RenameOver(Name::Temp(n), to))
            }
            Err(Stop::Next(call)) => Some(call),
            _ => None, // over
        }
    }

    fn has_carried_out(&self, (job, answers): &Position, e: &Errand) -> bool {
        let mut calls =
            Calls { rules: Rules::ALL, swap: self.world.drive.swap, life: self.life, answers: answers.iter() };
        matches!(job.run(&mut calls), Ok(Outcome::CarriedOut { last, .. }) if last.path == e.path && last.n >= e.n)
    }

    /// Under the number lies one of these texts of its errand.
    fn holds(&self, n: Number, texts: impl Fn(&Errand) -> [File; 2]) -> bool {
        let held = self.world.holds(Name::Temp(n));
        let is_it = |e: &Errand| e.n == n && texts(e).contains(&held);
        held.is_some()
            && self.is_flushed(|line| match line {
                Line::Entry(entry) => entry.errands.iter().any(is_it),
                Line::Begins(all, entry) => all.owed.iter().chain(&entry.errands).any(is_it),
                _ => false,
            })
    }

    fn is_silent(&self, call: &Call) -> bool {
        match call {
            Call::Read(_) | Call::Begin(..) | Call::Write(..) | Call::Flush(_) | Call::FlushFolder(_) => true,
            Call::WasTried(..) | Call::IsThereANewerLog(_) => true,
            // The store may see that nothing is there, or leave an outdated text for later, or see that the line stands there.
            Call::Remove(name) => self.world.holds(*name).is_none() || self.holds(name.number(), |e| [e.to; 2]),
            Call::Append(_, lines, _) => lines.iter().all(|line| self.is_flushed(|l| l == line)),
            Call::FlushLog(_) => self.now.unflushed.is_empty(),
            _ => false,
        }
    }

    /// Adds every position that can be reached by calls that are not told.
    fn go_on_silently(&mut self) {
        let mut new: Vec<Position> = self.jobs().into_iter().map(|job| (job, vec![])).collect();
        new.extend(self.now.positions.drain());
        while let Some(position) = new.pop() {
            if self.now.positions.contains(&position) {
                continue;
            }
            if let Some(call) = self.next_call(&position).filter(|call| self.is_silent(call)) {
                let answers = match call {
                    Call::Read(_) | Call::WasTried(..) | Call::IsThereANewerLog(_) => {
                        vec![self.world.call(&call, Luck::Good)]
                    }
                    Call::Remove(_) | Call::Append(..) => vec![Answer::Well],
                    _ => vec![Answer::Well, Answer::Failed], // that it failed is not told either
                };
                new.extend(answers.into_iter().map(|answer| with(position.clone(), answer)));
            }
            self.now.positions.insert(position);
        }
    }

    /// The positions that were waiting to make this call have made it. The others can't be: there is one thread for files.
    fn must_step(&mut self, call: &Call, luck: Luck) -> Result<(), &'static str> {
        let at_it: Vec<Position> = self
            .now
            .positions
            .iter()
            .filter(|p| self.next_call(p).is_some_and(|next| is_same(&next, call)))
            .cloned()
            .collect();
        if at_it.is_empty() {
            return Err("D3, D5: this is not what comes next");
        }
        let answer = self.make(call, luck);
        self.now.positions = at_it.into_iter().map(|p| with(p, answer.clone())).collect();
        Ok(())
    }
    /// A call of either thread: whoever waits for it goes on.
    fn step(&mut self, call: &Call, luck: Luck) {
        let answer = if luck == Luck::Good { Answer::Well } else { Answer::Failed };
        let positions = self.now.positions.drain().collect::<Vec<_>>();
        for position in positions {
            let is_at_it = self.next_call(&position).is_some_and(|next| is_same(&next, call));
            self.now.positions.insert(if is_at_it { with(position, answer.clone()) } else { position });
        }
    }
}

/// Which log file takes a line is the store's affair: it may have been told that the newest could not be made.
fn is_same(a: &Call, b: &Call) -> bool {
    match (a, b) {
        (Call::Append(_, a, _), Call::Append(_, b, _)) => a == b,
        (Call::FlushLog(_), Call::FlushLog(_)) => true,
        _ => a == b,
    }
}

fn with((job, mut answers): Position, answer: Answer) -> Position {
    answers.push(answer);
    (job, answers)
}

impl fmt::Display for Disagreement {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "{}\n  seen: {:?}\n  the model could have made, of the calls that are told:", self.why, self.seen)?;
        self.instead.iter().try_for_each(|call| writeln!(f, "    {call:?}"))
    }
}
