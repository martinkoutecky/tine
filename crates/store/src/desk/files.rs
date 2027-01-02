//! The jobs of the lane that changes files, and what was swapped out (D3, D5, D10).

use super::*;
use crate::errand::Carried;

impl Desk {
    pub(crate) fn next_for_files(&mut self, now: Moment) -> Next<FileJob> {
        if self.closing {
            self.lanes -= 1;
            return Next::End;
        }
        if self.replaced {
            return Next::Wait(NEVER);
        }
        if self.waits_for_copy() {
            self.says_why_it_waits(now);
            return Next::Wait(NEVER);
        }
        if now < self.may_write_from {
            return Next::Wait(self.may_write_from - now);
        }
        if let Some(path) = self.to_take_back() {
            let file = self.file(&path);
            file.busy = true;
            return Next::Do(FileJob::TakeBack(Desk::work(file, &file.owed)));
        }
        let mut soonest = now + NEVER;
        let mut first: Option<(Number, &FilePath)> = None;
        for path in &self.owing {
            let file = &self.files[path];
            match self.due(file) {
                Some(due) if due <= now => {
                    let number = file.owed[0].number;
                    if first.is_none_or(|f| number < f.0) {
                        first = Some((number, path));
                    }
                }
                Some(due) => soonest = soonest.min(due),
                None => {}
            }
        }
        if let Some((_, path)) = first {
            let path = path.clone();
            let work = Desk::work(&self.files[&path], self.together(&self.files[&path]));
            self.file(&path).busy = true;
            return Next::Do(FileJob::CarryOut(work));
        }
        if !self.drops.is_empty() {
            return Next::Do(FileJob::Drop(std::mem::take(&mut self.drops)));
        }
        for aside in &mut self.asides {
            if aside.busy || aside.sighting.is_some() {
                continue;
            }
            if aside.due <= now {
                aside.busy = true;
                return Next::Do(FileJob::LookAside(aside.number, aside.path.clone(), aside.in_trash));
            }
            soonest = soonest.min(aside.due);
        }
        Next::Wait(soonest - now)
    }

    /// A file of which errands are to be struck out that an earlier try may have done (D10).
    fn to_take_back(&self) -> Option<FilePath> {
        let can = |path: &FilePath| {
            let file = &self.files[path];
            !file.busy && file.is_begun() && !file.waits_for_theirs()
        };
        self.striking.iter().find_map(|(_, asked)| self.paths_of(asked).into_iter().find(can))
    }

    pub(crate) fn carried(&mut self, work: &Work, carried: Carried, now: Moment) {
        let path = &work.path;
        let last = work.steps.last().map(|s| s.number);
        self.file(path).busy = false;
        match carried {
            Carried::Done { number, out, now: holds } => {
                let file = self.file(path);
                file.was = Was::of(&holds);
                (file.stamp, file.trouble, file.listed) = (None, None, holds.is_some());
                file.may_be_unflushed = false;
                let in_trash = holds.is_none();
                if out.is_some() {
                    // What lies under the number is no longer ours to throw away: `came_out` sees to it.
                    file.owed.iter_mut().filter(|o| o.number == number).for_each(|o| o.left_behind = false);
                }
                self.end_owed(path, number);
                // It may have been in place for long, and others may have written since (D5).
                self.look_again(path, now);
                if in_trash && let Some(id) = self.file(path).sighted.take() {
                    self.sightings.remove(&id); // it is told once more, as what the deletion has taken along
                }
                let known = [&holds, &work.from];
                let new = if out.is_some() { self.came_out(number, path, in_trash, &known, &out, now) } else { None };
                if work.steps.iter().any(|s| s.number == number && s.loose) {
                    self.asides.iter_mut().filter(|a| a.number == number).for_each(|a| a.unlogged = true);
                    holds.into_iter().for_each(|text| drop(self.loosely_saved.insert(path.clone(), text)));
                    self.log_what_stood();
                }
                self.post(Message::Finished(path.clone(), number, new));
            }
            Carried::WrittenInto { number, holds } => {
                let mut to = None;
                for owed in self.file(path).owed.iter_mut().filter(|o| o.number == number) {
                    (owed.left_behind, owed.is_theirs) = (false, true);
                    to = owed.errand.to.clone();
                }
                let new = self.came_out(number, path, false, &[&to], &holds, now);
                self.tell(new.into_iter().collect());
            }
            Carried::Else(seen) => {
                self.mark(path, last, false);
                let mut found = vec![];
                self.judge(path, seen, true, &mut found, now);
                self.tell(found);
            }
            Carried::Unquiet => {
                self.mark(path, last, false);
                self.file(path).trouble = Some(Trouble { why: None, again: now + QUIET, tries: 0 });
            }
            Carried::Failed(why) => {
                self.mark(path, last, true);
                self.failed(path, why, now);
            }
            Carried::Replaced => self.gives_way(),
            Carried::TakenBack => self.mark(path, last, false),
            Carried::Doubtful(why) => {
                self.mark(path, last, true);
                self.strikes_not(path, &why);
                self.failed(path, why, now);
            }
        }
    }

    /// Whoever wants these struck out isn't kept waiting for the file, but has to ask again.
    fn strikes_not(&mut self, path: &FilePath, why: &Why) {
        let numbers: Vec<Number> = self.files[path].owed.iter().map(|o| o.number).collect();
        let over = self.striking.extract_if(.., |(_, asked)| asked.iter().any(|n| numbers.contains(n)));
        let tickets: Vec<Ticket> = over.map(|(ticket, _)| ticket).collect();
        self.orders.retain(|o| !matches!(o, Order::Void { ticket, .. } if tickets.contains(ticket)));
        tickets.into_iter().for_each(|t| self.post(Message::Failed(t, why.clone())));
    }

