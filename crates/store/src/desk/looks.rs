//! What is to be looked at, and whether what was seen is another program's (D6, D9, D12).

use super::*;
use crate::eyes::{Rival, Sight, There};
use crate::graph::Seen;

impl Desk {
    pub(super) fn sight(&mut self, path: &FilePath, holds: &Held, found: Found) -> Sighting {
        self.tickets += 1;
        let id = SightingId(self.tickets);
        let out_by = if let Found::SwappedOut(number) = found { Some(number) } else { None };
        let line = SeenLine { path: path.clone(), holds: holds.clone(), out_by };
        self.sightings.insert(id, (path.clone(), line, found));
        Sighting { id, path: path.clone(), holds: holds.clone(), found }
    }

    pub(super) fn tell(&self, found: Vec<Sighting>) {
        if !found.is_empty() {
            self.post(Message::Changed(found));
        }
    }

    /// What a file holds now, against what it held. `sure`: it is known to be something else than was expected.
    pub(super) fn judge(
        &mut self,
        path: &FilePath,
        seen: Seen,
        sure: bool,
        found: &mut Vec<Sighting>,
        now: Moment,
    ) -> Look {
        let Seen { holds, stamp, writable, is_fresh } = seen;
        let is_wanted = !sure && self.files.get(path).is_some_and(|file| self.is_wanted(file, &holds));
        let file = self.files.of(path);
        let same = !sure && (file.was.is(&holds) || is_wanted);
        if same {
            file.stamp = stamp.filter(|_| file.was.is(&holds));
            if file.less.take().is_some() {
                file.trouble = None;
            }
            return if writable { Look::Same } else { Look::CannotBeWritten(read_only()) };
        }
        if file.asked && file.wants_read && file.owed.is_empty() {
            // Listed and then written by us, before the caller asked for it. It may take no notice of the answer, as it knows
            // the page by now; so what is new comes once more as a change.
            self.look_again(path, now);
            return Look::Same;
        }
        // Whoever reads it for the first time has nothing that it could take away.
        let is_new = file.wants_read && !file.asked;
        if file.was.is_more_than(&holds) && !is_new {
            // Somebody has read what is there and written it otherwise: it was all that there is.
            let is_meant = |l: &Less| !l.holds.may_go_on_as(&holds) && !l.holds.is_more_than(&holds);
            let news = file.less.is_none();
            let less = match file.less.take() {
                Some(less) if less.holds.is(&holds) => Some(less),
                Some(less) if is_meant(&less) => None,
                before => {
                    let first = before.as_ref().map_or(now, |l| l.first);
                    let until = (now + STANDS_STILL).min(first + LONGEST_WAIT);
                    Some(Less { holds: Was::of(&holds), first, until })
                }
            };
            if let Some(less) = less.filter(|l| l.until > now) {
                file.less = Some(less);
                self.dirty.insert(path.clone(), Unrest { first: now, last: now });
                if news {
                    self.post(Message::Waiting(path.clone()));
                }
                return Look::Waiting;
            }
        }
        file.less = None;
        file.was = Was::of(&holds);
        // What it held at the first reading may have stood there for years.
        file.may_be_unflushed = is_fresh || !is_new;
        file.stamp = stamp;
        file.listed = holds.is_some();
        if file.wants_read && file.owed.is_empty() {
            return Look::Same; // the caller learns it as the answer to `read`
        }
        file.asked = true;
        let sighting = self.sight(path, &holds, Found::InPlace);
        self.file(path).sighted = Some(sighting.id);
        found.push(sighting);
        Look::Changed
    }

    // ---- The lanes of eyes

