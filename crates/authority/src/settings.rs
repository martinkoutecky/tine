//! The settings file of the graph (13): one entry changed in it, the rest byte for byte; and what another program writes there.
use crate::authority::{Authority, Writer};
use crate::beside::says;
use crate::errands::Noted;
use crate::listeners::LONG;
use crate::prepare::Waiting;
use acts::{Cursor, Edited, News, Reason, Set, Step, Told, Who};
use page::{Directory, NEW_SETTINGS, Setting, Settings, hiding_anew};
use rules::{Edit, Page, PageId, Pages, apply};
use std::sync::Arc;
use std::time::Duration;
use store::{Debt, Errand, FilePath, Found, Held, Number, Sighting};

pub(crate) const FILE: &str = "logseq/config.edn";

pub(crate) fn is_settings_file(path: &FilePath) -> bool {
    path.as_str() == FILE
}

/// What is known of the settings file.
#[derive(Default)]
pub(crate) struct SettingsFile {
    /// What it is to say: as it was last read, with what was set here since.
    text: Held,
    /// What it holds once all errands are done.
    held: Held,
    /// All since the graph was opened, also those that are over: another program may have written into the file as one was
    /// carried out, and be found only now.
    errands: Vec<OfSettings>,
    /// It is half written, broken or gone just now: nothing is written into it.
    pub(crate) is_broken: bool,
}

/// What it was to say.
pub(crate) struct Before {
    text: Held,
    is_broken: bool,
}

struct OfSettings {
    number: Number,
    before: Held,
    since: Duration,
    is_done: bool,
    /// Why the last try failed, until it was told.
    why: Option<String>,
}

pub(crate) fn settings_in(holds: &Held) -> Option<Settings> {
    match holds {
        Some(bytes) => Settings::read(str::from_utf8(bytes).ok()?),
        None => Some(Settings::default()),
    }
}

fn with(holds: Held, setting: &Setting) -> Option<Held> {
    let old = match &holds {
        Some(bytes) => str::from_utf8(bytes).ok()?,
        None => NEW_SETTINGS,
    };
    Some(Some(setting.put_into(old)?.into_bytes().into()))
}

impl SettingsFile {
    /// What it says after a start: also what is still owed (D5).
    pub(crate) fn opened(holds: Held, owed: Vec<Debt>, now: Duration) -> Self {
        let errand = |Debt { number, errand, .. }: Debt| OfSettings {
            number,
            before: errand.from,
            since: now,
            is_done: false,
            why: None,
        };
        let errands = owed.into_iter().map(errand).collect();
        let is_broken = settings_in(&holds).is_none();
        SettingsFile { text: holds.clone(), held: holds, errands, is_broken }
    }

    /// Nobody could read it yet.
    pub(crate) fn unknown() -> Self {
        SettingsFile { is_broken: true, ..SettingsFile::default() }
    }

    pub(crate) fn settings(&self) -> Option<Settings> {
        settings_in(&self.text)
    }

    fn owed(&self) -> impl Iterator<Item = &OfSettings> {
        self.errands.iter().filter(|e| !e.is_done)
    }

    pub(crate) fn waits_for_log(&self) -> bool {
        !self.is_broken && self.text != self.held
    }

    pub(crate) fn owes(&self) -> bool {
        self.waits_for_log() || self.owed().next().is_some()
    }

    /// For the next entry of the log, where it gets the number to say with `is_owed`.
    pub(crate) fn hand_in(&mut self) -> Option<Errand> {
        if !self.waits_for_log() {
            return None;
        }
        let path = FilePath::new(FILE).expect("a usual name");
        let from = std::mem::replace(&mut self.held, self.text.clone());
        Some(Errand { path, from, to: self.text.clone() })
    }

    /// Answers with what it was to say before; `None`: it is broken, and stays as it is.
    pub(crate) fn puts(&mut self, settings: &[Setting]) -> Option<Before> {
        let text = settings.iter().try_fold(self.text.clone(), with).filter(|_| !self.is_broken)?;
        Some(self.is_to_say(text))
    }

    /// All of it anew, also if it is broken.
    pub(crate) fn is_to_say(&mut self, text: Held) -> Before {
        Before { text: std::mem::replace(&mut self.text, text), is_broken: std::mem::take(&mut self.is_broken) }
    }

    /// `None`: it isn't yet.
    pub(crate) fn saved(&self) -> Option<Held> {
        (!self.owes()).then(|| self.held.clone())
    }

    pub(crate) fn cannot_be_saved(&self) -> bool {
        self.owed().any(|e| e.why.is_some())
    }

    pub(crate) fn says(&self, text: &[u8]) -> bool {
        !self.is_broken && self.text.as_deref() == Some(text)
    }

    /// What `puts` or `is_to_say` changed was not done.
    pub(crate) fn is_again(&mut self, before: Before) {
        (self.text, self.is_broken) = (before.text, before.is_broken);
    }

