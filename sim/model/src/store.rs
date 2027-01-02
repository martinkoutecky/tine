//! D1 to D5 and D9 to D11: what is done with files, call by call. A job gets all it needs when it begins, makes its calls,
//! and hands its outcome to the authority (`authority.rs`), the only one that decides.
//!
//! `?` after a call stands for everything that can happen there: the process dies, or the call fails and the job is over.

use crate::rule::{Rule, Rules};
use crate::text::{File, Text};
use crate::world::*;

/// Why a job goes no further.
pub enum Stop {
    /// This call has not been made yet.
    Next(Call),
    /// A call failed.
    Failed,
    /// Somebody has begun a newer log (D1).
    Replaced,
}
pub type Do<T> = Result<T, Stop>;
pub type Logs = Vec<(u8, Vec<Line>)>;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Job {
    Start,
    /// First the kept texts, then the errands, as one entry; in a new log file if `begin`.
    Log {
        log: u8,
        begin: Option<Memory>,
        /// What another program wrote into a page's file, and the entry relies on, is flushed first.
        flush_first: bool,
        keep: Text,
        entry: Entry,
    },
    /// These errands never happen.
    Strike(u8, Vec<Number>),
    /// Errands of one file, taken together.
    CarryOut(u8, Vec<Errand>),
    /// The log takes nothing: the page is saved all the same (D10).
    SaveLoosely(u8, Errand),
    /// A deletion that failed is to be reported as not done.
    GiveUp(u8, Errand),
    /// The file changed; or, five seconds later, does it still hold the same (D9)?
    Look(Path),
    /// Another look at what was swapped out or moved to the trash. If its errand is still owed: what it writes.
    LookAgain(Sighting, File),
    /// H12. Flushes the folders before what stands in them is believed.
    Settle,
    Forget(Vec<u8>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Outcome {
    /// `strangers`: what lies under numbers the log does not know.
    Started {
        log: u8,
        /// The highest number ever given, as far as lines and files tell.
        given: Number,
        begun: bool,
        logs: Logs,
        memory: Memory,
        pages: [File; 2],
        strangers: Vec<(Name, File)>,
    },
    Logged,
    /// Nor is it known whether something stands in the new log file, if there is one.
    NotBegun {
        made: bool,
    },
    Struck,
    /// The file holds what the last errand wants; `out` came out of its place. If that was not `from`, it is another
    /// program's, and *finished* is still to be logged, together with what follows from it.
    CarriedOut {
        last: Errand,
        from: File,
        out: File,
    },
    GivenUp(Errand),
    /// This lies under the errand's number, though it was never carried out: another program wrote into our file.
    TakenBack(Errand, File),
    Found(Path, File),
    /// Something new stands in what was swapped out.
    StillWritten(Path, Name, File),
    Seen(Name),
    Settled,
    /// The errand without a log could not be carried out, and nothing is left of it.
    NotSaved {
        tried: bool,
    },
    Forgotten,
    Failed,
}

/// The calls of one job. Those already made are answered from the list; the first new one ends the function, and it is
/// run again from its beginning when the answer is there. So a job can be stopped, killed and compared at each call.
pub struct Calls<'a> {
    pub rules: Rules,
    /// Can this drive swap two files? Tried once at opening (14).
    pub swap: bool,
    pub life: Life,
    pub answers: std::slice::Iter<'a, Answer>,
}

impl Calls<'_> {
    fn call(&mut self, call: Call) -> Do<Answer> {
        match self.answers.next() {
            None => Err(Stop::Next(call)),
            Some(Answer::Failed) => Err(Stop::Failed),
            Some(answer) => Ok(answer.clone()),
        }
    }
    fn read(&mut self, name: Name) -> Do<File> {
        let Answer::Holds(file) = self.call(Call::Read(name))? else { unreachable!() };
        Ok(file)
    }
    fn read_logs(&mut self) -> Do<Logs> {
        let Answer::Logs(logs) = self.call(Call::ReadLogs)? else { unreachable!() };
        Ok(logs)
    }
    fn is_replaced(&mut self) -> Do<bool> {
        if !self.rules.hold(Rule::StopForANewerLog) {
            return Ok(false);
        }
        let Answer::Yes(newer) = self.call(Call::IsThereANewerLog(self.life))? else { unreachable!() };
        Ok(newer)
    }
    fn was_tried(&mut self, n: Number) -> Do<bool> {
        let Answer::Yes(tried) = self.call(Call::WasTried(n, self.life))? else { unreachable!() };
        Ok(tried)
    }
    fn append(&mut self, log: u8, lines: Vec<Line>, spare: Spare) -> Do<()> {
        if log == 0 {
            return Ok(()); // no log file at all, or (see `start`) none that can be relied on
        }
        self.call(Call::Append(log, lines, spare))?;
        if self.rules.hold(Rule::FlushTheLog) {
            self.call(Call::FlushLog(log))?;
        }
        Ok(())
    }
    /// D1: before every write.
    fn stop_if_replaced(&mut self) -> Do<()> {
        if self.is_replaced()? { Err(Stop::Replaced) } else { Ok(()) }
    }
}

