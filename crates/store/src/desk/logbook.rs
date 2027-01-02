//! What goes into the log, and when a new one is begun or an old one given up (D2, D10, D11; 14, M4).

use super::*;
use crate::line::{EntryLine, ErrandLine, StoodLine};

impl Desk {
    pub(crate) fn next_for_log(&mut self, now: Moment) -> Next<LogJob> {
        let mut orders = vec![];
        let is_undecided = self.orders.front().is_some_and(Order::is_doubtful);
        let may_try = (self.has_log && !is_undecided)
            || self.closing
            || self.stuck.as_ref().is_none_or(|(_, again)| *again <= now);
        let mut waits = None;
        while let Some(order) = self.orders.front().filter(|_| may_try) {
            if let Order::Void { asked, .. } = order {
                // What it strikes out has to be known first, and that no lane is about to do it.
                let hinders = |path: &FilePath| self.files[path].busy || self.files[path].is_begun();
                let is_known = self.replaced || self.closing || !self.paths_of(asked).iter().any(hinders);
                if orders.is_empty() && is_known {
                    orders.extend(self.orders.pop_front());
                } else if !is_known && !is_undecided && waits.is_none() {
                    // The file may take as long as it likes, and what comes after does not wait for it.
                    waits = self.orders.pop_front();
                    continue;
                }
                break;
            }
            orders.extend(self.orders.pop_front());
        }
        waits.into_iter().for_each(|order| self.orders.push_front(order));
        let lines = std::mem::take(&mut self.lines);
        if !lines.is_empty() || !orders.is_empty() {
            return Next::Do(LogJob::Write { lines, orders });
        }
        if let Some(i) = self.emptying.iter().position(|e| e.up_to.is_none()).filter(|_| !self.replaced) {
            return Next::Do(LogJob::NoteEmptying(self.emptying.remove(i)));
        }
        if self.closing && self.lanes == 0 {
            return Next::End;
        }
        if self.replaced {
            return Next::Wait(NEVER);
        }
        match &self.stuck {
            Some((_, again)) if *again > now => return Next::Wait(again - now),
            None if self.has_log => {}
            _ => return Next::Do(LogJob::Begin),
        }
        // The new log would say what is owed, with the text from which it goes, and the last line of what was swapped out.
        let waits = |e: &Emptying| {
            let mut names: BTreeSet<&FilePath> = e.page.iter().map(|whose| &whose.page).collect();
            for (from, to) in self.moved.iter().rev().filter(|_| e.page.is_some()) {
                if names.contains(to) {
                    names.insert(from);
                }
            }
            // one that no log knows can be of any page: a loss of power has brought it back
            let is_unknown = self.asides.iter().any(|a| a.path.is_none());
            is_unknown || self.unsettled().any(|path| names.is_empty() || names.contains(path))
        };
        let ready = self.emptying.iter().enumerate().find_map(|(i, e)| Some((i, e.up_to?)).filter(|_| !waits(e)));
        if let Some((i, up_to)) = ready.filter(|_| !self.closing) {
            return Next::Do(LogJob::Empty(self.emptying.remove(i), up_to));
        }
        let old = &self.logs[..self.logs.len().saturating_sub(1)];
        let goes = |(_, youngest): &(u32, Moment)| youngest.saturating_add(self.young).max(self.give_up_from);
        match old.iter().take_while(|log| goes(log) <= now).last() {
            Some((up_to, _)) => Next::Do(LogJob::GiveUp { up_to: *up_to }),
            None => Next::Wait(old.first().map_or(NEVER, |log| goes(log).saturating_sub(now).min(NEVER))),
        }
    }

    /// Files of which the opening of a new log speaks.
    fn unsettled(&self) -> impl Iterator<Item = &FilePath> {
        self.owing.iter().chain(self.asides.iter().filter_map(|a| a.path.as_ref()))
    }

    /// For the history: what is owed without an entry in any log. All else that an opening says was said before, perhaps of
    /// a page that has another name by now.
    pub(crate) fn untold(&self, opening: &Line) -> Vec<Line> {
        let Line::Opening(owed, _) = opening else { return vec![] };
        let is_loose = |o: &&OwedLine| self.files[&o.path].owed.iter().any(|now| now.number == o.number && now.loose);
        let stood = |o: &OwedLine| {
            let one = |ours, holds: &Held| StoodLine { at: o.since, path: o.path.clone(), ours, holds: holds.clone() };
            [one(false, &o.from), one(true, &o.to)].map(Line::Stood)
        };
        owed.iter().filter(is_loose).flat_map(stood).collect()
    }

