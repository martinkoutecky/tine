//! Pages and their files: opening a graph, reading, what other programs do.
use crate::act::Deciding;
use crate::authority::{Authority, Message, Writer};
use crate::beside::{Earlier, FirstRead, Job, Stood, TakeIn, TakenIn, Work, breaks_tine, says, tried};
use crate::deletion::{Deletion, Return};
use crate::errands::Noted;
use crate::settings::{SettingsFile, is_settings_file};
use crate::sheet::{Owed, Rounds, Sheet, Taking};
use crate::slip::SLIP;
use crate::styles_file::is_styles;
use acts::{Cursor, Edited, News, Told, Who};
use foreign::Taken;
use page::{Answer, Card, Directory, Kind, Quiet, ReadOnly, Settings};
use rules::{Change, Edit, Fresh, Page, PageId, Pages, Place, Spot, apply};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use store::{Debt, Errand, FilePath, Found, Held, Number, Opened, Sighting, Unplaced, Why};

/// A file that could not be read is tried again after this.
const AGAIN: Duration = Duration::from_secs(5);
/// If a page is changed so often while a foreign version is taken in, that is done in the queue (T1).
const TRIES: u32 = 2;

impl<W: Writer> Authority<W> {
    pub(crate) fn open(&mut self, opened: Opened) {
        let (settings, is_owed) =
            (opened.files.iter().find(|f| is_settings_file(f)).cloned(), |d: &Debt| is_settings_file(&d.errand.path));
        let owed = opened.owed.iter().rfind(|d| is_owed(d)).map(|d| d.errand.to.clone());
        self.opened = Some(opened);
        match (owed, settings) {
            (Some(holds), _) => self.read_settings(Ok(holds)),
            (None, Some(settings)) => self.store.read(&[settings]),
            (None, None) => self.read_settings(Ok(None)),
        }
    }

    fn read_settings(&mut self, holds: Result<Held, Why>) {
        let Some(mut opened) = self.opened.take() else { return };
        let owed = opened.owed.extract_if(.., |d| is_settings_file(&d.errand.path)).collect();
        self.settings_file = match holds {
            Ok(holds) => SettingsFile::opened(holds, owed, self.now()),
            Err(_) => {
                let path = FilePath::new(crate::settings::FILE).expect("a usual name");
                self.watch.read_again.push((self.now() + AGAIN, path));
                SettingsFile::unknown()
            }
        };
        let settings = self.settings_file.settings();
        self.has_no_settings = settings.is_none() || self.settings_file.is_broken;
        self.begin(opened, settings.unwrap_or_default());
    }