/// Failing is an answer here, not the end of the job.
fn attempt(done: Do<()>) -> Do<bool> {
    match done {
        Ok(()) => Ok(true),
        Err(Stop::Failed) => Ok(false),
        Err(stop) => Err(stop),
    }
}

impl Job {
    pub fn run(&self, c: &mut Calls) -> Do<Outcome> {
        match self {
            Job::Start => start(c),
            Job::Log { log, begin, flush_first, keep, entry } => {
                if *flush_first && c.rules.hold(Rule::FlushWhatIsTakenIn) {
                    // Its writer may not have done it. If it fails, the entry is made all the same (T15).
                    attempt(c.call(Call::FlushFolder(Folder::Pages)).map(drop))?;
                }
                write_entry(*log, begin.as_ref(), *keep, entry, c)
            }
            Job::Strike(log, numbers) => {
                if c.rules.hold(Rule::VoidIsOneLine) {
                    c.append(*log, vec![Line::Void(numbers.clone())], Spare::Yes)?;
                } else {
                    c.append(*log, numbers.iter().map(|n| Line::Void(vec![*n])).collect(), Spare::Yes)?;
                }
                Ok(Outcome::Struck)
            }
            Job::CarryOut(log, errands) => carry_out(*log, errands, c),
            Job::SaveLoosely(log, errand) => {
                if !c.rules.hold(Rule::LooseAfterwards) {
                    c.append(*log, vec![Line::Loose(errand.path, errand.n)], Spare::Yes)?;
                }
                match carry_out(*log, &[*errand], c) {
                    Err(Stop::Failed) => {}
                    other => return other,
                }
                // Nobody would know its number later. So it is not left before it is clear how far it came.
                let done = matches!(how_far(errand, errand.from, true, c)?, HowFar::InPlace);
                if done || c.read(Name::Page(errand.path))? == errand.to {
                    return Err(Stop::Failed);
                }
                c.call(Call::Remove(Name::Temp(errand.n)))?;
                Ok(Outcome::NotSaved { tried: c.was_tried(errand.n)? })
            }
            Job::GiveUp(log, errand) => give_up(*log, errand, c),
            Job::Look(path) => Ok(Outcome::Found(*path, c.read(Name::Page(*path))?)),
            Job::LookAgain(what, to) => look_again(*what, *to, c),
            Job::Settle => {
                for folder in [Folder::Temps, Folder::Pages, Folder::Trash] {
                    c.call(Call::FlushFolder(folder))?;
                }
                Ok(Outcome::Settled)
            }
            Job::Forget(logs) => forget(logs, c),
        }
    }
}