    pub(crate) fn next_for_eyes(&mut self, now: Moment) -> Next<EyeJob> {
        if self.closing {
            self.lanes -= 1;
            return Next::End;
        }
        if self.replaced {
            return Next::Wait(NEVER);
        }
        let free = |desk: &Desk, path: &FilePath| desk.files.get(path).is_none_or(|f| !f.busy);
        if let Some(at) = self.looks.iter().position(|l| l.todo.is_empty() || l.todo.iter().any(|p| free(self, p))) {
            let mut looking = self.looks.remove(at).expect("it was just found");
            let (mut these, mut later) = (vec![], vec![]);
            while these.len() < READ_AT_ONCE
                && let Some(path) = looking.todo.pop_front()
            {
                if free(self, &path) { these.push(path) } else { later.push(path) }
            }
            looking.todo.extend(later);
            return Next::Do(EyeJob::Look { files: self.take_in_hand(&these, true), answers: Some(looking) });
        }

        let mut soonest = now + NEVER;
        let mut due = vec![];
        for (path, unrest) in &self.dirty {
            let file = self.files.get(path);
            if file.is_some_and(|f| f.busy || f.sighted.is_some() || f.is_begun()) {
                continue; // it is looked at when that is over
            }
            let quiet = (unrest.last + QUIET).min(unrest.first + LONGEST_UNREST);
            let less = file.filter(|f| !f.noticed).and_then(|f| f.less.as_ref());
            let at = less.map_or(quiet, |l| l.until.max(quiet));
            if at <= now {
                due.push((at, path.clone()));
            } else {
                soonest = soonest.min(at);
            }
        }
        if !due.is_empty() {
            due.sort_unstable();
            let these: Vec<FilePath> = due.into_iter().take(AT_ONCE).map(|d| d.1).collect();
            self.dirty.retain(|path, _| !these.contains(path));
            return Next::Do(EyeJob::Look { files: self.take_in_hand(&these, false), answers: None });
        }

        // One after the other, or an older list would come last and say that a new file is gone.
        if !self.is_exploring {
            let due = self.unexplored.extract_if(.., |_, at| *at <= now);
            let places: Vec<String> = due.map(|(path, _)| path).collect();
            if !places.is_empty() {
                self.is_exploring = true;
                return Next::Do(EyeJob::Explore(places));
            }
            soonest = self.unexplored.values().fold(soonest, |s, at| s.min(*at));
        }

        let mut these = vec![];
        while these.len() < READ_AT_ONCE
            && let Some(path) = self.reads.pop_front()
        {
            let file = self.file(&path);
            // Whatever hinders now is followed by a look.
            if file.wants_read && !file.busy && file.owed.is_empty() && file.sighted.is_none() {
                these.push(path);
            }
        }
        if !these.is_empty() {
            return Next::Do(EyeJob::Look { files: self.take_in_hand(&these, true), answers: None });
        }
        Next::Wait(soonest - now)
    }

    fn take_in_hand(&mut self, files: &[FilePath], must_read: bool) -> Vec<Ask> {
        let ask = |path: &FilePath| {
            let rivals = self.files.rivals(path);
            let file = self.file(path);
            let is_named = std::mem::take(&mut file.named);
            (file.busy, file.noticed) = (true, false);
            // Without a stamp, "nothing there" is only what we know if there was nothing.
            let is_unseen = file.stamp.is_none() && file.was.print.is_some();
            let must_read = must_read || is_named || file.wants_read || file.less.is_some() || is_unseen;
            Ask { path: path.clone(), stamp: file.stamp.clone(), must_read, rivals }
        };
        files.iter().map(ask).collect()
    }

    pub(super) fn look_again(&mut self, path: &FilePath, at: Moment) {
        self.dirty.entry(path.clone()).or_insert(Unrest { first: at, last: at });
    }

    pub(crate) fn looked(&mut self, seen: Vec<(FilePath, Sight)>, mut answers: Option<Looking>, now: Moment) {
        let mut found = vec![];
        let mut read = vec![];
        for (path, sight) in seen {
            self.file(&path).busy = false;
            let look = self.saw(&path, sight, &mut found, &mut read, now);
            match (look, &mut answers) {
                (Some(look), Some(looking)) => looking.done.push((path, look)),
                (None, Some(looking)) => looking.todo.push_back(path),
                (_, None) => {}
            }
        }
        self.tell(found);
        read.into_iter().for_each(|message| self.post(message));
        match answers {
            Some(Looking { ticket, todo, done }) if todo.is_empty() => self.post(Message::Looked(ticket, done)),
            Some(looking) => self.looks.push_back(looking),
            None => {}
        }
    }

    /// `None`: it has to be looked at once more.
    fn saw(
        &mut self,
        path: &FilePath,
        sight: Sight,
        found: &mut Vec<Sighting>,
        read: &mut Vec<Message>,
        now: Moment,
    ) -> Option<Look> {
        let file = self.file(path);
        if file.sighted.is_some() {
            self.look_again(path, now);
            return Some(Look::Changed);
        }
        match sight {
            Sight::Unchanged { writable } => {
                Some(if writable { Look::Same } else { Look::CannotBeWritten(read_only()) })
            }
            Sight::Unquiet => {
                self.dirty.insert(path.clone(), Unrest { first: now, last: now });
                None
            }
            Sight::Cannot(why) => {
                if std::mem::take(&mut file.wants_read) {
                    read.push(Message::Read(path.clone(), Err(why.clone())));
                }
                if file.asked {
                    // With the folder every file is missing: one try says as much as all.
                    let again = now + if why.kind == Hindrance::FolderGone { LONGEST_RETRY } else { SECOND };
                    self.dirty.insert(path.clone(), Unrest { first: again, last: again });
                }
                Some(Look::CannotBeRead(why))
            }
            Sight::Read(seen) => {
                if file.is_begun() {
                    self.look_again(path, now);
                    return Some(Look::Same); // what it holds is our own doing, or will be judged by the errand
                }
                let holds = seen.holds.clone();
                let look = self.judge(path, seen, false, found, now);
                let file = self.file(path);
                if file.wants_read && file.owed.is_empty() && !matches!(look, Look::Waiting | Look::Changed) {
                    (file.wants_read, file.asked) = (false, true);
                    read.push(Message::Read(path.clone(), Ok(holds)));
                }
                Some(look)
            }
        }
    }