    /// A go at the errands up to this one has ended. `begun`: with a failure; else it is known that the file was not
    /// touched. In both cases something may lie under the number.
    fn mark(&mut self, path: &FilePath, last: Option<Number>, begun: bool) {
        for owed in &mut self.file(path).owed {
            owed.left_behind |= Some(owed.number) == last;
            owed.begun = begun && (owed.begun || Some(owed.number) == last);
        }
    }

    fn failed(&mut self, path: &FilePath, why: Why, now: Moment) {
        let file = self.file(path);
        let tries = file.trouble.as_ref().map_or(0, |t| t.tries + 1);
        let again = now + (QUIET << tries.min(16)).min(LONGEST_RETRY);
        let news = file.trouble.as_ref().and_then(|t| t.why.as_ref()) != Some(&why);
        let number = file.owed.first().map(|o| o.number);
        file.trouble = Some(Trouble { why: Some(why.clone()), again, tries });
        if let (true, Some(number)) = (news, number) {
            self.post(Message::Late(path.clone(), number, why));
        }
    }

    pub(crate) fn gives_way(&mut self) {
        if !std::mem::replace(&mut self.replaced, true) {
            self.post(Message::Replaced);
        }
    }

    // ---- What was swapped out (D3)

    /// What lies under this number is dealt with; `None`: nothing lies there any more. If an errand waited for that, it
    /// begins anew, and writes over it.
    fn is_over(&mut self, aside: &Aside, left: Option<Was>) {
        let file = aside.path.as_ref().and_then(|path| self.files.get_mut(path));
        match file.and_then(|file| file.owed.iter_mut().find(|o| o.number == aside.number)) {
            Some(owed) => (owed.is_theirs, owed.left_behind, owed.taken_in) = (false, left.is_some(), left),
            None => self.drops.extend((left.is_some() && !aside.in_trash).then_some(aside.number)),
        }
    }

    /// What is new in it, to be told. `known`: what it may hold without being anything new; the last of them was expected.
    fn came_out(
        &mut self,
        n: Number,
        path: &FilePath,
        in_trash: bool,
        known: &[&Held],
        out: &Held,
        now: Moment,
    ) -> Option<Sighting> {
        let mut aside =
            Aside::new(n, Some(path.clone()), in_trash, known.iter().map(|held| Was::of(held)).collect(), now);
        let new = self.judge_aside(&mut aside, path, out, now);
        self.asides.push(aside);
        new
    }

    /// It holds something new, which is to be told, or is looked at for the first time.
    fn judge_aside(&mut self, aside: &mut Aside, path: &FilePath, holds: &Held, now: Moment) -> Option<Sighting> {
        aside.last = Some(Was::of(holds));
        aside.due = now + STANDS_STILL;
        aside.less = aside.known.last().is_some_and(|was| was.is_more_than(holds));
        if aside.known.iter().any(|was| was.is(holds)) {
            aside.less = false;
            return None;
        }
        (!aside.less).then(|| self.sight_aside(aside, path, holds))
    }

    fn sight_aside(&mut self, aside: &mut Aside, path: &FilePath, holds: &Held) -> Sighting {
        let path = self.files.heir(path).clone();
        let sighting = self.sight(&path, holds, Found::SwappedOut(aside.number));
        aside.sighting = Some(sighting.id);
        sighting
    }

    pub(crate) fn looked_aside(&mut self, number: Number, holds: Result<Held, Why>, now: Moment) {
        let Some(at) = self.asides.iter().position(|a| a.number == number) else { return };
        let mut aside = self.asides.swap_remove(at);
        aside.busy = false;
        let mut new = None;
        match holds {
            Err(_) => aside.due = now + STANDS_STILL,
            // Somebody has removed it, or emptied the trash.
            Ok(None) => return self.is_over(&aside, None),
            Ok(holds) => match aside.path.clone() {
                None => {
                    // The log does not know this number: only a save without the log can have left it (D10).
                    let text = holds.unwrap_or_default();
                    let kept = vec![Unplaced {
                        id: KeptId(self.number()),
                        belongs_to: String::new(),
                        written_as: String::new(),
                        text,
                    }];
                    let entry = Entry { kept, ..Entry::default() };
                    let (numbers, drops) = (vec![], vec![number]);
                    return self.order(Order::Entry {
                        ticket: None,
                        entry: Box::new(entry),
                        numbers,
                        drops,
                        doubtful: false,
                    });
                }
                Some(path) if aside.last.as_ref().is_some_and(|last| last.is(&holds)) => {
                    if !aside.less && aside.unlogged {
                        aside.due = now + STANDS_STILL;
                        match holds.filter(|_| self.log_takes_all()) {
                            Some(text) => self.order(Order::Stood { path, text, by: StoodBy::Aside(number) }),
                            None => self.asides.push(aside),
                        }
                        return;
                    }
                    if !std::mem::take(&mut aside.less) {
                        let left = aside.last.take();
                        return self.is_over(&aside, left);
                    }
                    // It has stood still, so it is believed (D9).
                    new = Some(self.sight_aside(&mut aside, &path, &holds));
                    aside.due = now + STANDS_STILL;
                }
                Some(path) => new = self.judge_aside(&mut aside, &path, &holds, now),
            },
        }
        self.asides.push(aside);
        self.tell(new.into_iter().collect());
    }
}