/// D1: whoever takes the lock begins a new log file. D5: what is still owed is found in the old ones.
fn start(c: &mut Calls) -> Do<Outcome> {
    let mut logs = c.read_logs()?;
    let Answer::Numbers(numbers) = c.call(Call::ListNumbers)? else { unreachable!() };
    let in_logs = logs.iter().flat_map(|(k, lines)| lines.iter().map(Line::number).chain([*k as Number * 100]));
    let in_names = numbers.iter().map(|name| name.number()).filter(|_| c.rules.hold(Rule::NumbersOfFilesCount));
    let given = in_logs.chain(in_names).max().unwrap_or(0);
    let newest = (given / 100) as u8;
    let mut begun = attempt(make_log(newest + 1, c))?;
    if c.rules.hold(Rule::BeginThenRead) && begun {
        logs = c.read_logs()?; // an old writer may have added something until just now
        logs.retain(|(k, _)| *k <= newest);
    }
    let memory = recall(&logs, &numbers);
    let known = |n| memory.owed.iter().any(|e| e.n == n) || memory.looked_at.iter().any(|l| l.name == Name::Temp(n));
    let mut strangers = vec![];
    for name in &numbers {
        if let Name::Temp(n) = name
            && !known(*n)
        {
            strangers.push((*name, c.read(*name)?));
        }
    }
    // What was read there may not be on the medium yet. If a loss of power took it, but not the new file, one would be
    // wrong about what the files held last. If that fails, the new log is enough to go on: it says what is owed.
    // (The last one in which something stands: a start that died may have left an empty one after it.)
    let last = logs.iter().rfind(|(_, lines)| !lines.is_empty()).or(logs.last()).map_or(0, |l| l.0);
    let mut flushed = true;
    if last > 0 && c.rules.hold(Rule::FlushWhatWasRead) {
        flushed = attempt(c.call(Call::FlushLog(last)).map(drop))?;
    }
    let mut log = if begun { newest + 1 } else { last };
    begun = begun && attempt(fill_new_log(log, &memory, &Entry::default(), c))?;
    if !flushed && !begun {
        log = 0; // M4: as if there had never been one, until a new one can be begun
    }
    let pages = [c.read(Name::Page(Path::P))?, c.read(Name::Page(Path::Q))?];
    Ok(Outcome::Started { log, given, begun, logs, memory, pages, strangers })
}

/// Its name is flushed before anything stands in it: lines may go there even if the first one failed.
fn make_log(log: u8, c: &mut Calls) -> Do<()> {
    c.call(Call::MakeLog(log, c.life))?;
    if c.rules.hold(Rule::FlushTheLogsName) {
        c.call(Call::FlushLogFolder)?;
    }
    Ok(())
}

fn fill_new_log(log: u8, memory: &Memory, new: &Entry, c: &mut Calls) -> Do<()> {
    if c.rules.hold(Rule::NewLogCountsAlone) {
        let mut all = memory.clone();
        if !c.rules.hold(Rule::TriedGoesAlong) {
            all.tried.clear();
        }
        c.append(log, vec![Line::Begins(all, new.clone())], Spare::No)?;
    } else if *new != Entry::default() {
        c.append(log, vec![Line::Entry(new.clone())], Spare::No)?;
    }
    Ok(())
}

/// What the log and the numbered files tell a new process.
pub fn recall(logs: &Logs, there: &[Name]) -> Memory {
    let mut owed: Vec<Errand> = vec![];
    let (mut tried, mut looked_at): (Vec<Number>, Vec<Sighting>) = (vec![], vec![]);
    // The errands of the file up to `n` are finished; the oldest of them says what was expected to come out.
    let finish = |owed: &mut Vec<Errand>, looked_at: &mut Vec<Sighting>, path, n| {
        leave_behind(owed, path, n, looked_at);
        let first = owed.iter().find(|e| e.path == path && e.n <= n).copied();
        let last = owed.iter().find(|e| e.n == n).copied();
        if let (Some(first), Some(last)) = (first, last) {
            let name = if last.to.is_some() { Name::Temp(n) } else { Name::Trash(n) };
            looked_at.push(Sighting { path, name, held: first.from, foreign: false });
        }
        owed.retain(|e| e.path != path || e.n > n);
    };
    for line in logs.iter().flat_map(|(_, lines)| lines) {
        if let Line::Begins(all, _) = line {
            (owed, tried, looked_at) = (all.owed.clone(), all.tried.clone(), all.looked_at.clone());
        }
        match line {
            Line::Entry(entry) | Line::Begins(_, entry) => {
                for seen in &entry.taken_in {
                    looked_at.retain(|l| l.name != seen.name);
                    looked_at.extend(Some(*seen).filter(|seen| !matches!(seen.name, Name::Page(_))));
                    if let Name::Page(path) = seen.name {
                        leave_behind(&owed, path, Number::MAX, &mut looked_at);
                        owed.retain(|e| e.path != path);
                    }
                }
                owed.extend(&entry.errands);
            }
            Line::Finished(path, n) => finish(&mut owed, &mut looked_at, *path, *n),
            Line::Void(numbers) => owed.retain(|e| !numbers.contains(&e.n)),
            Line::Loose(path, n) => owed.retain(|e| e.path != *path || e.n > *n),
            Line::Tried(n) => tried.push(*n),
        }
    }
    owed.retain(|e| e.from != e.to);
    owed.sort_by_key(|e| e.n);
    looked_at.retain(|l| there.contains(&l.name));
    tried.retain(|n| owed.iter().any(|e| e.n == *n));
    tried.dedup();
    Memory { owed, tried, looked_at }
}