    pub(crate) fn append(&mut self, line: Line) -> u64 {
        self.tickets += 1;
        self.lines.push((self.tickets, line));
        self.tickets
    }

    pub(crate) fn answer_to(&mut self, line: u64) -> Option<Result<(), Why>> {
        self.line_answers.remove(&line)
    }

    /// The lines of these orders. `at`: the time of day, in milliseconds since 1970.
    pub(crate) fn lines_of(&self, orders: &mut [Order], at: u64) -> Vec<Line> {
        let mut lines = vec![];
        for order in orders {
            let has_line = order.has_line();
            match order {
                Order::Entry { entry, numbers, .. } if has_line => {
                    let errand = |(errand, number): (&Errand, &Number)| {
                        let Errand { path, from, to } = errand.clone();
                        ErrandLine { number: *number, path, from, to }
                    };
                    let at_the_start = entry.seen.iter().cloned();
                    let at_the_start = at_the_start.map(|(path, holds)| SeenLine { path, holds, out_by: None });
                    let sighted = entry.taken_in.iter().filter_map(|id| Some(self.sightings.get(id)?.1.clone()));
                    let seen = at_the_start.chain(sighted).collect();
                    let errands: Vec<ErrandLine> = entry.errands.iter().zip(&*numbers).map(errand).collect();
                    let (note, answers) = (entry.note.clone(), entry.answers.clone());
                    let apart = entry.apart;
                    lines.push(Line::Entry(EntryLine { at, note, answers, seen, errands, apart }));
                    let moved = |(from, to): &(FilePath, FilePath)| {
                        Line::Moved(from.clone(), to.clone(), self.files.moves_alone(from, to))
                    };
                    lines.extend(entry.moved.iter().map(moved));
                }
                Order::Void { asked, struck, .. } => {
                    *struck = self.struck(asked);
                    if !struck.is_empty() {
                        lines.push(Line::Void(struck.clone()));
                    }
                }
                Order::Stood { path, text, by } => {
                    let (path, holds) = (path.clone(), Some(text.clone()));
                    lines.push(Line::Stood(StoodLine { at, path, ours: matches!(by, StoodBy::Tine), holds }));
                }
                _ => {}
            }
        }
        lines
    }

    /// All of them, or none, so that no act is left half (D10): none if one is done already, or if on one of the files
    /// another errand was built that is not among them.
    fn struck(&self, asked: &[Number]) -> Vec<Number> {
        let is_last = |n: &Number| {
            let owing = self.owing.iter().map(|path| &self.files[path].owed);
            let owed = owing.into_iter().find(|owed| owed.iter().any(|o| o.number == *n));
            owed.is_some_and(|owed| owed.iter().skip_while(|o| o.number != *n).all(|o| asked.contains(&o.number)))
        };
        if asked.iter().all(is_last) { asked.to_vec() } else { vec![] }
    }

    /// What another program wrote and this entry relies on (M5): files that owe something which it ends, as it takes in
    /// what stands there, for if that went with a loss of power, nobody would owe the text any more; and all files that an
    /// act over several rests on, for if an older text came back, what the act has moved away would stand twice.
    /// `before`: what goes into the log before it, in the same append.
    pub(crate) fn to_be_flushed(&self, entry: &Entry, before: &[Order]) -> Vec<FilePath> {
        let will_owe = |path: &FilePath| {
            before.iter().any(|order| match order {
                Order::Entry { entry, .. } => entry.errands.iter().any(|e| e.path == *path),
                _ => false,
            })
        };
        let act = entry.errands[..entry.act()].iter().map(|e| &e.path).chain(&entry.rests_on);
        let moved = act.filter(|path| self.files.get(path).is_some_and(|f| f.may_be_unflushed));
        let sighted = entry.taken_in.iter().filter_map(|id| self.sightings.get(id));
        let in_place = sighted.filter(|(_, _, found)| *found == Found::InPlace).map(|(path, ..)| path);
        let ended = in_place.filter(|path| !self.files[*path].owed.is_empty() || will_owe(path));
        ended.chain(moved).cloned().collect::<BTreeSet<_>>().into_iter().collect()
    }

    pub(crate) fn line_done(&mut self, number: u64, line: &Line, result: Result<(), Why>) {
        if let Line::Tried(n) = line {
            // The opening of a new log has to say so from now on; of a save without the log also if this failed.
            let owed = self.owing.iter().flat_map(|path| &self.files[path].owed).find(|o| o.number == *n);
            if let Some(path) = owed.filter(|o| o.loose || result.is_ok()).map(|o| o.errand.path.clone()) {
                self.file(&path).owed.iter_mut().filter(|o| o.number == *n).for_each(|o| o.tried = true);
            }
        }
        self.line_answers.insert(number, result);
    }

