//! D3 and D5: how the errands of one file are carried out, from wherever an earlier try has come.
//!
//! The same function serves the first try, a later one after a failure, and the start after a crash. What lies under an
//! errand's number tells how far one had come, so nothing has to be remembered but the log.

use crate::graph::{Graph, Seen};
use crate::line::Line;
use crate::log::is_missing;
use crate::text::Was;
use crate::{FilePath, Held, Hindrance, Number, Why};
use calls::{Kind, Rename, System};
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

/// Errands of one file that follow one another, done in one go: the file is to hold what the last one wants. A deletion
/// is always alone, so that what was there before it goes to the trash as it was saved.
pub(crate) struct Work {
    pub(crate) path: FilePath,
    /// What the file held before the first of them.
    pub(crate) from: Held,
    pub(crate) steps: Vec<Step>,
}

pub(crate) struct Step {
    pub(crate) number: Number,
    pub(crate) to: Held,
    /// An earlier try may have left something under this number.
    pub(crate) begun: bool,
    /// *tried* stands in the log.
    pub(crate) tried: bool,
    /// This text of another program lies under the number and is taken in. It is left there until ours takes its place: else
    /// nothing would lie there, as after a rename that was done.
    pub(crate) taken_in: Option<Was>,
    /// The log could not take it (D10).
    pub(crate) loose: bool,
}

pub(crate) enum Carried {
    /// The file holds what this errand wants, and that is in the log. `out`: what was in its place, and lies where the
    /// errand has put it.
    Done { number: Number, out: Held, now: Held },
    /// This lies under the errand's number, which was not carried out: another program wrote into our file, and then a loss
    /// of power took back our rename (M8).
    WrittenInto { number: Number, holds: Held },
    /// Nothing was changed: the file holds something else than the errands start from.
    Else(Seen),
    /// It changed while it was read; nothing was changed by us.
    Unquiet,
    /// Some call failed, and may have been done all the same.
    Failed(Why),
    /// A newer writer is there (D1).
    Replaced,
    /// Only for `take_back`: nothing of these errands was done.
    TakenBack,
    /// Only for `take_back`: nobody knows whether something of them was done.
    Doubtful(Why),
}

/// What a job of the files needs from the log, which another thread writes.
pub(crate) trait Logbook {
    /// Returns when the line is flushed.
    fn append(&self, line: Line) -> Result<(), Why>;
    fn is_replaced(&self) -> Result<bool, Why>;
}

enum HowFar {
    NotBegun,
    /// The text lies under the number.
    Ready,
    /// Something else lies there, and our rename puts nothing there: only another program can have written it.
    WrittenInto(Held),
    /// The text is in the file's place; what was there lies under the number, or in the trash.
    InPlace,
    /// Neither under the number nor in the file's place: the power was lost in the middle of a rename (exFAT). Or it was
    /// done, and somebody has removed the file since; nobody can tell, and it is no loss to write it once more.
    Torn,
}

/// Where all that was tried before has left the file.
enum Stand<'a> {
    /// This errand was done already.
    InPlace(&'a Step),
    WrittenInto(&'a Step, Held),
    /// `ready`: the last errand's text lies ready. `from`: what the file has to hold now.
    Before {
        ready: bool,
        from: Held,
    },
}

/// One go at one file.
pub(crate) struct Carrying<'a, S, L> {
    pub(crate) graph: &'a Graph<S>,
    pub(crate) log: &'a L,
    pub(crate) work: &'a Work,
    /// `Sizes::save_takes`
    pub(crate) takes: Duration,
}

impl<'a, S: System, L: Logbook> Carrying<'a, S, L> {
    pub(crate) fn carry_out(self) -> Carried {
        self.try_it().unwrap_or_else(Carried::Failed)
    }

    /// Before the errands are struck out (D10): was one of them done after all?
    pub(crate) fn take_back(self) -> Carried {
        self.try_to_take_back().unwrap_or_else(Carried::Doubtful)
    }