/// M8: errands of this file before `n` are over, none of them by itself. What they had written lies under their numbers.
pub fn leave_behind(owed: &[Errand], path: Path, n: Number, looked_at: &mut Vec<Sighting>) {
    for errand in owed.iter().filter(|e| e.path == path && e.n < n && e.to.is_some()) {
        let name = Name::Temp(errand.n);
        if !looked_at.iter().any(|l| l.name == name) {
            looked_at.push(Sighting { path, name, held: errand.to, foreign: false });
        }
    }
}

/// D2, D4, D8.
fn write_entry(log: u8, begin: Option<&Memory>, keep: Text, entry: &Entry, c: &mut Calls) -> Do<Outcome> {
    c.stop_if_replaced()?;
    if !keep.is_empty() && c.rules.hold(Rule::KeepFirst) {
        c.call(Call::Keep(keep))?; // D8
    }
    if let Some(memory) = begin {
        if !attempt(make_log(log, c))? {
            return Ok(Outcome::NotBegun { made: false });
        }
        let mut memory = memory.clone();
        for errand in &memory.owed {
            if c.was_tried(errand.n)? {
                memory.tried.push(errand.n);
            }
        }
        if !attempt(fill_new_log(log, &memory, entry, c))? {
            return Ok(Outcome::NotBegun { made: true });
        }
    } else if c.rules.hold(Rule::OneEntry) {
        if *entry != Entry::default() {
            c.append(log, vec![Line::Entry(entry.clone())], Spare::No)?;
        }
    } else {
        for errand in &entry.errands {
            c.append(log, vec![Line::Entry(Entry { errands: vec![*errand], ..entry.clone() })], Spare::No)?;
        }
    }
    if c.rules.hold(Rule::BeginThenRead) {
        c.stop_if_replaced()?; // else the new writer may not have read it, and nobody may be told that it is safe
    }
    Ok(Outcome::Logged)
}

/// D9: empty, gone, or shorter and without its last line.
pub fn is_less(file: File, before: File) -> bool {
    let (Some(before), Some(file)) = (before, file) else { return before.is_some() && file.is_none() };
    file.is_empty() && !before.is_empty() || file.count() < before.count() && (file & before.last_block()).is_empty()
}

/// D3, and D5: from wherever an earlier try has come. The errands follow one another on one file; it holds what the
/// first starts from, and shall hold what the last ends with.
fn carry_out(log: u8, errands: &[Errand], c: &mut Calls) -> Do<Outcome> {
    let (from, last) = (errands[0].from, *errands.last().unwrap());
    let (page, temp) = (Name::Page(last.path), Name::Temp(last.n));

    // D3: the file holds the text of one of them (of several, the last such) and no longer A: so that one is done, by
    // whomever. Those after it go on from there.
    if c.rules.hold(Rule::LookAndErrandAgree) && c.rules.hold(Rule::PageTells) {
        let there = c.read(page)?;
        if there != from
            && there.is_some()
            && let Some(done) = errands.iter().rfind(|e| e.to == there)
        {
            return look_at_what_came_out(log, from, done, c);
        }
    }

    // D5: what lies under the number tells how far one had come.
    let mut ready = false;
    if c.rules.hold(Rule::NumberTells) {
        for errand in errands {
            match how_far(errand, from, errand.n == last.n, c)? {
                HowFar::InPlace => return look_at_what_came_out(log, from, errand, c),
                HowFar::Ready if errand.n == last.n => ready = true,
                HowFar::Ready => take_away(errand.n, c)?, // outdated
                HowFar::TakenBack(his) => return Ok(Outcome::TakenBack(*errand, his)),
                HowFar::NotBegun => {}
            }
        }
    }

    // D3, last sentence but two: if it is already not A, nothing is written.
    let found = c.read(page)?;
    let tears = c.rules.hold(Rule::RenamesTear) && found.is_none();
    let lost = tears && (last.to.is_none() || c.was_tried(last.n)?);
    if found != from && !lost && (last.to.is_some() || found.is_none() || !c.rules.hold(Rule::DeleteThenLook)) {
        if ready {
            take_away(last.n, c)?;
        }
        return Ok(Outcome::Found(last.path, found));
    }

    let Some(text) = last.to else {
        c.stop_if_replaced()?;
        match from {
            // It has left the page, but did not arrive in the trash. The log knows it.
            Some(text) if lost => prepare(Name::Trash(last.n), text, c)?,
            _ => {
                let trash = Name::Trash(last.n);
                if c.rules.hold(Rule::OtherNameFirst) && c.read(trash)?.is_some() {
                    c.call(Call::Remove(trash))?;
                }
                c.call(Call::RenameOver(page, trash))?;
            }
        }
        return look_at_what_came_out(log, from, &last, c);
    };
    if !ready {
        prepare(temp, text, c)?;
    }
    // Also if the number stood there already: nobody knows whether that is on the medium.
    if c.rules.hold(Rule::FlushBeforeTheSwap) {
        c.call(Call::FlushFolder(Folder::Temps))?;
    }
    c.stop_if_replaced()?;
    if !c.swap || from.is_none() {
        // For a new file, and where there is no swap. Over an old file a gap remains between the look and the rename.
        if c.rules.hold(Rule::TriedBeforeTheLook) {
            c.append(log, vec![Line::Tried(last.n)], Spare::Yes)?;
        }
        let found = c.read(page)?;
        if found != from && !(lost && found.is_none()) {
            take_away(last.n, c)?;
            return Ok(Outcome::Found(last.path, found));
        }
        if !c.rules.hold(Rule::TriedBeforeTheLook) {
            c.append(log, vec![Line::Tried(last.n)], Spare::Yes)?;
        }
        c.call(if c.swap { Call::RenameIfFree(temp, page) } else { Call::RenameOver(temp, page) })?;
    } else {
        c.call(Call::Swap(temp, page))?;
    }
    look_at_what_came_out(log, from, &last, c)
}