    /// `began`: when the log's thread took it up. A pause that is counted from there runs beside the flush.
    pub(crate) fn order_done(&mut self, order: Order, fate: Fate, began: Moment, now: Moment) {
        match (order, fate) {
            (Order::Entry { ticket, entry, numbers, drops, .. }, Fate::Stands) => {
                self.logged(*entry, &numbers, began, now);
                self.drops.extend(drops);
                ticket.into_iter().for_each(|t| self.post(Message::Flushed(t)));
            }
            (Order::Void { ticket, struck, .. }, Fate::Stands) => {
                for path in self.paths_of(&struck) {
                    let file = self.files.get_mut(&path).expect("it owes something");
                    let kept: Vec<Owed> = file.owed.extract_if(.., |o| !struck.contains(&o.number)).collect();
                    self.end_owed(&path, Number { log: u32::MAX, count: 0 });
                    kept.into_iter().for_each(|o| self.owe(o));
                }
                self.striking.retain(|s| s.0 != ticket);
                self.post(Message::Void(ticket, struck));
            }
            (Order::Entry { ticket: Some(ticket), .. }, Fate::Fails(why)) => self.post(Message::Failed(ticket, why)),
            (Order::Entry { ticket: None, drops, .. }, Fate::Fails(_)) => {
                for number in drops {
                    self.asides.push(Aside::new(number, None, false, vec![], now + LONGEST_RETRY));
                }
            }
            (Order::Void { ticket, .. }, Fate::Fails(why)) => {
                self.striking.retain(|s| s.0 != ticket);
                self.post(Message::Failed(ticket, why));
            }
            (Order::Entry { ticket: Some(ticket), .. } | Order::Void { ticket, .. }, Fate::Unknown(why))
                if self.closing =>
            {
                self.post(Message::Failed(ticket, why));
            }
            (mut order, Fate::Unknown(_)) => {
                if let Order::Entry { doubtful, .. } | Order::Void { doubtful, .. } = &mut order {
                    *doubtful = true;
                }
                self.orders.push_front(order);
            }
            (Order::Kept(ticket) | Order::Forget(ticket, _), Fate::Fails(why)) => {
                self.post(Message::Failed(ticket, why))
            }
            (Order::Forget(ticket, _), Fate::Stands) => self.post(Message::Forgotten(ticket)),
            (Order::Stood { by, .. }, Fate::Stands) => {
                self.drops.extend(if let StoodBy::Aside(number) = by { Some(number) } else { None });
            }
            (Order::Stood { path, text, by }, Fate::Fails(_)) => match by {
                StoodBy::Aside(number) => {
                    let aside = Aside::new(number, Some(path), false, vec![Was::of(&Some(text))], now + LONGEST_RETRY);
                    self.asides.push(Aside { unlogged: true, ..aside });
                }
                StoodBy::Tine => drop(self.loosely_saved.entry(path).or_insert(text)),
                StoodBy::Others => self.loosely_replaced.push((path, text)),
            },
            (Order::Kept(_) | Order::Renamed(_) | Order::Address(_), _) => {}
        }
    }

    pub(crate) fn tell_kept(&self, ticket: Ticket, kept: Vec<Kept>) {
        self.post(Message::KeptTexts(ticket, kept));
    }

    fn logged(&mut self, entry: Entry, numbers: &[Number], began: Moment, now: Moment) {
        for id in &entry.taken_in {
            let Some((path, line, found)) = self.sightings.remove(id) else { continue };
            match found {
                Found::InPlace => {
                    self.end_owed(&path, Number { log: u32::MAX, count: 0 });
                    self.file(&path).sighted = None;
                    self.look_again(&path, now);
                }
                Found::SwappedOut(number) => {
                    for aside in self.asides.iter_mut().filter(|a| a.number == number) {
                        aside.sighting = None;
                        aside.known.push(Was::of(&line.holds));
                    }
                }
            }
        }
        if let Some((_, youngest)) = self.logs.last_mut() {
            *youngest = now;
        }
        let unsettled: BTreeSet<FilePath> = self.unsettled().cloned().collect();
        self.moved.retain(|(from, _)| unsettled.contains(from));
        let of_the_act = &numbers[..entry.act()];
        self.moved.extend(entry.moved);
        for (errand, number) in entry.errands.into_iter().zip(numbers) {
            if errand.from == errand.to {
                continue;
            }
            let hurry = of_the_act.contains(number);
            let (act, note) = (if hurry { of_the_act[0] } else { *number }, entry.note.clone());
            let (number, since) = (*number, began);
            let (begun, left_behind, is_theirs, tried, loose) = (false, false, false, false, false);
            let taken_in = None;
            self.owe(Owed {
                number,
                act,
                errand,
                note,
                since,
                hurry,
                begun,
                left_behind,
                is_theirs,
                taken_in,
                tried,
                loose,
            });
        }
    }