    pub(crate) fn is_owed(&mut self, number: Number, before: Held, since: Duration) {
        self.errands.push(OfSettings { number, before, since, is_done: false, why: None });
    }

    /// As if it had never been handed in (T15).
    pub(crate) fn failed(&mut self, number: Number) {
        if let Some(at) = self.errands.iter().position(|e| e.number == number) {
            self.held = self.errands.remove(at).before;
        }
    }

    pub(crate) fn finished(&mut self, number: Number) {
        self.errands.iter_mut().filter(|e| e.number <= number).for_each(|e| e.is_done = true);
    }

    pub(crate) fn late(&mut self, number: Number, why: String) {
        self.errands.iter_mut().filter(|e| e.number == number).for_each(|e| e.why = Some(why.clone()));
    }

    /// Another program's version is there, or was. Answers with what was set here and does not stand now: of two values the
    /// file's holds (D6).
    fn takes_in(&mut self, holds: Held, found: Found) -> Vec<Setting> {
        // what he had read, as far as one can know
        let before = match found {
            Found::InPlace => self.owed().next().map_or(&self.held, |e| &e.before),
            Found::SwappedOut(number) => {
                self.errands.iter().find(|e| e.number == number).map_or(&self.text, |e| &e.before)
            }
        };
        let (was, is) = (settings_in(before).unwrap_or_default(), settings_in(&self.text).unwrap_or_default());
        let set_here = if self.is_broken { vec![] } else { Setting::differing(&was, &is) };
        let is_there = holds.as_ref().is_some_and(|bytes| !bytes.trim_ascii().is_empty());
        let his = settings_in(&holds).filter(|_| is_there);
        if found == Found::InPlace {
            let last = if set_here.is_empty() { self.text.clone() } else { before.clone() };
            self.held = holds.clone();
            self.errands.iter_mut().for_each(|e| e.is_done = true);
            self.is_broken = his.is_none();
            if his.is_none() {
                self.text = last;
                return set_here; // those last read stay in force (12)
            }
        }
        let Some(his) = his else { return vec![] }; // half written as it went: what follows comes, too
        let mut lost = vec![];
        self.text = holds;
        for setting in set_here {
            let (before, now) = (setting.as_in(&was), setting.as_in(&his));
            match with(self.text.clone(), &setting).filter(|_| now == before) {
                Some(text) => self.text = text,
                None if now == setting => {}
                None => lost.push(setting),
            }
        }
        lost
    }

    /// What could not be written for so long that the user is told, once.
    fn is_late(&mut self, now: Duration) -> Option<String> {
        let mut owed = self.errands.iter_mut().filter(|e| !e.is_done && e.since + LONG <= now);
        owed.find_map(|e| e.why.take())
    }
}

impl<W: Writer> Authority<W> {
    pub(crate) fn set(&mut self, waiting: &Waiting, Set { setting }: &Set) {
        let file = &mut self.settings_file;
        if file.is_broken || self.has_no_settings {
            return self.refuse(waiting, Reason::SettingsBroken);
        }
        if setting.as_in(&self.settings) != *setting {
            let Some(text) = with(file.text.clone(), setting) else {
                return self.refuse(waiting, Reason::SettingsBroken);
            };
            file.text = text;
            let now = self.now();
            self.line.since.get_or_insert(now);
            self.settings_are_as_the_file_says();
        }
        self.accept_as_done(waiting);
    }

    /// Another program has changed the file, or it is there again, or gone.
    pub(crate) fn see_settings(&mut self, sighting: Sighting) {
        self.line.taken.push(Noted::of(&sighting));
        let now = self.now();
        self.line.since.get_or_insert(now);
        self.takes_in_settings(sighting.holds, sighting.found);
    }

    pub(crate) fn takes_in_settings(&mut self, holds: Held, found: Found) {
        if found == Found::InPlace && holds == self.settings_file.held && !self.has_no_settings {
            return;
        }
        let lost = self.settings_file.takes_in(holds, found);
        if self.has_no_settings && !self.settings_file.is_broken {
            self.has_no_settings = false;
            for page in self.senders.shown() {
                self.tell_stands(page);
            }
        }
        self.settings_are_as_the_file_says();
        self.tell_all(lost.into_iter().map(|setting| Told::NotSet { setting }).collect());
    }

    pub(crate) fn tell_late_settings(&mut self) {
        let now = self.now();
        if let Some(why) = self.settings_file.is_late(now) {
            self.tell_all(vec![Told::SettingsLate { why }]);
        }
    }

    pub(crate) fn next_late_settings(&self) -> Option<Duration> {
        self.settings_file.owed().filter(|e| e.why.is_some()).map(|e| e.since + LONG).min()
    }

    /// What concerns no page.
    pub(crate) fn tell_all(&mut self, told: Vec<Told>) {
        self.tell_all_of(told, None);
    }
    /// `step`: of what was done before; a notice offers its Undo.
    pub(crate) fn tell_all_of(&mut self, told: Vec<Told>, step: Option<Step>) {
        if !told.is_empty() {
            let edited = Edited { edit: Edit::default(), cursor: Cursor::Stays, told };
            self.accept(edited, self.pages.clone(), None, Who::Tine, step);
        }
    }