    fn path(&self) -> &'a Path {
        self.work.path.as_ref()
    }

    fn folder(&self) -> &'a Path {
        self.path().parent().unwrap_or(Path::new(""))
    }

    /// Where the errand puts what it takes out of the file's place.
    fn aside(&self, step: &Step) -> std::path::PathBuf {
        if step.to.is_some() { self.graph.temp(step.number) } else { self.graph.trash(step.number, &self.work.path) }
    }

    fn try_it(&self) -> Result<Carried, Why> {
        let last = self.work.steps.last().expect("there is no work without an errand");
        self.graph.is_there()?;
        let (ready, from) = match self.go_on()? {
            Stand::Before { ready, from } => (ready, from),
            Stand::InPlace(step) => return self.finish(step),
            Stand::WrittenInto(step, holds) => return Ok(Carried::WrittenInto { number: step.number, holds }),
        };

        if let Some(end) = self.look_first(last, &from)? {
            return Ok(end);
        }
        match &last.to {
            None => self.graph.make_folder_of(&self.aside(last))?,
            Some(text) => {
                self.graph.make_folder_of(self.path())?;
                if !ready {
                    self.graph.make_folder_of(&self.aside(last))?;
                    self.graph.prepare(last.number, text, self.path())?;
                }
                // Also if it lay there already: nobody knows whether its name is on the medium.
                self.graph.flush_folder(Path::new(crate::TEMPS))?;
                if !self.takes.is_zero() {
                    self.graph.inside.sleep(self.takes);
                }
            }
        }
        self.graph.is_there()?;
        if self.log.is_replaced()? {
            return Ok(Carried::Replaced);
        }
        match self.put_in_place(last, &from)? {
            None => self.finish(last),
            Some(other) => Ok(other),
        }
    }

    /// `Some`: there is nothing to be done, or not yet.
    fn look_first(&self, last: &Step, from: &Held) -> Result<Option<Carried>, Why> {
        if last.to.is_none() {
            // What was deleted is always in the trash (D3): whatever the file holds, or, if the power has taken it or
            // another program, even at this moment, the text that it had.
            let there = self.graph.kind(self.path())?;
            match &self.work.from {
                Some(text) if from.is_none() || there.is_none() => return self.write_into_trash(last, text).map(Some),
                _ if there == Some(Kind::File) => return Ok(None),
                _ => {}
            }
        }
        self.graph.may_change(self.path())?;
        let Some(seen) = self.graph.read(self.path())? else { return Ok(Some(Carried::Unquiet)) };
        // Of the older ones only if the file is not as it was: else there would be nothing that somebody else has done.
        let is_done = |s: &&Step| s.to == seen.holds && (s.number == last.number || seen.holds != *from);
        if let Some(step) = self.work.steps.iter().rfind(is_done) {
            // Another program wrote the very same, or removed it as we wanted to; or our rename was not told of. It is not
            // called saved before it is on the medium (M5).
            self.graph.flush_file(self.path())?;
            self.flush_folders(step)?;
            self.say_done(step)?;
            return Ok(Some(Carried::Done { number: step.number, out: None, now: seen.holds }));
        }
        if seen.holds != *from {
            return Ok(Some(Carried::Else(seen)));
        }
        if !seen.writable {
            return Err(std::io::Error::from(ErrorKind::PermissionDenied).into());
        }
        Ok(None)
    }

    fn write_into_trash(&self, step: &Step, text: &[u8]) -> Result<Carried, Why> {
        let (temp, aside) = (self.graph.temp(step.number), self.aside(step));
        self.graph.make_folder_of(&temp)?;
        self.graph.prepare(step.number, text, self.path())?;
        self.graph.make_folder_of(&aside)?;
        self.graph.inside.rename(&temp, &aside, Rename::Over)?;
        self.flush_folders(step)?;
        self.graph.flush_folder(Path::new(crate::TEMPS))?; // or a loss of power leaves the copy there too
        self.finish(step)
    }

    /// D5.
    fn go_on(&self) -> Result<Stand<'a>, Why> {
        let work = self.work;
        let (mut ready, mut from) = (false, work.from.clone());
        // What stands in the folders may not be on the medium: a crash must not take it back after it was believed.
        work.steps.iter().filter(|s| s.begun).try_for_each(|s| self.flush_folders(s))?;
        // A deletion is looked into also at its first try: if somebody else has removed the file, what the user deleted
        // still has to come into the trash.
        for (i, step) in work.steps.iter().enumerate().filter(|(_, s)| s.begun || s.to.is_none()) {
            match self.how_far(step)? {
                HowFar::InPlace => return Ok(Stand::InPlace(step)),
                HowFar::WrittenInto(holds) => return Ok(Stand::WrittenInto(step, holds)),
                // One that a later errand has overtaken is left alone until the log says that it is over: with *tried* in
                // the log, nothing under its number would mean that it was done.
                HowFar::Ready => ready = i + 1 == work.steps.len(),
                HowFar::Torn => from = None,
                HowFar::NotBegun => {}
            }
        }
        Ok(Stand::Before { ready, from })
    }

    /// The names at both ends (M5), first the end where a text has come to stand that is nowhere else: if the power goes
    /// between the two, it stands in both places, and not in none.
    fn flush_folders(&self, step: &Step) -> Result<(), Why> {
        let aside = self.aside(step);
        let mut folders = [aside.parent().unwrap_or(Path::new("")), self.folder()];
        if step.to.is_some() && !self.swaps()? {
            folders.reverse();
        }
        for folder in folders {
            match self.graph.flush_folder(folder) {
                Err(e) if !is_missing(&e) => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Else the text gets into its place by a rename, after *tried* was logged.
    fn swaps(&self) -> Result<bool, Why> {
        Ok(self.work.from.is_some() && self.graph.ways()?.swap)
    }

    /// The table of M8.
    fn how_far(&self, step: &Step) -> Result<HowFar, Why> {
        let there = self.graph.read_now(&self.aside(step))?;
        let here = self.graph.read_now(self.path())?;
        Ok(match (there, &step.to) {
            // Also if the same lies under the number: somebody may be writing into what came out.
            (_, Some(_)) if here == step.to => HowFar::InPlace,
            // Only one half of the move has outlived a loss of power. What came out stands in its old place too.
            (there @ Some(_), _) if here == there => HowFar::NotBegun,
            (Some(_), None) => HowFar::InPlace,
            (None, None) if here.is_none() => HowFar::Torn,
            (None, None) => HowFar::NotBegun,
            (Some(text), Some(to)) if text == *to => HowFar::Ready,
            (his @ Some(_), Some(_)) if step.tried => {
                let is_taken_in = step.taken_in.as_ref().is_some_and(|was| was.is(&his));
                if is_taken_in { HowFar::NotBegun } else { HowFar::WrittenInto(his) }
            }
            (Some(_), Some(_)) => HowFar::InPlace,
            (None, Some(_)) if step.tried && here.is_none() => HowFar::Torn,
            // The old text is there again, or still: this rename was torn too, or never done.
            (None, Some(_)) if step.tried && here != self.work.from => HowFar::InPlace,
            (None, Some(_)) => HowFar::NotBegun,
        })
    }

    /// M1. The one function after which another text stands under the file's name. `Some`: it was not done.
    fn put_in_place(&self, step: &Step, from: &Held) -> Result<Option<Carried>, Why> {
        let files = &self.graph.inside;
        let (path, aside) = (self.path(), self.aside(step));
        if step.to.is_none() {
            // If something has this name already, it is the same text (`how_far`). It may even be the same file with two
            // names, after a loss of power; then a rename does nothing and says that it was done.
            match files.remove(&aside) {
                Err(e) if !is_missing(&e) => return Err(e.into()),
                _ => {}
            }
            files.rename(path, &aside, Rename::Over)?;
            return Ok(None);
        }
        if self.swaps()? {
            files.rename(&aside, path, Rename::Swap)?;
            return Ok(None);
        }

        // After these renames nothing lies under the number any more, as if nothing had been begun: hence *tried*.
        if !step.tried {
            match self.log.append(Line::Tried(step.number)) {
                Err(why) if !step.loose || why.kind == Hindrance::Replaced => return Err(why),
                _ => {}
            }
        }
        match self.graph.read(path)? {
            None => return Ok(Some(Carried::Unquiet)),
            Some(seen) if seen.holds != *from => return Ok(Some(Carried::Else(seen))),
            Some(_) => {}
        }
        // Over an old file a gap remains here, between the look and the rename.
        let is_new = from.is_none() && self.graph.ways()?.if_free;
        files.rename(&aside, path, if is_new { Rename::IfFree } else { Rename::Over })?;
        Ok(None)
    }

    /// The second half of D3: the errand's text is in place; make that last, log it, and look at what came out.
    fn finish(&self, step: &Step) -> Result<Carried, Why> {
        self.flush_folders(step)?;
        let out = self.graph.read_now(&self.aside(step))?;
        let said = if self.log.is_replaced()? { Err(Hindrance::Replaced.into()) } else { self.say_done(step) };
        match said {
            Err(why) if why.kind == Hindrance::Replaced => {
                self.put_back(step, &out)?;
                Ok(Carried::Replaced)
            }
            said => said.map(|()| Carried::Done { number: step.number, out, now: step.to.clone() }),
        }
    }

    /// M3. What was expected to come out may stay out: the new writer wants the same.
    fn put_back(&self, step: &Step, out: &Held) -> Result<(), Why> {
        if out.is_some() && *out != self.work.from {
            let how = if step.to.is_some() { Rename::Swap } else { Rename::IfFree };
            self.graph.inside.rename(&self.aside(step), self.path(), how)?;
            self.graph.flush_folder(self.folder())?;
        }
        Ok(())
    }

    fn say_done(&self, step: &Step) -> Result<(), Why> {
        let (path, n) = (self.work.path.clone(), step.number);
        match self.log.append(if step.loose { Line::Loose(path, n) } else { Line::Finished(path, n) }) {
            // The log takes nothing, and the file has the text. The next log will begin without this errand.
            Err(why) if step.loose && why.kind != Hindrance::Replaced => Ok(()),
            result => result,
        }
    }

    fn try_to_take_back(&self) -> Result<Carried, Why> {
        self.graph.is_there()?;
        match self.go_on()? {
            Stand::InPlace(step) => self.finish(step),
            Stand::WrittenInto(step, holds) => Ok(Carried::WrittenInto { number: step.number, holds }),
            Stand::Before { from, .. } if from == self.work.from => Ok(Carried::TakenBack),
            // The power has taken the file. If the errand were struck out now, it would stay away.
            Stand::Before { .. } => self.try_it(),
        }
    }
}