    // ---- New logs

    pub(crate) fn next_log(&mut self) -> u32 {
        self.highest_log += 1;
        self.highest_log
    }

    pub(crate) fn highest_log(&self) -> u32 {
        self.highest_log
    }

    /// All that is owed or still looked at. `now` and `at` are the same moment on the two clocks.
    pub(crate) fn opening(&self, now: Moment, at: u64) -> Line {
        let line = |file: &File, o: &Owed| OwedLine {
            number: o.number,
            act: o.act,
            path: o.errand.path.clone(),
            from: o.errand.from.clone(),
            to: o.errand.to.clone(),
            note: o.note.clone(),
            tried: o.tried,
            since: at.saturating_sub((now - file.lacks_since).max(0) as u64),
        };
        let files = || self.owing.iter().map(|path| &self.files[path]);
        let mut owed: Vec<OwedLine> = files().flat_map(|f| f.owed.iter().map(move |o| line(f, o))).collect();
        owed.sort_by_key(|o| o.number);
        let aside = |a: &Aside| {
            if a.unlogged {
                return None;
            }
            let (number, path, known) = (a.number, a.path.clone()?, a.known.clone());
            Some(AsideLine { number, path, in_trash: a.in_trash, known })
        };
        let taken_in = |o: &Owed| {
            let known = vec![o.taken_in.clone()?];
            Some(AsideLine { number: o.number, path: o.errand.path.clone(), in_trash: false, known })
        };
        let taken_in = files().flat_map(|f| f.owed.iter().filter_map(taken_in));
        Line::Opening(owed, self.asides.iter().filter_map(aside).chain(taken_in).collect())
    }

    pub(crate) fn begun_log(&mut self, number: u32, opening: &Line, now: Moment) {
        self.logs.push((number, now));
        self.has_log = true;
        self.set_stuck(None, now);
        if let Line::Opening(lines, _) = opening {
            for line in lines {
                let owed = &mut self.file(&line.path).owed;
                owed.iter_mut().filter(|o| o.number == line.number).for_each(|o| o.loose = false);
            }
        }
        self.log_what_stood();
    }

    pub(super) fn log_takes_all(&self) -> bool {
        self.has_log && self.stuck.is_none()
    }

    /// D10: what was saved while the log took nothing may be written over by others at any moment.
    pub(super) fn log_what_stood(&mut self) {
        if self.log_takes_all() {
            for (path, text) in std::mem::take(&mut self.loosely_replaced) {
                self.order(Order::Stood { path, text, by: StoodBy::Others });
            }
            for (path, text) in std::mem::take(&mut self.loosely_saved) {
                self.order(Order::Stood { path, text, by: StoodBy::Tine });
            }
        }
    }

    pub(crate) fn gave_up_logs(&mut self, up_to: u32, result: Result<(), Why>, now: Moment) {
        match result {
            Ok(()) => {
                let given_up = self.logs.extract_if(.., |(number, _)| *number <= up_to).map(|(number, _)| number);
                self.to_sort.past.extend(given_up);
            }
            Err(why) => {
                self.give_up_from = now + LONGEST_RETRY;
                self.is_history_late(Some(why));
            }
        }
    }

    /// No new log can be made, but an older one takes the lines that must go in.
    pub(crate) fn log_goes_on(&mut self) {
        self.has_log = true;
    }

    pub(crate) fn has_no_log(&mut self) {
        self.has_log = false;
    }

    pub(crate) fn set_stuck(&mut self, why: Option<Why>, now: Moment) {
        if self.stuck.is_some() != why.is_some() {
            self.post(Message::LogStuck(why.clone()));
        }
        self.stuck = why.map(|why| (why, now + STANDS_STILL));
    }

    /// After each job.
    pub(crate) fn say_if_quiet(&mut self) {
        if !self.quiet && self.owing.is_empty() && self.orders.is_empty() && self.lines.is_empty() {
            self.quiet = true;
            self.post(Message::Quiet);
        }
    }

    pub(crate) fn say_closed(&self) {
        self.post(Message::Closed);
    }
}