    /// They take effect at once, in every window.
    pub(crate) fn settings_are_as_the_file_says(&mut self) {
        let Some(settings) = self.settings_file.settings().filter(|s| *s != *self.settings) else { return };
        let is_named_the_same = settings.names_as(&self.settings);
        let is_hidden_the_same = settings.quiet == self.settings.quiet;
        self.settings = Arc::new(settings);
        let news = News::Settings(Settings::clone(&self.settings).into());
        self.out.news.extend(self.senders.iter().map(|(sender, _)| (sender, news.clone())));
        if !is_hidden_the_same {
            self.hides_all_anew(None);
        }
        if !is_named_the_same {
            self.names_all_anew();
        }
    }

    /// What the rows do not show is hidden, what they show again is not (P9), on this page or on all. No file changes by it. What
    /// was done before can't be taken back any more: it knows the lines as they stood then.
    pub(crate) fn hides_all_anew(&mut self, only: Option<PageId>) {
        let pages = self.pages.iter().filter(|page| only.is_none_or(|only| page.id == only));
        let pages: Vec<Arc<Page>> = pages.filter(|page| !self.unread.contains(&page.id)).cloned().collect();
        let mut changed = vec![];
        for old in pages {
            let edit = hiding_anew(&old, &self.settings.quiet, &mut self.stamps);
            if edit.0.is_empty() {
                continue;
            }
            let mut all = Pages::default();
            all.put(old.clone());
            let page = apply(&all, &edit).get(old.id).expect("just put").clone();
            let sheet = self.sheets.get_mut(&old.id);
            // it says in the log what it said
            if let Some(logged) = sheet.and_then(|s| s.logged.as_mut()).filter(|logged| Arc::ptr_eq(logged, &old)) {
                *logged = page.clone();
            }
            changed.push(page.id);
            self.pages.put(page);
        }
        if changed.is_empty() {
            return;
        }
        self.revision += 1;
        self.steps.forget_all();
        self.tell_steps_gone();
        let shown = self.senders.shown().into_iter().filter(|page| changed.contains(page)).collect::<Vec<_>>();
        shown.into_iter().for_each(|page| self.tell_whole(page));
    }

    /// Names, days and folders mean something else now.
    fn names_all_anew(&mut self) {
        let mut directory = Directory::new(&self.settings);
        for old in self.pages.iter().filter(|page| !self.is_slip(page.id)).cloned().collect::<Vec<Arc<Page>>>() {
            let path = self.sheets.get(&old.id).and_then(|s| s.path.as_ref());
            let name =
                path.map_or_else(|| self.name_without_file(&directory, &old), |p| directory.name_of_file(p.as_str()));
            let mut page = old;
            if path.is_none() && page.will_be != self.settings.preferred_kind {
                Arc::make_mut(&mut page).will_be = self.settings.preferred_kind;
            }
            if name != page.name {
                Arc::make_mut(&mut page).name = name;
            }
            directory.expect(&page);
            if !self.unread.contains(&page.id) {
                directory.read(&page, says(&page).unwrap_or_default());
            }
            self.pages.put(page);
        }
        self.directory = Arc::new(directory);
        self.revision += 1;
        let settings = self.settings.clone();
        let are_pages = self.no_pages.extract_if(.., |path| settings.is_page(path.as_str())).collect();
        self.hear_list(are_pages, &[]);
        self.senders.shown().into_iter().for_each(|page| self.tell_whole(page));
    }

    /// A day that has only been mentioned is called as days are now.
    fn name_without_file(&self, directory: &Directory, page: &Page) -> String {
        self.directory.day_of(page.id).map_or_else(|| page.name.clone(), |day| directory.name_of_day(day))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another program had the file open since before the first of many settings, and writes into it only now.
    #[test]
    fn what_was_set_here_stands_however_late_he_writes() {
        for is_overtaken in [false, true] {
            let held = |text: &str| Some(text.as_bytes().into());
            let mut file = SettingsFile::opened(held("{:favorites []}"), vec![], Duration::ZERO);
            let number = |count| Number { log: 1, count };
            for n in 0..30 {
                file.puts(&[Setting::Home(Some(format!("h{n}")))]).unwrap();
                let errand = file.hand_in().unwrap();
                file.is_owed(number(n), errand.from, Duration::ZERO);
                file.finished(number(n));
            }
            if is_overtaken {
                let same = file.held.clone();
                assert_eq!(file.takes_in(same, Found::InPlace), vec![]);
            }
            let lost = file.takes_in(held("{:favorites [\"y\"]}"), Found::SwappedOut(number(0)));
            let settings = file.settings().unwrap();
            assert_eq!((lost, settings.home.as_deref(), settings.favorites.len()), (vec![], Some("h29"), 1));
        }
    }
}
