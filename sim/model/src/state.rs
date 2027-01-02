//! One moment of everything: files, processes, other programs, the user, and what was promised. From it follow all
//! moments that can come next, one call or one event later.

use crate::authority::{Tine, Wish};
use crate::others::{How, Other};
use crate::promises::Witness;
use crate::rule::{Rule, Rules};
use crate::store::{Calls, Do, Job, Outcome, Stop, leave_behind};
use crate::text::File;
use crate::world::*;
use std::fmt;

/// A small case: how it begins, what is wished, who else writes, and how much may go wrong.
#[derive(Clone, Debug)]
pub struct Case {
    pub drive: Drive,
    pub pages: [File; 2],
    pub wishes: Vec<Wish>,
    pub others: Vec<Other>,
    pub left: Disasters,
}

/// So many of each may still come, at any moment.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Disasters {
    /// The process dies.
    pub kills: u8,
    /// The computer loses its power.
    pub powers: u8,
    /// A call fails, or fails and was done all the same.
    pub faults: u8,
    /// A disk is full, for as long as it likes: the notes' or Tine's own.
    pub notes_full: u8,
    pub own_full: u8,
    /// The lock is lost: a second Tine starts while the first still runs.
    pub second: u8,
    /// Ten minutes pass in which nothing happens.
    pub ten_minutes: u8,
}