/// M8: its errand is owed, so it stays. Else "nothing there, and tried" would say that it is finished.
fn take_away(n: Number, c: &mut Calls) -> Do<()> {
    if !c.rules.hold(Rule::NobodyTakesAway) {
        c.call(Call::Remove(Name::Temp(n)))?;
    }
    Ok(())
}

/// The text under the errand's number, whole and flushed.
fn prepare(whole: Name, text: Text, c: &mut Calls) -> Do<()> {
    let whose = if c.rules.hold(Rule::PartsAreOnesOwn) { c.life } else { 0 };
    let part = if c.rules.hold(Rule::NumberWhenWhole) { Name::Part(whole.number(), whose) } else { whole };
    c.call(Call::Begin(part, text))?;
    c.call(Call::Write(part, text))?;
    if c.rules.hold(Rule::FlushTheText) && !attempt(c.call(Call::Flush(part)).map(|_| ()))? {
        if c.rules.hold(Rule::NeverFlushAgain) {
            return Err(Stop::Failed); // 14, "Flush": the next try makes a new file
        }
        c.call(Call::Flush(part))?;
    }
    if part != whole {
        c.call(Call::RenameOver(part, whole))?;
    }
    Ok(())
}

enum HowFar {
    NotBegun,
    TakenBack(File),
    Ready,
    InPlace,
}
fn how_far(errand: &Errand, from: File, page_tells: bool, c: &mut Calls) -> Do<HowFar> {
    if errand.to.is_none() {
        let in_trash = c.read(Name::Trash(errand.n))?;
        // In both places: only one half of the move has outlived a loss of power.
        let half = c.rules.hold(Rule::RenamesTear) && in_trash == c.read(Name::Page(errand.path))?;
        return Ok(if in_trash.is_some() && !half { HowFar::InPlace } else { HowFar::NotBegun });
    }
    // The page holds B: so it is done, whatever a call has said and whatever lies under the number.
    if page_tells && c.rules.hold(Rule::PageTells) && c.read(Name::Page(errand.path))? == errand.to {
        return Ok(HowFar::InPlace);
    }
    Ok(match c.read(Name::Temp(errand.n))? {
        Some(text) if Some(text) == errand.to => HowFar::Ready,
        // The same in both places: half a swap that a loss of power has left.
        text if c.rules.hold(Rule::RenamesTear) && text.is_some() && text == c.read(Name::Page(errand.path))? => {
            HowFar::NotBegun
        }
        his @ Some(_) if c.rules.hold(Rule::TriedPutsNothingThere) && c.was_tried(errand.n)? => HowFar::TakenBack(his),
        Some(_) => HowFar::InPlace,
        None if c.was_tried(errand.n)? && !lost_on_the_way(errand, from, c)? => HowFar::InPlace,
        None => HowFar::NotBegun,
    })
}