    fn begin(&mut self, opened: Opened, settings: Settings) {
        self.directory = Arc::new(Directory::new(&settings));
        self.settings = Arc::new(settings);
        let settings = self.settings.clone();
        let is_page = |path: &FilePath| settings.is_page(path.as_str());

        let could_be_page = |path: &&FilePath| Kind::of(path.as_str()).is_some() && !is_page(path);
        self.no_pages = opened.files.iter().filter(could_be_page).cloned().collect();
        // how many errands of each act are owed
        let mut acts: HashMap<Number, usize> = HashMap::new();
        opened.owed.iter().for_each(|d| *acts.entry(d.act).or_default() += 1);
        let mut debts: Vec<(FilePath, Vec<Debt>)> = Vec::new();
        for debt in opened.owed.into_iter().filter(|d| is_page(&d.errand.path)) {
            match debts.iter_mut().find(|(path, _)| *path == debt.errand.path) {
                Some((_, all)) => all.push(debt),
                None => debts.push((debt.errand.path.clone(), vec![debt])),
            }
        }
        let mut to_read = Vec::new();
        for path in opened.files.into_iter().filter(is_page).filter(|p| debts.iter().all(|d| d.0 != *p)) {
            self.expect_page(&path);
            to_read.push(path);
        }
        // Deleted while Tine was not there to see it, or died before it believed it.
        for (path, text) in opened.gone.into_iter().filter(|(path, _)| is_page(path)) {
            let name = self.directory.name_of_file(path.as_str());
            let kept = self.file_to_keep(&path, name.clone(), &text);
            self.is_put_away_at_start(path, None, kept);
            self.gone.push(name);
        }
        let today = page_day(&settings, self);
        to_read.sort_by_key(|p| (Some(p.as_str()) != today.as_deref(), !is_in(&settings.journals_folder, p)));
        for version in opened.versions {
            let store::Version { path, holds, ours, number, age, .. } = version;
            let earlier = Earlier { holds, ours, age, number, is_owed: false };
            self.versions.entry(path).or_default().push(earlier);
        }
        // D5: from the first moment a page is what the log has decided
        for (path, debts) in debts {
            // the logs may have forgotten what the file held before (D11)
            let known = self.versions.entry(path.clone()).or_default();
            for Debt { number, errand, age, .. } in &debts {
                let age = *age;
                let to = known.iter().position(|v| v.number == Some(*number)).unwrap_or_else(|| {
                    let holds = errand.to.clone();
                    known.push(Earlier { holds, ours: true, age, number: Some(*number), is_owed: true });
                    known.len() - 1
                });
                known[to].is_owed = true;
                if known[..to].last().is_none_or(|v| v.holds != errand.from) {
                    let holds = errand.from.clone();
                    known.insert(to, Earlier { holds, ours: false, age, number: None, is_owed: false });
                }
            }
            let page = self.expect_page(&path);
            self.recovered.push(page);
            let now = self.now();
            let owed =
                debts.iter().map(|d| Owed { number: d.number, is_in_log: true, since: now, to: d.errand.to.clone() });
            let sheet = self.sheets.get_mut(&page).expect("just made");
            sheet.owed.extend(owed);
            sheet.why = debts.iter().rev().find_map(|d| d.why.as_ref()).map(|w| w.detail.clone());
            self.count(page);
            let last = debts.last().map(|d| (d.number, d.errand.clone()));
            if let Some((number, Errand { from, to: None, .. })) = last {
                let is_alone = debts.last().is_some_and(|d| d.act == number) && *acts.get(&number).unwrap_or(&0) == 1;
                self.was_deleted(page, number, from, is_alone);
            }
            self.has_come(page, debts.last().and_then(|d| d.errand.to.clone()));
        }
        self.store.read(&to_read);
    }

    /// Before the start; its file only has to follow (D5).
    fn was_deleted(&mut self, id: PageId, number: Number, held: Held, is_alone: bool) {
        let now = self.now();
        let sheet = self.sheets.get_mut(&id).expect("just made");
        sheet.past.is_deleted(now);
        sheet.past.numbered(number);
        let back = Return::ReadsTheFile;
        sheet.deletion = Some(Deletion { number: Some(number), held, back, is_alone });
        self.pages = apply(&self.pages, &Edit(vec![Change::File { page: id, file: None }]));
    }

    /// The page is what its file holds, as after a start.
    pub(crate) fn is_read_anew(&mut self, page: PageId, holds: Held) {
        self.sheets.get_mut(&page).into_iter().for_each(|s| s.is_read = false);
        self.unread.insert(page);
        self.has_come(page, holds);
    }

    /// A page of which only the file is known yet.
    fn expect_page(&mut self, path: &FilePath) -> PageId {
        let name = self.directory.name_of_file(path.as_str());
        let id = PageId(self.stamps.one());
        let page = Page::new(id, name, path.as_str(), self.stamps.block());
        Arc::make_mut(&mut self.directory).expect(&page);
        self.pages.put(Arc::new(page));
        self.sheets.insert(id, Sheet::new(Some(path.clone()), self.young));
        self.paths.insert(path.clone(), id);
        self.unread.insert(id);
        id
    }

    // --- the first reading

    pub(crate) fn hear_read(&mut self, path: &FilePath, holds: Result<Held, Why>) {
        if self.opened.is_some() {
            return self.read_settings(holds);
        }
        if is_settings_file(path) {
            return match holds {
                Ok(holds) => self.takes_in_settings(holds, Found::InPlace),
                Err(_) => self.watch.read_again.push((self.now() + AGAIN, path.clone())),
            };
        }
        let Some(page) = self.paths.get(path).copied() else { return };
        match holds {
            Ok(holds) => self.has_come(page, holds),
            Err(why) => {
                // the page stays as it is (D9); but for the names of others nobody waits for this one
                self.is_readable(page, Some(why.detail));
                if let (true, Some(bare)) = (self.unread.remove(&page), self.pages.get(page)) {
                    Arc::make_mut(&mut self.directory).read(bare, Card::default());
                }
                self.watch.read_again.push((self.now() + AGAIN, path.clone()));
                self.tell_whole(page);
            }
        }
    }