/// One of the two things a process does at the same time: the log, and the files.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Running {
    job: Job,
    answers: Vec<Answer>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Process {
    pub life: Life,
    pub tine: Tine,
    log: Option<Running>,
    files: Option<Running>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct State {
    pub world: World,
    pub processes: Vec<Process>,
    pub others: Vec<Other>,
    pub wished: usize,
    pub left: Disasters,
    lives: Life,
    pub witness: Witness,
}

/// What happened between two moments, for the story.
#[derive(Clone, Debug)]
pub enum Event {
    Wish(Life, Wish),
    Call(Life, Call, Answer),
    CallFails(Life, Call, Luck),
    Ends(Life, Outcome),
    StopsForGood(Life),
    Other(usize, How, File),
    Killed(Life),
    PowerLost,
    NotesFull(bool),
    OwnDiskFull(bool),
    SecondTine(Life),
    TenMinutes,
}

impl Process {
    fn new(life: Life, rules: Rules) -> Process {
        Process { life, tine: Tine::new(rules), log: None, files: None }
    }
    pub fn is_idle(&self) -> bool {
        self.tine.started && self.log.is_none() && self.files.is_none()
    }
}

impl Event {
    /// Does Tine do this by itself? Nobody else needs to do anything new: who writes finishes that, and a full disk is
    /// emptied some day. No wish, no disaster, no other program that begins.
    pub fn comes_by_itself(&self, before: &State) -> bool {
        match self {
            Event::Call(..) | Event::Ends(..) | Event::StopsForGood(_) => true,
            Event::NotesFull(full) | Event::OwnDiskFull(full) => !full,
            Event::Other(i, ..) => before.others[*i].is_writing(),
            _ => false,
        }
    }
}

impl State {
    pub fn new(case: &Case, rules: Rules) -> State {
        State {
            world: World::new(case.drive, rules.hold(Rule::MarkOfTheDrawer), case.pages),
            processes: vec![Process::new(1, rules)],
            others: case.others.clone(),
            wished: 0,
            left: case.left,
            lives: 1,
            witness: Witness::new(case.pages),
        }
    }

    /// The errand that is being saved without the log, if any.
    pub fn saved_loosely(&self) -> Option<Errand> {
        self.processes.iter().find_map(|p| match p.files {
            Some(Running { job: Job::SaveLoosely(_, errand), .. }) => Some(errand),
            _ => None,
        })
    }

    /// Every moment that can follow, each with what happened.
    pub fn next(&self, case: &Case) -> Vec<(Event, State)> {
        let mut next = vec![];
        for i in 0..self.processes.len() {
            self.log_goes_on(i, &mut next);
            self.files_go_on(i, &mut next);
            self.user_wishes(i, case, &mut next);
        }
        self.others_go_on(&mut next);
        self.disasters(&mut next);
        for (_, state) in &mut next {
            let mut handles: Vec<_> = state.others.iter().map(|o| o.handle).collect();
            state.world.tidy(&mut handles);
            state.others.iter_mut().zip(handles).for_each(|(o, h)| o.handle = h);
        }
        next
    }

    fn user_wishes(&self, i: usize, case: &Case, next: &mut Vec<(Event, State)>) {
        let tine = &self.processes[i].tine;
        // An action over several files is waited for in the queue (T1).
        if !tine.started || tine.act.is_some() || !tine.strike.is_empty() {
            return;
        }
        let Some(wish) = case.wishes.get(self.wished) else { return };
        let struck = match self.processes[i].files {
            Some(Running { job: Job::GiveUp(_, errand), .. }) => Some(errand.path),
            _ => None,
        };
        if struck.is_some_and(|page| wish.is_about(page)) && tine.rules.hold(Rule::PageWaitsForVoid) {
            return;
        }
        let mut state = self.clone();
        state.wished += 1;
        let process = &mut state.processes[i];
        let before = [process.tine.pages[0].now, process.tine.pages[1].now];
        let told = process.tine.wish(*wish);
        state.witness.wished(*wish, before, &process.tine, told);
        next.push((Event::Wish(process.life, *wish), state));
    }

    fn log_goes_on(&self, i: usize, next: &mut Vec<(Event, State)>) {
        let process = &self.processes[i];
        if let Some(running) = &process.log {
            return self.goes_on(i, running, true, next);
        }
        if matches!(process.files, Some(Running { job: Job::SaveLoosely(..), .. })) {
            return;
        }
        let mut state = self.clone();
        if let Some(mut job) = state.processes[i].tine.log_job() {
            if let Job::Log { begin: Some(memory), .. } = &mut job
                && process.tine.rules.hold(Rule::BeginBetweenErrands)
            {
                let files = process.files.as_ref().map(|running| self.run(i, running));
                if process.tine.loose.is_some() || matches!(files, Some(Err(Stop::Next(_)))) {
                    return;
                }
                // The errand is over, but what it brings waits for this entry (T1). The new file must know it all the same.
                if let Some(Ok(Outcome::CarriedOut { last, from, out })) = files {
                    leave_behind(&memory.owed, last.path, last.n, &mut memory.looked_at);
                    memory.owed.retain(|e| e.path != last.path || e.n > last.n);
                    if out.is_some() {
                        let name = if last.to.is_some() { Name::Temp(last.n) } else { Name::Trash(last.n) };
                        memory.looked_at.push(Sighting { path: last.path, name, held: from, foreign: false });
                    }
                }
            }
            state.goes_on(i, &Running { job, answers: vec![] }, true, next);
        }
    }

    fn files_go_on(&self, i: usize, next: &mut Vec<(Event, State)>) {
        let process = &self.processes[i];
        if let Some(running) = &process.files {
            return self.goes_on(i, running, false, next);
        }
        if matches!(process.log, Some(Running { job: Job::Log { begin: Some(_), .. }, .. }))
            && process.tine.rules.hold(Rule::BeginBetweenErrands)
        {
            return;
        }
        // The old writer is given time to make its last call, and to see that it is replaced.
        let old_one_writes = self.processes[..i].iter().any(|old| old.files.is_some());
        if old_one_writes && process.tine.rules.hold(Rule::WaitForTheOldWriter) {
            return;
        }
        let jobs = process.tine.file_jobs(|path, known| self.world.page(path) != known, process.log.is_none());
        for job in jobs {
            let mut state = self.clone();
            // Five seconds are longer than any other program's pause while it writes (01, "Where protection ends").
            match &job {
                Job::Look(path) if process.tine.pages[*path as usize].waiting.is_some() => {
                    let id = self.world.id(Name::Page(*path));
                    let writes =
                        |o: &Other| o.writes_into(id) || o.is_writing() && o.path == *path && o.how == How::AwayAndBack;
                    if self.others.iter().any(writes) {
                        continue;
                    }
                }
                Job::LookAgain(Sighting { name, .. }, _) => {
                    if self.others.iter().any(|o| o.writes_into(self.world.id(*name))) {
                        continue;
                    }
                    state.world.close(*name);
                }
                _ => {}
            }
            state.goes_on(i, &Running { job, answers: vec![] }, false, next);
        }
    }

    fn run(&self, i: usize, running: &Running) -> Do<Outcome> {
        let Process { life, tine, .. } = &self.processes[i];
        let answers = running.answers.iter();
        running.job.run(&mut Calls { rules: tine.rules, swap: self.world.drive.swap, life: *life, answers })
    }
    fn flushes_next(&self, i: usize, running: &Running) -> bool {
        matches!(self.run(i, running), Err(Stop::Next(Call::FlushLog(_))))
    }

    /// The next call of a job, or its end.
    fn goes_on(&self, i: usize, running: &Running, is_log: bool, next: &mut Vec<(Event, State)>) {
        let process = &self.processes[i];
        let Running { job, answers } = running;
        let outcome = match self.run(i, running) {
            Err(Stop::Next(call)) => {
                let waits = matches!(call, Call::Append(..)) && process.tine.rules.hold(Rule::OneAppendAtATime);
                let other = if is_log { &process.files } else { &process.log };
                if waits && other.as_ref().is_some_and(|r| self.flushes_next(i, r)) {
                    return;
                }
                let asks =
                    matches!(call, Call::IsThereANewerLog(_) | Call::WasTried(..) | Call::ReadLogs | Call::ListNumbers);
                let lucks = match call {
                    _ if self.left.faults == 0 || asks => &[Luck::Good][..],
                    Call::Read(_) => &[Luck::Good, Luck::Fails],
                    _ => &[Luck::Good, Luck::Fails, Luck::FailsYetDone],
                };
                for luck in lucks {
                    let mut state = self.clone();
                    let answer = state.world.call(&call, *luck);
                    let event = if *luck == Luck::Good {
                        Event::Call(process.life, call.clone(), answer.clone())
                    } else {
                        state.left.faults -= 1;
                        state.witness.log_flush_failed |= matches!(call, Call::FlushLog(_));
                        Event::CallFails(process.life, call.clone(), *luck)
                    };
                    let mut answers = answers.clone();
                    answers.push(answer);
                    state.set_running(i, is_log, Some(Running { job: job.clone(), answers }));
                    next.push((event, state));
                }
                return;
            }
            Err(Stop::Replaced) => {
                let mut state = self.clone();
                state.processes.remove(i);
                state.witness.died(true);
                next.push((Event::StopsForGood(process.life), state));
                return;
            }
            Err(Stop::Failed) => Outcome::Failed,
            Ok(outcome) => outcome,
        };
        // What the files bring waits while the queue waits for the flush of an action (T1).
        if !is_log && process.tine.act.is_some() {
            return;
        }
        let mut state = self.clone();
        state.set_running(i, is_log, None);
        let tine = &mut state.processes[i].tine;
        let told = tine.take(job, outcome.clone());
        state.witness.told(told, job, &outcome, tine);
        next.push((Event::Ends(process.life, outcome), state));
    }

    fn set_running(&mut self, i: usize, is_log: bool, running: Option<Running>) {
        let process = &mut self.processes[i];
        if is_log { process.log = running } else { process.files = running }
    }

    fn others_go_on(&self, next: &mut Vec<(Event, State)>) {
        for i in 0..self.others.len() {
            // One after the other: what they do to each other is not ours.
            if self.others[..i].iter().any(|o| !o.ended) {
                break;
            }
            let mut state = self.clone();
            let other = &mut state.others[i];
            if let Some(written) = other.step(&mut state.world) {
                let path = other.path;
                state.witness.other_wrote(path, other, &written);
                next.push((Event::Other(i, other.how, state.world.page(path)), state));
            }
        }
    }

    fn disasters(&self, next: &mut Vec<(Event, State)>) {
        let rules = self.processes[0].tine.rules;
        let mut add = |event, change: &mut dyn FnMut(&mut State)| {
            let mut state = self.clone();
            change(&mut state);
            next.push((event, state));
        };
        if self.left.kills > 0 {
            for i in 0..self.processes.len() {
                add(Event::Killed(self.processes[i].life), &mut |state| {
                    state.left.kills -= 1;
                    state.witness.dies_with(state.processes[i].files.as_ref().map(|r| &r.job));
                    state.witness.died(state.processes.len() > 1);
                    state.processes.remove(i);
                    if state.processes.is_empty() {
                        state.start(rules);
                    }
                });
            }
        }
        if self.left.powers > 0 {
            for world in self.world.after_power() {
                add(Event::PowerLost, &mut |state| {
                    let has_no_new_log =
                        state.processes.last().is_some_and(|p| p.tine.started && p.tine.waits_for_room);
                    state.witness.power_went(has_no_new_log, &state.world);
                    state.left.powers -= 1;
                    let files = state.processes.last().and_then(|p| p.files.as_ref());
                    state.witness.dies_with(files.map(|r| &r.job));
                    state.witness.died(false);
                    state.witness.excuse(world.lost_by_themselves);
                    // (One that has not begun may still come.)
                    for other in state.others.iter_mut().filter(|o| o.has_read()) {
                        let lost = other.dies();
                        state.witness.excuse(lost);
                    }
                    state.world = world.clone();
                    state.processes.clear();
                    state.start(rules);
                });
            }
        }
        if self.world.notes_full || self.left.notes_full > 0 {
            add(Event::NotesFull(!self.world.notes_full), &mut |state| {
                state.left.notes_full -= u8::from(!state.world.notes_full);
                state.world.notes_full ^= true;
            });
        }
        if self.world.own_full || self.left.own_full > 0 {
            add(Event::OwnDiskFull(!self.world.own_full), &mut |state| {
                state.left.own_full -= u8::from(!state.world.own_full);
                state.world.own_full ^= true;
            });
        }
        if self.left.second > 0 && self.processes.len() == 1 && self.processes[0].tine.started {
            add(Event::SecondTine(self.lives + 1), &mut |state| {
                state.left.second -= 1;
                state.witness.two_writers = true;
                state.start(rules);
            });
        }
        if self.left.ten_minutes > 0 && self.is_at_rest() {
            add(Event::TenMinutes, &mut |state| {
                state.left.ten_minutes -= 1;
                state.processes.iter_mut().for_each(|p| p.tine.ten_minutes());
                state.others.iter_mut().filter(|o| o.has_read()).for_each(|o| o.old = true);
            });
        }
    }

    fn start(&mut self, rules: Rules) {
        self.lives += 1;
        self.processes.push(Process::new(self.lives, rules));
    }

    /// Nothing is left to do for Tine, nobody is in the middle of writing, no disk is full.
    pub fn is_at_rest(&self) -> bool {
        let idle = |p: &Process| {
            p.is_idle()
                && p.tine.clone().log_job().is_none()
                && p.tine.file_jobs(|path, known| self.world.page(path) != known, true).is_empty()
        };
        !self.world.notes_full
            && !self.world.own_full
            && self.processes.iter().all(idle)
            && !self.others.iter().any(Other::is_writing)
    }

    /// What is wrong at this moment, if anything.
    pub fn wrong(&self) -> Option<String> {
        self.witness.check_always(self).or_else(|| self.is_at_rest().then(|| self.witness.check_at_rest(self))?)
    }
}

/// Rules left out for a whole case, by name.
pub fn without(rules: &[Rule]) -> Rules {
    rules.iter().fold(Rules::ALL, |all, r| all.without(*r))
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Event::Wish(life, wish) => write!(f, "{life}: the user: {wish:?}"),
            Event::Call(life, call, Answer::Well) => write!(f, "{life}:   {call:?}"),
            Event::Call(life, call, Answer::Holds(file)) => write!(f, "{life}:   {call:?} = {}", shown(*file)),
            Event::Call(life, call, answer) => write!(f, "{life}:   {call:?} = {answer:?}"),
            Event::CallFails(life, call, luck) => write!(f, "{life}:   {call:?} {luck:?} (!)"),
            Event::Ends(life, Outcome::Started { log, .. }) => write!(f, "{life}: started, log {log}"),
            Event::Ends(life, Outcome::Found(path, file)) => write!(f, "{life}: found in {path:?}: {}", shown(*file)),
            Event::Ends(life, Outcome::CarriedOut { last, out, .. }) => {
                write!(f, "{life}: carried out {last:?}; out came {}", shown(*out))
            }
            Event::Ends(life, outcome) => write!(f, "{life}: {outcome:?}"),
            Event::Other(i, how, file) => write!(f, "another program ({i}, {how:?}); the page now: {}", shown(*file)),
            other => write!(f, "{other:?} (!)"),
        }
    }
}
