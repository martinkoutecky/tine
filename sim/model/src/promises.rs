//! What the user was promised (`spec/12`), and a witness who remembers what was typed, seen and said.
//! The witness knows what Tine cannot: who had read what before writing.

use crate::authority::{LogState, Tine, Told, Wish};
use crate::others::{How, Other, What, Written};
use crate::state::State;
use crate::store::{Job, Outcome};
use crate::text::{File, MINE, NOTHING, THEIRS, Text};
use crate::world::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Fate {
    Open,
    /// It died before anybody was told.
    Unknown,
    Done,
    Refused,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Witness {
    /// Every word that must still be somewhere.
    words: Text,
    /// Of the words typed here: those a crash must not take, as they are in the log, flushed, or in a file.
    safe: Text,
    /// For each page all it may hold, from the last text that is safe to the newest.
    may_hold: [Vec<File>; 2],
    /// The words an action moves, from where, to where, and what was said of it.
    act: Option<(Text, Path, Path, Fate)>,
    /// What the pages will hold if that action happens.
    if_done: [File; 2],
    /// What a page holds whose deletion is not accepted yet.
    deleting: Option<(Path, Text)>,
    /// What a page held when it was deleted here.
    deleted: Option<(Path, Text)>,
    others_wrote: [bool; 2],
    others_deleted: bool,
    stayed_away: bool,
    /// One writes in pieces.
    in_pieces: bool,
    /// Lines of a file that was taken in which are neither on the page nor kept.
    silently: Text,
    /// Words of the original that other programs, knowing them, took away.
    others_removed: Text,
    /// How many copies other programs wrote back unchanged.
    copies: u8,
    crashed: bool,
    pub two_writers: bool,
    died_saving_loosely: bool,
    pub log_flush_failed: bool,
    /// The flush of a log failed, the process died, the next one read the lines all the same, and then the power took
    /// them. So Tine may be wrong about what a file held last, and take its own version for another program's: a deletion
    /// or a removal may be undone, but no text is lost.
    lines_read_in_vain: bool,
    /// And that process could begin no new log either, but went on with what it had read: then an act over two pages may
    /// be half done, and a text stands in both.
    half_an_act: bool,
    /// For a moment there was no file: whoever read that, and then deletes the new one, has not seen what he deletes.
    made_anew: bool,
    /// Where renames tear, the power went at a rename of ours. If another program writes then, before or after, what it had
    /// read of ours counts as its own (01, "Where protection ends").
    torn: bool,
}

impl Witness {
    pub fn new(pages: [File; 2]) -> Witness {
        Witness {
            words: pages.iter().flatten().fold(NOTHING, |all, t| all | *t),
            safe: NOTHING,
            may_hold: pages.map(|p| vec![p]),
            act: None,
            if_done: [None; 2],
            deleting: None,
            deleted: None,
            others_wrote: [false; 2],
            others_deleted: false,
            stayed_away: false,
            in_pieces: false,
            silently: NOTHING,
            others_removed: NOTHING,
            copies: 0,
            crashed: false,
            two_writers: false,
            died_saving_loosely: false,
            log_flush_failed: false,
            lines_read_in_vain: false,
            half_an_act: false,
            made_anew: false,
            torn: false,
        }
    }

    // ---- what the witness sees

    pub fn wished(&mut self, wish: Wish, before: [File; 2], tine: &Tine, told: Told) {
        for path in PATHS {
            let (old, new) = (before[path as usize], tine.pages[path as usize].now);
            if old != new {
                let (had, has) = (old.unwrap_or(NOTHING), new.unwrap_or(NOTHING));
                self.words = (self.words - (had - has)) | (has - had);
                self.may_hold[path as usize].push(new);
            }
        }
        match wish {
            Wish::Delete(path) => {
                self.deleting = before[path as usize].map(|t| (path, t)).filter(|_| told != Told::ActRefused);
            }
            Wish::Move(block, a, b) => {
                let moved = before[a as usize].unwrap_or(NOTHING) & block.blocks();
                self.act = Some((moved, a, b, if told == Told::ActRefused { Fate::Refused } else { Fate::Open }));
            }
            Wish::Rename(a, b) => {
                let moved = before[a as usize].unwrap_or(NOTHING);
                self.act = Some((moved, a, b, if told == Told::ActRefused { Fate::Refused } else { Fate::Open }));
            }
            Wish::Recase(_) => self.made_anew = true,
            Wish::Write(..) | Wish::Erase(..) => {}
        }
        for errand in tine.act.iter().flatten() {
            self.if_done[errand.path as usize] = errand.to;
        }
    }

    pub fn told(&mut self, told: Told, job: &Job, outcome: &Outcome, tine: &Tine) {
        match told {
            Told::Nothing => {}
            Told::Safe | Told::ActDone => {
                let Job::Log { entry, .. } = job else { unreachable!() };
                if told == Told::ActDone {
                    self.is_deleted();
                    self.fate(Fate::Done);
                    for path in PATHS {
                        self.may_hold[path as usize].push(tine.pages[path as usize].now);
                    }
                }
                entry.errands.iter().for_each(|e| self.is_safe(e.path, e.to));
            }
            Told::ActRefused => {
                self.deleting = None;
                self.fate(Fate::Refused);
            }
            Told::NotDeleted(path, text) => {
                self.words = self.words | (text.unwrap_or(NOTHING) - self.others_removed);
                self.may_hold[path as usize] = vec![text];
                self.deleted = None;
            }
        }
        if let Outcome::CarriedOut { last, .. } = outcome {
            self.is_safe(last.path, last.to);
        }
        if let (Job::GiveUp(_, errand), Outcome::Failed) = (job, outcome) {
            self.is_not_given_up(errand);
        }
        let (name, found) = match outcome {
            Outcome::Found(path, file) => (Name::Page(*path), *file),
            Outcome::StillWritten(_, name, file) => (*name, *file),
            // (If it is the other half of a torn rename, it is our own text, also with something of his in it.)
            Outcome::TakenBack(errand, file) => (Name::Temp(errand.n), *file),
            Outcome::CarriedOut { last, out, .. } if last.to.is_some() && *out != last.to => (Name::Temp(last.n), *out),
            Outcome::CarriedOut { last, out, .. } if last.to.is_none() => (Name::Trash(last.n), *out),
            _ => return,
        };
        // (Swapped out and without a word of others, it may be what Tine wrote itself: H39.)
        if let (Some(seen), Some(text)) = (tine.taken_in.last(), found)
            && seen.name == name
            && seen.held == found
            && (matches!(name, Name::Page(_)) || !(text & THEIRS).is_empty())
        {
            // If a deletion is still owed: on the page that goes to the trash.
            let page = &tine.pages[seen.path as usize];
            // What Tine has written itself is no news, unless something of his in it were nowhere.
            let is_own = !matches!(name, Name::Page(_)) && page.versions.iter().filter(|v| **v == found).count() > 1;
            let text = if is_own { text & THEIRS } else { text };
            let page = page.now.or(page.pending.last().and_then(|e| e.from)).unwrap_or(NOTHING);
            self.silently = self.silently | (text - page.blocks() - tine.keep);
        }
    }
    fn is_safe(&mut self, path: Path, text: File) {
        self.safe = self.safe | (text.unwrap_or(NOTHING) & MINE);
        let texts = &mut self.may_hold[path as usize];
        if let Some(i) = texts.iter().rposition(|t| *t == text) {
            texts.drain(..i);
        }
    }
    fn is_deleted(&mut self) {
        if let Some((path, text)) = self.deleting.take() {
            self.deleted = Some((path, text));
            self.words = self.words - text;
            self.may_hold[path as usize].push(None);
        }
    }
    fn fate(&mut self, fate: Fate) {
        if let Some(act) = &mut self.act {
            act.3 = fate;
        }
    }

    pub fn other_wrote(&mut self, path: Path, other: &Other, written: &Written) {
        self.words = (self.words | written.new) - written.gone;
        self.others_removed = (self.others_removed | written.gone) - written.new;
        if (other.is_writing() || other.ended) && other.how != How::Syncs {
            self.others_wrote[path as usize] = true;
        }
        self.others_deleted |= written.deleted || matches!(other.how, How::AwayAndBack | How::AwayForLong);
        self.stayed_away |= other.how == How::AwayForLong;
        self.in_pieces |= other.how == How::InPieces;
        self.copies += u8::from(other.ended && other.what == What::Nothing);
    }
    pub fn excuse(&mut self, words: Text) {
        self.words = self.words - words;
        self.others_removed = self.others_removed | words;
    }
    /// It may be struck out already, though nobody was told: then the page is back at the next start.
    pub fn dies_with(&mut self, job: Option<&Job>) {
        match job {
            Some(Job::GiveUp(_, errand)) => {
                self.may_hold[errand.path as usize].push(errand.from);
            }
            // "The log full: a kill between a save and its *loose*": older words may come back.
            Some(Job::SaveLoosely(..)) => self.died_saving_loosely = true,
            _ => {}
        }
    }
    pub fn power_went(&mut self, has_no_new_log: bool, world: &World) {
        self.torn |= world.drive.tears && world.has_unflushed_names();
        self.lines_read_in_vain |= self.crashed && self.log_flush_failed;
        self.half_an_act |= self.lines_read_in_vain && has_no_new_log;
    }
    /// Its line may stand there although the call failed; if the process dies now, nobody is told either.
    fn is_not_given_up(&mut self, errand: &Errand) {
        let may = &mut self.may_hold[errand.path as usize];
        if !may.contains(&errand.from) {
            may.insert(may.len() - 1, errand.from);
        }
    }
    pub fn died(&mut self, one_of_two: bool) {
        self.is_deleted(); // perhaps
        self.words = self.words - (MINE - self.safe);
        if let Some((_, _, _, fate @ Fate::Open)) = &mut self.act {
            *fate = Fate::Unknown;
            PATHS.iter().for_each(|p| self.may_hold[*p as usize].push(self.if_done[*p as usize]));
        }
        self.crashed = true;
        self.two_writers |= one_of_two;
    }

    // ---- the promises

    /// At every moment.
    pub fn check_always(&self, state: &State) -> Option<String> {
        // "What you write is in the page's file"; what is not said to be unsaved is in the file, also after a power cut.
        let process = state.processes.last()?;
        if process.tine.started && !self.two_writers && state.processes.len() == 1 && !state.world.pages_flushed() {
            for path in PATHS {
                let page = &process.tine.pages[path as usize];
                if process.tine.is_saved(path) && !self.others_wrote[path as usize] {
                    let there = state.world.page(path);
                    let lost = there == page.now && state.world.after_power().iter().any(|w| w.page(path) != there);
                    if lost {
                        return Some(format!("{path:?} is reported as saved, but a loss of power would take it back"));
                    }
                }
            }
        }
        // "If a file cannot be written, your text is kept safe": what fits nowhere may be lost, but not what fits.
        let idle = process.is_idle() && state.world.own_full && !state.world.notes_full;
        let nothing_to_do = || process.tine.file_jobs(|p, known| state.world.page(p) != known, true).is_empty();
        if idle && process.tine.log_state == LogState::Stuck && nothing_to_do() {
            let pending = process.tine.pages.iter().flat_map(|p| &p.pending).filter_map(|e| e.to);
            let nowhere = pending.fold(NOTHING, |all, t| all | t) - state.world.anywhere();
            if nowhere.is_empty() {
                return None;
            }
            return Some("typed text is in no file and in no log, though the notes' disk has room".into());
        }
        None
    }

    /// When all is done that Tine wants to do, and nobody is writing.
    pub fn check_at_rest(&self, state: &State) -> Option<String> {
        let tine = &state.processes.last()?.tine;
        let files = PATHS.map(|p| state.world.page(p));
        let in_files = files[0].unwrap_or(NOTHING) | files[1].unwrap_or(NOTHING);
        let kept = state.world.kept;
        let trash = state.world.trash();

        // D8: "Nothing vanishes silently, neither ours nor his."
        let silently = self.silently - kept - (if self.deleted.is_some() { trash } else { NOTHING });
        if !silently.is_empty() {
            return Some(format!("stood in another program's file, and went without a word: {silently:?}"));
        }

        // The window shows what the file holds.
        for path in PATHS {
            let page = &tine.pages[path as usize];
            if page.now != files[path as usize] {
                return Some(format!(
                    "{path:?} shows {} but its file holds {}",
                    shown(page.now),
                    shown(files[path as usize])
                ));
            }
        }

        // "What you typed or did is never lost"; "nothing anyone wrote disappears because two changes met"; kept texts:
        // "a copy in the list of unsaved texts".
        // (Without a swap: if his text fell into the gap, his next one tells wrongly what he had read. Then a copy in the
        // trash will do. Nor does more remain if of two others one writes into the file on its way there, and a loss of power
        // takes what the other has just put in its place.)
        let words = self.words - state.world.fell_into_gap;
        let two_others = state.others.len() > 1;
        let unseen = self.made_anew && self.others_deleted;
        let in_trash = self.deleted.is_some() || unseen || two_others || !state.world.fell_into_gap.is_empty();
        let lost = words - in_files - kept - (if in_trash { trash } else { NOTHING });
        // (After a torn rename the page's file may have a second name, our number or a part's. If he has it open while ours
        // takes its place, his text ends up there. Under a number the next start takes it to the kept texts, H14; a part's
        // name nobody reads: he was too late, as if the file had no name left.)
        let lost = lost - (if self.torn { state.world.under_numbers() & THEIRS } else { NOTHING });
        if !lost.is_empty() {
            return Some(format!("lost: {lost:?}"));
        }

        if self.two_writers {
            return None; // the lock was lost: no more is promised (01, "Where protection ends", N4)
        }

        // "The program read the page a few minutes ago, you typed more, and then it writes its copy back. What you typed
        // since is still there": on the page, not only in the kept texts. The same copy twice is taken as meant.
        if !self.others_deleted && self.copies < 2 && self.deleted.is_none() {
            // (Of two others the second may write back what the first had not finished: then it is among the kept texts.)
            let off = (words & MINE) - in_files - (if two_others { kept } else { NOTHING });
            if !off.is_empty() {
                return Some(format!("no longer on the page, though nobody who had seen it removed it: {off:?}"));
            }
        }

        // "What touches several pages happens whole or not at all"; "never doubled or moved to the wrong place".
        // (Unless another program took a page away for long and then brought it back: all of it is taken as new.)
        if let Some((moved, a, b, fate)) = self.act.filter(|_| !self.stayed_away) {
            let [here, there] = [a, b].map(|p| files[p as usize].unwrap_or(NOTHING) & moved);
            let moved = moved & self.words;
            let torn_with_his = self.torn && self.others_wrote != [false; 2];
            if !(here & there).is_empty() && (self.in_pieces || self.half_an_act || torn_with_his) {
                return None; // "a block moved away from there may stand on both pages"
            }
            if !(here & there).is_empty() {
                return Some(format!("in both pages: {:?}", here & there));
            }
            if fate == Fate::Refused && !(there & moved).is_empty() {
                return Some(format!("the action was refused, yet it happened: {there:?} is in {b:?}"));
            }
            if fate == Fate::Done && !(here & moved).is_empty() {
                return Some(format!("the action was shown as done, yet {here:?} is still in {a:?}"));
            }
            if !here.is_empty() && !there.is_empty() {
                return Some(format!("half done: {here:?} in {a:?}, {there:?} in {b:?}"));
            }
        }

        // Without other programs the files hold exactly what was wished, up to what a crash may take: nothing comes back,
        // and a deletion reported as not done has not happened.
        if self.others_wrote == [false; 2] && !self.died_saving_loosely && !self.lines_read_in_vain {
            for path in PATHS {
                let may = &self.may_hold[path as usize];
                let may = if self.crashed { &may[..] } else { &may[may.len() - 1..] };
                if !may.contains(&files[path as usize]) {
                    return Some(format!(
                        "{path:?} holds {}, but should hold one of {may:?}",
                        shown(files[path as usize])
                    ));
                }
            }
        }

        // "Any file of the graph that Tine deletes at your word can be got back: it goes to the graph's trash folder."
        if let Some((path, text)) = self.deleted {
            let text = if self.crashed { text - (MINE - self.safe) } else { text };
            let missing = text - trash - in_files - kept - self.others_removed - state.world.fell_into_gap;
            if !missing.is_empty() {
                return Some(format!("{path:?} was deleted, and {missing:?} is not in the trash"));
            }
        }
        None
    }
}