    /// `why`: the last try to read its file failed; `None`: it has come. Answers whether that is new.
    fn is_readable(&mut self, page: PageId, why: Option<String>) -> bool {
        let before = match why.clone() {
            Some(why) => self.not_read.insert(page, why),
            None => self.not_read.remove(&page),
        };
        let is_new = before != why;
        self.standings += u64::from(is_new);
        is_new
    }

    fn has_come(&mut self, page: PageId, holds: Held) {
        if self.sheets.get(&page).is_some_and(|s| s.is_read) {
            // it is known what it says; only that its file could not be read for a while is over
            if self.is_readable(page, None) {
                self.tell_whole(page);
            }
            return;
        }
        let (Some(bare), Some(sheet)) = (self.pages.get(page).cloned(), self.sheets.get_mut(&page)) else { return };
        let Some(holds) = holds else {
            sheet.is_read = true;
            let path = sheet.path.clone().filter(|_| sheet.deletion.is_none());
            let known = path.and_then(|path| Some((self.versions.remove(&path)?.pop()?.holds?, path)));
            if let Some((text, path)) = known {
                // it went just before it was read
                let kept = self.file_to_keep(&path, bare.name.clone(), &text);
                self.is_put_away_at_start(path, None, kept);
                self.untold.insert(page, vec![Told::DeletedElsewhere { page }]);
            }
            self.unread.remove(&page);
            self.is_readable(page, None);
            let card = says(&bare);
            Arc::make_mut(&mut self.directory).read(&bare, card.clone().unwrap_or_default());
            if card.is_none() {
                self.is_only_shown(page, breaks_tine());
            }
            self.tell_whole(page);
            return self.tells_what_came_before(page);
        };
        let past = sheet.path.as_ref().and_then(|p| self.versions.remove(p)).unwrap_or_default();
        if past.is_empty() {
            self.lost.nobody_knows(page, &holds);
        }
        let (stamps, typed) = (self.stamps.clone(), self.typed_before.clone());
        let (now, quiet) = (self.now(), self.settings.quiet.clone());
        self.out.work.push(Work(Job::Read { page: bare, holds, past, now, young: self.young, stamps, typed, quiet }));
    }

    pub(crate) fn first_read(&mut self, first: FirstRead) {
        let FirstRead { holds, row, in_file, page: read, card, look, read_only, past, kept, told, lost, went, quiet } =
            first;
        // the settings may have changed while it was read
        let is_hidden_so = quiet == self.settings.quiet;
        let (id, now, name) = (read.id, self.now(), self.name(read.id));
        let (Some(page), Some(sheet)) = (self.pages.get(id).cloned(), self.sheets.get_mut(&id)) else { return };
        if sheet.is_read {
            return;
        }
        sheet.is_read = true;
        sheet.look = Arc::new(look);
        sheet.is_put_away = read_only.is_some() && !kept.is_empty();
        sheet.read_only = read_only;
        sheet.held = Some(holds.clone());
        sheet.past = past;
        let path = sheet.path.clone();
        if sheet.past.is_empty() {
            sheet.unsaid = Some(holds.clone());
            sheet
                .past
                .add(Stood { row, ours: false, at: Ok(now), number: None, is_in_file: true, is_meant: false }, now);
        }
        if let Some(path) = path {
            let kept: Vec<_> = kept.into_iter().map(|t| self.to_be_kept(name.clone(), t, read.kind())).collect();
            self.is_put_away_at_start(path, Some(holds.clone()), kept);
        }
        self.unread.remove(&id);
        self.is_readable(id, None);
        let is_bare = page.row().len() == 1 && page.head().stretches().is_empty();
        let typed = (!is_bare).then(|| page.clone());
        let both = || (!is_bare).then(|| below(&page, &read, &self.pages, &self.settings.quiet));
        let (whole, card) = match tried(both) {
            Some(Some(whole)) => (whole.clone(), says(&whole)),
            Some(None) => (read, Some(card)),
            None => (page, None),
        };
        let is_broken = card.is_none();
        Arc::make_mut(&mut self.directory).read(&whole, card.unwrap_or_default());
        self.revision += 1;
        self.pages.put(whole.clone());
        let typed = typed.and_then(|page| self.page_to_keep(&page));
        let sheet = self.sheets.get_mut(&id).expect("just found");
        sheet.changed = (!Arc::ptr_eq(&whole, &in_file)).then_some(now);
        sheet.logged = Some(in_file);
        if sheet.read_only.is_some() {
            sheet.kept.extend(typed); // no file will hold it
        }
        self.count(id);
        if is_broken {
            self.is_only_shown(id, breaks_tine());
        }
        if !is_hidden_so {
            self.hides_all_anew(Some(id));
        }
        self.tell_whole(id);
        if !lost.is_empty() || !went.is_empty() {
            self.stood_at_the_start(id, &holds);
        }
        self.words_went(id, &holds, lost, went);
        if !told.is_empty() {
            self.untold.insert(id, told);
            self.tells_what_came_before(id);
        }
    }