/// Of the rename only the half that takes the old name away got on the medium.
fn lost_on_the_way(errand: &Errand, from: File, c: &mut Calls) -> Do<bool> {
    if !c.rules.hold(Rule::RenamesTear) {
        return Ok(false);
    }
    let there = c.read(Name::Page(errand.path))?;
    Ok(there != errand.to && (there == from || there.is_none()))
}

/// The second half of D3. The errand's text is in its place; the old one lies under its number, or in the trash.
fn look_at_what_came_out(log: u8, from: File, errand: &Errand, c: &mut Calls) -> Do<Outcome> {
    let page = Name::Page(errand.path);
    let (old, folder) = match errand.to {
        Some(_) => (Name::Temp(errand.n), Folder::Temps),
        None => (Name::Trash(errand.n), Folder::Trash),
    };
    if c.rules.hold(Rule::FlushAfterTheSwap) {
        // First where the text stands now, then where it has left.
        let mut folders = [Folder::Pages, folder];
        if errand.to.is_none() && c.rules.hold(Rule::FlushWhereItStandsFirst) {
            folders.reverse();
        }
        c.call(Call::FlushFolder(folders[0]))?;
        if c.rules.hold(Rule::FlushBothFolders) {
            c.call(Call::FlushFolder(folders[1]))?;
        }
    }
    let out = c.read(old)?;
    if c.is_replaced()? {
        // D1: the old writer puts back what it has taken away.
        let expected = out == from && c.rules.hold(Rule::PutBackOnlyTheUnknown);
        match errand.to {
            _ if expected => Answer::Well,
            Some(_) if out.is_some() => c.call(Call::Swap(old, page))?,
            None => c.call(Call::RenameIfFree(old, page))?,
            _ => Answer::Well,
        };
        return Err(Stop::Replaced);
    }
    if errand.loose {
        // D10: an errand the log could not take has only this line, and it comes after the file has the text.
        c.append(log, vec![Line::Loose(errand.path, errand.n)], Spare::Yes)?;
    } else {
        c.append(log, vec![Line::Finished(errand.path, errand.n)], Spare::Yes)?;
    }
    if folder == Folder::Temps && out.is_some() && !c.rules.hold(Rule::LookTwice) {
        c.call(Call::Remove(old))?;
    }
    Ok(Outcome::CarriedOut { last: *errand, from, out: if c.rules.hold(Rule::Look) { out } else { None } })
}

/// D3: until it has stood still for five seconds.
fn look_again(Sighting { path, name, held, .. }: Sighting, to: File, c: &mut Calls) -> Do<Outcome> {
    let now = c.read(name)?;
    if now.is_some() && now != held {
        return Ok(Outcome::StillWritten(path, name, now));
    }
    match to {
        Some(text) if c.rules.hold(Rule::NobodyTakesAway) => prepare(name, text, c)?,
        _ if now.is_some() && matches!(name, Name::Temp(_)) => drop(c.call(Call::Remove(name))?),
        _ => {}
    }
    Ok(Outcome::Seen(name))
}

/// D10: "A deletion reported as not done is struck out". First it must be true, and stand in the log.
fn give_up(log: u8, errand: &Errand, c: &mut Calls) -> Do<Outcome> {
    let done = |c: &mut Calls| {
        let in_trash = c.read(Name::Trash(errand.n))?.is_some();
        Ok(in_trash || c.read(Name::Page(errand.path))?.is_none())
    };
    if c.rules.hold(Rule::LookBeforeGivingUp) && done(c)? {
        return Err(Stop::Failed); // it was done after all, or half of it
    }
    if c.rules.hold(Rule::VoidFirst) {
        c.append(log, vec![Line::Void(vec![errand.n])], Spare::Yes)?;
    }
    Ok(Outcome::GivenUp(*errand))
}

/// D11.
fn forget(logs: &[u8], c: &mut Calls) -> Do<Outcome> {
    for log in logs {
        c.call(Call::DropLog(*log))?;
    }
    c.call(Call::FlushLogFolder)?;
    Ok(Outcome::Forgotten)
}