    pub(crate) fn noticed(&mut self, notice: calls::Notice, now: Moment) {
        let is_beside = |path: &str| !path.is_empty() && crate::eyes::is_left_out(path);
        if !matches!(&notice, calls::Notice::At(path) if path.to_str().is_some_and(is_beside)) {
            self.notices += 1;
        }
        let path = match notice {
            calls::Notice::At(path) => path.to_str().map(String::from),
            calls::Notice::Everywhere => Some(String::new()),
            calls::Notice::NotAll => {
                if std::mem::take(&mut self.has_notices) {
                    self.post(Message::NoNotices);
                }
                Some(String::new())
            }
        };
        // A name that is no text can't be a file of the graph.
        let Some(path) = path else { return };
        if crate::eyes::is_left_out(&path) {
            return;
        }
        let Some(file) = FilePath::new(&path) else {
            self.unexplored.entry(path).or_insert(now + QUIET);
            return;
        };
        // The drive may call it by another name than we do.
        let names: Vec<FilePath> = self.files.twins(&file).chain([&file]).cloned().collect();
        for name in names {
            if self.files.get(&name).is_some_and(|f| f.asked) {
                let known = self.file(&name);
                (known.noticed, known.named) = (true, true);
                self.dirty
                    .entry(name)
                    .and_modify(|unrest| unrest.last = now)
                    .or_insert(Unrest { first: now, last: now });
            } else if name == file {
                self.unexplored.entry(path.clone()).or_insert(now + QUIET);
            }
        }
    }

    /// See `known.rs`.
    pub(crate) fn rivals(&self, path: &FilePath) -> Vec<Rival> {
        self.files.rivals(path)
    }

    pub(crate) fn may_explore(&mut self) {
        self.is_exploring = false;
    }

    pub(crate) fn explored(&mut self, place: &str, there: Result<There, Why>, now: Moment) {
        let is_named = matches!(there, Ok(There::File(_)));
        let (there, closed) = match there {
            Ok(There::Nothing) => (vec![], vec![]),
            Ok(There::File(path)) => (vec![path], vec![]),
            Ok(There::Folder { files, closed, .. }) => (files, closed),
            Err(_) => {
                self.unexplored.insert(place.into(), now + STANDS_STILL);
                return;
            }
        };
        // Of what lies in a closed folder nothing is known.
        let is_in = |path: &FilePath, folder: &str| folder.is_empty() || Path::new(path.as_str()).starts_with(folder);
        let below = |path: &FilePath| is_in(path, place) && !closed.iter().any(|folder| is_in(path, folder));
        self.unexplored.extend(closed.iter().map(|folder| (folder.clone(), now + LONGEST_RETRY)));
        let there: BTreeSet<FilePath> = there.into_iter().collect();
        let known = self.files.paths().filter(|p| below(p)).cloned();
        let all: BTreeSet<FilePath> = known.chain(there.iter().cloned()).collect();
        let (mut came, mut went, mut touched) = (vec![], vec![], vec![]);
        for path in all {
            let is_there = there.contains(&path);
            let file = self.file(&path);
            let was_there = std::mem::replace(&mut file.listed, is_there);
            match (was_there, is_there) {
                _ if file.asked => {
                    file.noticed = true;
                    self.look_again(&path, now);
                }
                _ if file.wants_read => {} // the answer to that tells
                (false, true) => came.push(path),
                (true, false) => went.push(path),
                (true, true) if is_named => touched.push(path),
                _ => {}
            }
        }
        if !(came.is_empty() && went.is_empty() && touched.is_empty()) {
            self.post(Message::Listed { came, went, touched });
        }
        // One that was asked for since this list was begun waits for the next.
        if place.is_empty() && !self.unexplored.contains_key("") {
            for mut looking in std::mem::take(&mut self.rereads) {
                let first: BTreeSet<FilePath> = looking.todo.iter().cloned().collect();
                let read =
                    self.files.paths().filter(|p| self.files.get(p).is_some_and(|f| f.asked) && !first.contains(p));
                looking.todo.extend(read.cloned());
                let cannot = || Look::CannotBeRead(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into());
                looking.done.extend(closed.iter().filter_map(|folder| Some((FilePath::new(folder)?, cannot()))));
                self.looks.push_back(looking);
            }
        }
    }
}