    // --- other programs

    pub(crate) fn hear_list(&mut self, came: Vec<FilePath>, went: &[FilePath]) {
        for path in went {
            self.no_pages.remove(path);
            if is_settings_file(path) {
                self.takes_in_settings(None, Found::InPlace);
            }
            // of a page the answer to `read` tells, which has been asked for and may say that it is there again
        }
        let mut to_read = Vec::new();
        for path in came {
            if is_settings_file(&path) {
                to_read.push(path);
                continue;
            }
            if !self.settings.is_page(path.as_str()) {
                if Kind::of(path.as_str()).is_some() {
                    self.no_pages.insert(path);
                }
                continue;
            }
            if !self.paths.contains_key(&path) {
                let name = self.directory.name_of_file(path.as_str());
                let without_file = |id: &PageId| self.sheets.get(id).is_some_and(|s| s.path.is_none());
                match self.page_called(&name) {
                    Some(page) if without_file(&page) => self.gets_file(page, &path),
                    _ => drop(self.expect_page(&path)),
                }
            }
            to_read.push(path);
        }
        self.store.read(&to_read);
    }

    /// The page of a name that somebody has only mentioned has a file now.
    fn gets_file(&mut self, page: PageId, path: &FilePath) {
        let Some(bare) = self.pages.get(page) else { return };
        let mut page_with_file = Page::clone(bare);
        page_with_file.file = Some(path.as_str().to_owned());
        Arc::make_mut(&mut self.directory).expect(&page_with_file);
        self.pages.put(Arc::new(page_with_file));
        self.sheets.insert(page, Sheet::new(Some(path.clone()), self.young));
        self.paths.insert(path.clone(), page);
        self.unread.insert(page);
    }

    /// A foreign version was found (D3).
    pub(crate) fn see(&mut self, sighting: Sighting) {
        if is_settings_file(&sighting.path) {
            return self.see_settings(sighting);
        }
        self.is_settled(&sighting.path);
        let page = self.paths.get(&sighting.path).copied();
        match page.and_then(|p| Some((p, self.sheets.get_mut(&p)?))) {
            Some((page, sheet)) => {
                sheet.taking.push_back(Taking { sighting, is_worked_on: false, again: 0 });
                self.to_take_in.insert(page);
            }
            None => {
                if is_styles(&sighting.path) {
                    self.styles_are_others(&sighting.holds);
                }
                self.line.taken.push(Noted::of(&sighting)); // no page: it is only noted that it was seen
                self.line.since.get_or_insert(self.time.since_start);
            }
        }
    }

    /// Texts that the log knows and the file does not hold any more, though Tine had not seen it change.
    fn is_put_away_at_start(&mut self, path: FilePath, holds: Held, texts: impl IntoIterator<Item = Unplaced>) {
        let before = self.line.kept.len();
        self.line.kept.extend(texts);
        if self.line.kept.len() > before {
            self.line.seen.push((path, holds));
            self.line.since.get_or_insert(self.time.since_start);
        }
    }

    /// Foreign versions are taken in one after the other, beside (T1).
    pub(crate) fn take_in_next(&mut self) {
        if matches!(self.deciding, Some(Deciding::Writes(_))) {
            return; // the texts that are being written are of the pages as they stand
        }
        let is_next = |p: &PageId| {
            !self.is_striking(*p)
                && self.sheets.get(p).is_some_and(|s| s.is_read && s.taking.front().is_some_and(|t| !t.is_worked_on))
        };
        let pages: Vec<PageId> = self.to_take_in.iter().copied().filter(is_next).collect();
        for page in pages {
            self.to_take_in.remove(&page);
            let bare = self.pages.get(page).expect("each sheet has its page").clone();
            let now = self.now();
            let sheet = self.sheets.get_mut(&page).expect("just found");
            let first = sheet.taking.front_mut().expect("just seen");
            if first.sighting.holds.is_none() {
                let sighting = first.sighting.clone();
                if bare.file.is_none() || sheet.past.is_deletion_carried_out() {
                    // it was deleted here
                    sheet.taking.pop_front();
                    sheet.takes(&sighting);
                    sheet.changed.get_or_insert(now);
                    if sighting.found == Found::InPlace {
                        sheet.held = None;
                        sheet.is_overtaken();
                    }
                    self.to_take_in.insert(page);
                    self.count(page);
                    continue;
                }
                self.is_deleted_elsewhere(&bare, sighting);
                continue;
            }
            first.is_worked_on = true;
            let is_again = first.again < TRIES;
            let stamps = self.stamps.clone();
            let comes_to_rest = sheet.rounds.are_enough() && first.sighting.found == Found::InPlace;
            let sighting = first.sighting.clone();
            let (look, past) = (sheet.look.clone(), sheet.past.clone());
            let is_in_what_goes = match sighting.found {
                Found::InPlace => sheet.has_to_go(&bare),
                Found::SwappedOut(number) => past.is_deletion(number),
            };
            let quiet = self.settings.quiet.clone();
            let work = TakeIn { page: bare, sighting, look, past, is_in_what_goes, now, stamps, comes_to_rest, quiet };
            if is_again {
                self.out.work.push(Work(Job::TakeIn(Box::new(work))));
            } else {
                self.hear(Message::Done(Work(Job::TakeIn(Box::new(work))).run()));
            }
        }
    }

    /// The page that this version is to be taken in on: another one has the file by now if the page was renamed meanwhile.
    pub(crate) fn waits_for(&self, sighting: &Sighting) -> Option<PageId> {
        let page = *self.paths.get(&sighting.path)?;
        let first = self.sheets.get(&page)?.taking.front()?;
        (first.is_worked_on && first.sighting.id == sighting.id).then_some(page)
    }

    pub(crate) fn hear_taken_in(&mut self, done: TakenIn) {
        let Some(id) = self.waits_for(&done.sighting) else { return };
        let now = self.now();
        let is_same =
            self.pages.get(id).is_some_and(|p| Arc::ptr_eq(p, &done.page)) && done.quiet == self.settings.quiet;
        let sheet = self.sheets.get_mut(&id).expect("just found");
        self.to_take_in.insert(id); // this one again, or the next
        if !is_same {
            let first = sheet.taking.front_mut().expect("just found");
            (first.is_worked_on, first.again) = (false, first.again + 1);
            return;
        }
        let TakenIn { mut taken, look, read_only, left, is_meant, comes_to_rest, loses, lost, went, .. } = done;
        let sighting = sheet.taking.pop_front().expect("it was worked on").sighting;
        let (mut whole, mut is_page_lost) = (None, false);
        let is_in_place = sighting.found == Found::InPlace;
        if !is_in_place && read_only.is_some() {
            // The page has no place for what cannot be written back: his bytes are kept as they came.
            let told = vec![Told::Kept { page: id }];
            taken = Taken { edit: Edit::default(), base: vec![], kept: vec![], old: vec![], told };
            whole = sighting.holds.clone();
        } else if is_in_place && read_only.is_some() && loses && !sheet.is_put_away {
            // The page is not written any more, so what his file lacks stands in none: put away whole (T14).
            taken.kept.clear();
            taken.told.push(Told::Kept { page: id });
            is_page_lost = true;
            sheet.is_put_away = true;
        }
        if is_in_place {
            sheet.is_put_away &= read_only.is_some();
        }
        if sighting.found == Found::InPlace {
            sheet.goes_first = sheet.has_to_go(&done.page);
            sheet.look = Arc::new(look);
            sheet.held = sighting.holds.clone();
            sheet.has_last_words = false;
            sheet.is_overtaken();
        }
        let stood = sheet.read_only.clone();
        if is_in_place {
            sheet.read_only = read_only.clone();
        }
        let opened_again = sheet.read_only != stood;
        sheet.takes(&sighting);
        if comes_to_rest {
            sheet.past.rests();
            sheet.rounds = Rounds::default();
        } else {
            sheet.rounds.taken_in();
        }
        if is_in_place || read_only.is_none() {
            sheet.past.taken_in(&sighting, taken.base, left, is_meant, now);
        }
        sheet.deletion.take_if(|_| sighting.found == Found::InPlace); // it has a file again
        sheet.changed.get_or_insert(now);
        let name = self.name(id);
        let kind = Kind::of(sighting.path.as_str()).unwrap_or(Kind::Markdown);
        let is_whole = is_page_lost || whole.is_some();
        let kept = taken.kept.into_iter().chain(taken.old).map(|text| text.into_bytes().into()).chain(whole);
        let kept = kept.map(|text| self.to_be_kept(name.clone(), text, kind));
        let kept: Vec<_> = kept.chain(is_page_lost.then(|| self.page_to_keep(&done.page)).flatten()).collect();
        if let (false, Some(holds), true) = (is_whole, &sighting.holds, is_in_place) {
            self.words_went(id, holds, lost, went);
        } else if !is_whole {
            self.lost.from(id, lost);
        }
        self.sheets.get_mut(&id).expect("just found").kept.extend(kept);
        let mut edited = Edited { edit: taken.edit, cursor: Cursor::Stays, told: taken.told };
        let mut after = apply(&self.pages, &edited.edit);
        if is_in_place {
            edited.edit.0.extend(self.is_a_page_again(&mut after, id).0);
        }
        edited.edit.0.extend(self.give_files(&mut after, &[id]).0);
        let before = self.pages.clone();
        self.accept(edited, after, None, Who::Program, None);
        self.heads_are_said(&before, &Cursor::Stays, None);
        self.come_back(&[id]);
        self.count(id);
        if opened_again {
            self.tell_stands(id);
        }
    }

    /// Another program deleted the file: what the page said goes to the kept texts, and it is a page without a file, which
    /// whoever writes there begins anew (T14).
    fn is_deleted_elsewhere(&mut self, page: &Page, sighting: Sighting) {
        let (id, now) = (page.id, self.now());
        let is_put_away = self.sheets.get(&id).is_some_and(|s| s.is_put_away);
        let text = if is_put_away { None } else { self.page_to_keep(page) };
        let sheet = self.sheets.get_mut(&id).expect("it was just seen there");
        let told = text.iter().map(|_| Told::DeletedElsewhere { page: id }).collect();
        sheet.kept.extend(text.clone());
        sheet.taking.pop_front();
        sheet.takes(&sighting);
        sheet.held = None;
        sheet.is_overtaken();
        sheet.rounds = Rounds::default();
        sheet.past.is_deleted_elsewhere(now);
        (sheet.is_put_away, sheet.has_last_words, sheet.goes_first) = (false, false, false);
        sheet.changed.get_or_insert(now);
        let opened_again = sheet.read_only.take().is_some();
        self.to_take_in.insert(id);
        let edit = Edit(acts::all_goes(page));
        let after = apply(&self.pages, &edit);
        self.accept(Edited { edit, cursor: Cursor::Stays, told }, after, None, Who::Program, None);
        text.into_iter().for_each(|text| self.is_kept_whole(text, page));
        self.count(id);
        if opened_again {
            self.tell_stands(id);
        }
    }

    /// T14: the page stays as it is, without a cursor; what was still to go into the file goes to the kept texts.
    pub(crate) fn is_only_shown(&mut self, id: PageId, why: ReadOnly) {
        self.is_shown_and_kept(id, why, false);
    }

    /// `is_lost`: also if its file held it all, for however long.
    fn is_shown_and_kept(&mut self, id: PageId, why: ReadOnly, is_lost: bool) {
        let now = self.now();
        let is_to_be_kept = is_lost || self.sheets.get(&id).is_some_and(Sheet::owes);
        let text = self.pages.get(id).filter(|_| is_to_be_kept).and_then(|page| self.page_to_keep(page));
        let Some(sheet) = self.sheets.get_mut(&id) else { return };
        sheet.is_put_away |= is_to_be_kept;
        sheet.kept.extend(text);
        (sheet.read_only, sheet.has_last_words) = (Some(why), false);
        sheet.changed = Some(now);
        self.count(id);
        self.tell_stands(id);
    }

    /// What another program left there stays in the file, and the page as it is (T14).
    pub(crate) fn is_not_taken_in(&mut self, id: PageId, sighting: &Sighting, why: ReadOnly) {
        let is_put_away = self.sheets.get(&id).is_some_and(|s| s.is_put_away);
        let is_lost = sighting.found == Found::InPlace && !is_put_away;
        self.is_shown_and_kept(id, why, is_lost);
        let kind = Kind::of(sighting.path.as_str()).unwrap_or(Kind::Markdown);
        let his = sighting.holds.clone().filter(|_| sighting.found != Found::InPlace);
        let his = his.map(|text| self.to_be_kept(self.name(id), text, kind));
        let Some(sheet) = self.sheets.get_mut(&id) else { return };
        self.to_take_in.insert(id);
        sheet.taking.pop_front();
        sheet.takes(sighting);
        sheet.is_overtaken();
        if sighting.found == Found::InPlace {
            sheet.held = sighting.holds.clone();
        }
        sheet.kept.extend(his);
        self.count(id);
    }

    pub(crate) fn tell_stands(&mut self, page: PageId) {
        self.standings += 1;
        let read_only = self.read_only(page);
        for sender in self.listeners(page) {
            self.out.news.push((sender, News::Stands { page, read_only: read_only.clone() }));
        }
    }

    pub(crate) fn read_only(&self, page: PageId) -> Option<ReadOnly> {
        if self.has_no_settings {
            return Some(ReadOnly::NoSettings);
        }
        let sheet = self.sheets.get(&page)?;
        if let Some(why) = self.not_read.get(&page).filter(|_| !sheet.is_read) {
            return Some(ReadOnly::CannotRead(why.clone()));
        }
        sheet.read_only.clone().or_else(|| self.has_no_home(self.pages.get(page)?))
    }

    pub(crate) fn name(&self, page: PageId) -> String {
        if self.is_slip(page) {
            return SLIP.to_owned();
        }
        self.directory.name_of(page).unwrap_or_default().to_owned()
    }

    /// More is to come into its file, and can be saved together with what is owed there: a deletion cannot.
    pub(crate) fn goes_on(&self, page: PageId) -> bool {
        let has_file = self.pages.get(page).is_some_and(|p| p.file.is_some());
        has_file && self.sheets.get(&page).is_some_and(Sheet::goes_on)
    }

    /// Whether the page is among those that owe their file something.
    pub(crate) fn count(&mut self, page: PageId) {
        let sheet = self.sheets.get(&page);
        if let Some(path) = sheet.filter(|s| !s.owed.is_empty()).and_then(|s| s.path.as_ref()) {
            self.store.goes_on(&[path], self.goes_on(page));
        }
        if sheet.is_some_and(Sheet::owes) {
            self.owing.insert(page);
        } else {
            self.owing.remove(&page);
        }
    }
}

fn is_in(folder: &str, path: &FilePath) -> bool {
    path.as_str().strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The file of today's page: it is read first.
fn page_day<W: Writer>(_: &Settings, authority: &Authority<W>) -> Option<String> {
    let today = authority.directory.name_of_day(authority.time.moment.day);
    match authority.directory.page_named(&today) {
        Answer::Is(Some(page)) => authority.pages.get(page)?.file.clone(),
        _ => None,
    }
}

/// What was typed before the file was read stands above what the file holds (R5).
fn below(typed: &Page, in_file: &Page, pages: &Pages, quiet: &Quiet) -> Arc<Page> {
    let first = |b: &rules::Block| b.stretches().first().map_or(b.id.0, |s| s.run.first);
    let fresh = |b: &Arc<rules::Block>| Fresh { id: b.id, depth: b.depth, text: b.text().to_owned(), first: first(b) };
    let row = page::in_file(in_file);
    let head = &row[0];
    let last = typed.blocks().rfind(|b| b.depth == 0).map(|b| b.id);
    let spot = Spot { page: typed.id, block: typed.head().id, behind: None };
    let edit = Edit(vec![
        Change::Type { spot, first: first(head), text: head.text().to_owned() },
        Change::Put {
            place: Place { page: typed.id, under: None, after: last },
            blocks: row[1..].iter().map(fresh).collect(),
        },
    ]);
    let pages = apply(pages, &edit);
    let now = pages.get(typed.id).expect("it was there");
    apply(&pages, &page::closing_all(now, quiet)).get(typed.id).expect("it was there").clone()
}
