//! Old texts come back onto their pages (chapter 12): of one page, or all that a backup holds. What stands now is backed up
//! first, then the old texts are read and compared beside, and then it is an act over many files like any other (T4): it is
//! in the log whole or not at all, and one Undo takes it back. Files that are no pages go before it, each into the trash.
use crate::authority::{Authority, Writer};
use crate::beside::{Bring, Brought, Compare, Job, Work, bring, is_the_same};
use crate::kept::Handed;
use crate::lost::standing;
use crate::prepare::{Backup, Ready, Waiting};
use crate::renaming::Tried;
use crate::settings::{is_settings_file, settings_in};
use acts::{
    BackupId, Edited, News, OldText, OldTextSeen, Outcome, Reason, Restore, Sender, Shelf, Told, WaitsFor,
    WouldRestore, all_goes,
};
use page::{Answer, Look, name_key};
use rules::{Edit, Page, PageId, apply};
use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use store::{
    BackedUp, FilePath, Hindrance, InBackup, OldVersion, Reading, Replaced, Shelved, Ticket, Unplaced, VersionId, Why,
};

/// How far a wish for old texts has come.
#[derive(Default)]
pub(crate) enum Old {
    #[default]
    NotYet,
    Reading(Ticket),
    Read(Box<Texts>),
    Failed(Why),
}

/// What was read, and what is known of it.
pub(crate) struct Texts {
    files: Vec<(FilePath, Arc<[u8]>)>,
    missing: Vec<String>,
    /// Pages that were begun for files which have none, by their paths.
    begun: HashMap<FilePath, PageId>,
    /// By the path; each good for the page it was made from.
    brought: HashMap<FilePath, Brought>,
    compared: Compared,
    others: Others,
}

#[derive(PartialEq)]
enum Compared {
    NotYet,
    UnderWay,
    Done,
}

/// The files that are no pages.
enum Others {
    NotYet,
    Going(Ticket),
    Gone(Replaced),
}

/// The texts of a page, from all that keeps some.
struct Asked {
    sender: Sender,
    page: PageId,
    /// Those that have not answered.
    waits: Vec<Ticket>,
    texts: Vec<OldTextSeen>,
    failed: Option<String>,
}

/// Who has asked for what, and by which ticket the store answers.
#[derive(Default)]
pub(crate) struct OldTexts {
    pub(crate) shelves: Vec<(Ticket, Sender)>,
    of_pages: Vec<Asked>,
    /// To be read, for whoever wants to look at it.
    shown: Vec<(Ticket, Sender, PageId, OldText)>,
    open: Vec<Open>,
    /// Read out of the history: of which file.
    versions: Vec<(Ticket, FilePath)>,
    /// What restoring them would do, for whoever thinks of it.
    weighed: Vec<(Ticket, Sender, BackupId)>,
    /// Not begun yet, as something is still on its way into the files.
    to_empty: Vec<(Sender, Option<PageId>)>,
    emptied: Vec<(Ticket, Sender, Option<PageId>)>,
}

/// An old text beside the page, for as long as somebody looks at it.
struct Open {
    sender: Sender,
    page: PageId,
    from: OldText,
    then: Arc<str>,
    /// What stood on the page when it was last told.
    now: Option<Arc<str>>,
    /// The page that is compared, or was.
    of: Option<Arc<Page>>,
    /// The comparison that was begun last.
    asked: u64,
}

/// What the old texts mean for the pages as they are.
#[derive(Default)]
struct Plan {
    /// This page gets that text, the page as it was before, but for its file.
    comes: Vec<(Arc<Page>, FilePath, Arc<[u8]>)>,
    /// Made since then.
    goes: Vec<Arc<Page>>,
    settings: Option<Arc<[u8]>>,
    others: Vec<(FilePath, Arc<[u8]>)>,
    left_out: Vec<String>,
}

/// What such an act changes besides pages.
#[derive(Default)]
pub(crate) struct Besides {
    pub(crate) looks: Vec<(PageId, Look)>,
    pub(crate) settings: Option<Arc<[u8]>>,
    /// Written on these pages since the backup was made: it is in no file yet.
    pub(crate) since: Vec<(PageId, Unplaced)>,
}

impl Old {
    /// The files besides pages that hold something else by now.
    pub(crate) fn replaced(&self) -> &[store::Errand] {
        match self {
            Old::Read(texts) => match &texts.others {
                Others::Gone(replaced) => &replaced.changes,
                Others::NotYet | Others::Going(_) => &[],
            },
            Old::NotYet | Old::Reading(_) | Old::Failed(_) => &[],
        }
    }

    /// As far as anybody knows.
    pub(crate) fn has_changed_files(&self) -> bool {
        match self {
            Old::Read(texts) => match &texts.others {
                Others::NotYet => false,
                Others::Going(_) => true,
                Others::Gone(replaced) => !replaced.changes.is_empty(),
            },
            Old::NotYet | Old::Reading(_) | Old::Failed(_) => false,
        }
    }
}

impl<W: Writer> Authority<W> {
    // --- before it can be done

    /// `None`: it waits for something now.
    pub(crate) fn has_old_texts(&mut self, mut waiting: Waiting, wish: &Restore) -> Option<Waiting> {
        if matches!(waiting.backup, Backup::NotNeeded) {
            waiting.is_over_files = true;
            if let Restore::All(_) = wish {
                // what another program has written just now counts, also where nobody has noticed it yet
                self.store.look_everywhere(&[]);
                let can_change = |id: &PageId| self.read_only(*id).is_none() && !self.not_read.contains_key(id);
                waiting.finds =
                    self.pages.iter().filter(|p| p.file.is_some()).map(|p| p.id).filter(can_change).collect();
            }
            waiting.backup = Backup::Saving { since: self.now() };
            self.puts_back(waiting);
            return None;
        }
        match std::mem::take(&mut waiting.old) {
            Old::NotYet => {
                let ticket = match wish {
                    Restore::All(id) => Some(self.store.read_backup(id.of.as_deref(), &id.name, None)),
                    Restore::Page { page, from } => self.reads(*page, from),
                };
                let Some(ticket) = ticket else {
                    self.refuse(&waiting, Reason::NoOldText);
                    return None;
                };
                waiting.old = Old::Reading(ticket);
            }
            Old::Failed(why) => {
                self.refuse(&waiting, Reason::CannotReadBackup(why.detail));
                return None;
            }
            Old::Read(mut texts) if texts.compared == Compared::NotYet => {
                let plan = self.plan(wish, &waiting, &mut texts);
                let stamps = self.stamps.clone();
                let pages = plan.comes.into_iter().map(|(page, path, holds)| Bring { page, path, holds }).collect();
                texts.compared = Compared::UnderWay;
                self.out.work.push(Work(Job::Bring {
                    asked: waiting.asked,
                    pages,
                    stamps,
                    quiet: self.settings.quiet.clone(),
                }));
                waiting.old = Old::Read(texts);
            }
            old => {
                waiting.old = old;
                return Some(waiting);
            }
        }
        self.puts_back(waiting);
        None
    }

    /// Whether what it waits for has come.
    pub(crate) fn old_texts_are_ready(&self, waiting: &Waiting) -> Ready {
        let is_there = match &waiting.old {
            Old::NotYet | Old::Failed(_) => true,
            Old::Reading(_) => false,
            Old::Read(texts) => texts.compared != Compared::UnderWay && !matches!(texts.others, Others::Going(_)),
        };
        if is_there { Ready::Yes } else { Ready::No { until: None, on: Some(WaitsFor::Backup) } }
    }

    pub(crate) fn hear_backup_read(&mut self, ticket: Ticket, read: Result<BackedUp, Why>) {
        if let Some(i) = self.old_texts.shown.iter().position(|(t, ..)| *t == ticket) {
            let (_, sender, page, from) = self.old_texts.shown.remove(i);
            let then = match read {
                Ok(read) => read.files.first().map(|f| String::from_utf8_lossy(&f.1).into_owned()),
                Err(why) => return self.out.news.push((sender, News::OldText { page, from, beside: Err(why.detail) })),
            };
            let then = then.unwrap_or_default().into();
            let mut open = Open { sender, page, from, then, now: None, of: None, asked: 0 };
            self.compares(&mut open);
            self.old_texts.open.push(open);
            return;
        }
        if let Some(i) = self.old_texts.weighed.iter().position(|(t, ..)| *t == ticket) {
            let (_, sender, backup) = self.old_texts.weighed.remove(i);
            let would = read.map(|read| self.weigh(&read)).map_err(|why| why.detail);
            return self.out.news.push((sender, News::WouldRestore { backup, would }));
        }
        let is_it = |w: &&mut Waiting| matches!(w.old, Old::Reading(t) if t == ticket);
        let Some(waiting) = self.waiting.iter_mut().find(is_it) else { return };
        waiting.old = match read {
            Ok(BackedUp { files, missing }) => Old::Read(Box::new(Texts {
                files,
                missing,
                begun: HashMap::new(),
                brought: HashMap::new(),
                compared: Compared::NotYet,
                others: Others::NotYet,
            })),
            Err(why) => Old::Failed(why),
        };
    }

    pub(crate) fn hear_brought(&mut self, asked: u64, brought: Vec<(FilePath, Brought)>) {
        let waiting = self.waiting.iter_mut().find(|w| w.asked == asked);
        if let Some(Old::Read(texts)) = waiting.map(|w| &mut w.old) {
            texts.brought.extend(brought);
            texts.compared = Compared::Done;
        }
    }

    pub(crate) fn hear_replaced(&mut self, ticket: Ticket, replaced: Replaced) {
        for waiting in &mut self.waiting {
            if let Old::Read(texts) = &mut waiting.old
                && matches!(texts.others, Others::Going(t) if t == ticket)
            {
                texts.others = Others::Gone(replaced);
                return;
            }
        }
    }

    // --- what it means

    /// The file a page has, had, or would have.
    pub(crate) fn path_of_page(&self, page: PageId) -> Option<FilePath> {
        let had = self.sheets.get(&page).and_then(|s| s.path.clone());
        had.or_else(|| match self.directory.file_for(&self.name(page)) {
            page::FileFor::Free(path) => FilePath::new(&path),
            page::FileFor::Taken(_) | page::FileFor::LeftOut => None,
        })
    }

    fn plan(&mut self, wish: &Restore, waiting: &Waiting, texts: &mut Texts) -> Plan {
        let mut plan = Plan::default();
        if let Restore::Page { page, .. } = wish {
            // the text of whatever file he has looked at, into the one that the page has
            let to = self.path_of_page(*page).filter(|to| {
                texts.files.iter().all(|(from, _)| page::Kind::of(from.as_str()) == page::Kind::of(to.as_str()))
            });
            let page = self.pages.get(*page).cloned().zip(to);
            plan.comes =
                page.into_iter().zip(&texts.files).map(|((page, to), (_, text))| (page, to, text.clone())).collect();
            return plan;
        }
        let paths: BTreeSet<&FilePath> = texts.files.iter().map(|f| &f.0).collect();
        let mut kept = BTreeSet::new();
        for (path, text) in &texts.files {
            if is_settings_file(path) {
                // what was set since the backup was made would be nowhere
                let is_safe =
                    waiting.settings_backed_up.is_some() && waiting.settings_backed_up == self.settings_file.saved();
                match settings_in(&Some(text.clone())) {
                    Some(_) if self.settings_file.says(text) => {}
                    Some(_) if is_safe => plan.settings = Some(text.clone()),
                    _ => plan.left_out.push(path.to_string()),
                }
                continue;
            }
            if !self.settings.is_page(path.as_str()) {
                // older backups had notes among the attachments
                match store::is_a_note(path.as_str()) {
                    true => plan.others.push((path.clone(), text.clone())),
                    false => plan.left_out.push(path.to_string()),
                }
                continue;
            }
            let Some((page, path)) = self.page_for(path, &paths, &kept, &mut texts.begun) else {
                plan.left_out.push(path.to_string());
                continue;
            };
            kept.insert(page);
            let Some(sheet) = self.sheets.get(&page) else { continue };
            let has_it = self.pages.get(page).is_some_and(|p| p.file.is_some());
            if has_it && !sheet.owes() && sheet.held.as_ref() == Some(text) {
                continue;
            }
            if self.read_only(page).is_some() {
                plan.left_out.push(path.to_string());
                continue;
            }
            plan.comes.extend(self.pages.get(page).map(|page| (page.clone(), path, text.clone())));
        }
        for (page, path, can_go) in self.not_among(&kept, &texts.missing) {
            if can_go { plan.goes.push(page.clone()) } else { plan.left_out.push(path.to_string()) }
        }
        plan
    }

    /// Pages with a file that a backup doesn't have, and whether they can go for that.
    fn not_among(
        &self,
        kept: &BTreeSet<PageId>,
        missing: &[String],
    ) -> impl Iterator<Item = (&Arc<Page>, &FilePath, bool)> {
        let others = self.pages.iter().filter(|p| p.file.is_some() && !kept.contains(&p.id));
        others.filter_map(|page| {
            let stays = self.path_among(page.id, missing).is_some()
                || self.read_only(page.id).is_some()
                || self.not_read.contains_key(&page.id);
            Some((page, self.sheets.get(&page.id)?.path.as_ref()?, !stays))
        })
    }

    pub(crate) fn wants_to_weigh(&mut self, sender: Sender, backup: BackupId) {
        let ticket = self.store.read_backup(backup.of.as_deref(), &backup.name, None);
        self.old_texts.weighed.push((ticket, sender, backup));
    }

    /// Said before the user is asked, as with a backup of another graph nearly all pages would go.
    fn weigh(&self, backup: &BackedUp) -> WouldRestore {
        let paths: BTreeSet<&FilePath> = backup.files.iter().map(|f| &f.0).collect();
        let (mut would, mut kept) = (WouldRestore::default(), BTreeSet::new());
        for (path, text) in backup.files.iter().filter(|(path, _)| self.is_a_page(path)) {
            let Some((page, _)) = self.page_there(path, &paths, &kept) else { continue };
            kept.extend(page);
            let page = page.and_then(|page| self.pages.get(page)).filter(|p| p.file.is_some());
            let Some((page, sheet)) = page.and_then(|page| Some((page, self.sheets.get(&page.id)?))) else {
                would.come_back += 1;
                continue;
            };
            let now = sheet.owes().then(|| self.text_of(page.id)).flatten();
            let is_same = now.map_or(sheet.held.as_ref() == Some(text), |now| now.as_bytes() == &text[..]);
            would.change += usize::from(!is_same && self.read_only(page.id).is_none());
        }
        would.go = self.not_among(&kept, &backup.missing).filter(|(.., can_go)| *can_go).count();
        would
    }

    fn is_a_page(&self, path: &FilePath) -> bool {
        !is_settings_file(path) && self.settings.is_page(path.as_str())
    }

    /// The page this file is of, and where its text goes: a page that has its name now, in a file which was not there
    /// then, is the same page, but only of one such file. `None`: to the user both files have one path.
    fn page_for(
        &mut self,
        path: &FilePath,
        then: &BTreeSet<&FilePath>,
        kept: &BTreeSet<PageId>,
        begun: &mut HashMap<FilePath, PageId>,
    ) -> Option<(PageId, FilePath)> {
        let (page, to) = self.page_there(path, then, kept)?;
        let has_no_file = |page: &PageId| self.pages.get(*page).is_some_and(|p| p.file.is_none());
        let page = page.or_else(|| begun.get(path).copied().filter(has_no_file)).unwrap_or_else(|| {
            let page = self.page_without_file(&self.directory.name_of_file(path.as_str()));
            // the file it gets isn't the one that a page of this name would have
            self.sheets.get_mut(&page).into_iter().for_each(|sheet| sheet.read_only = None);
            begun.insert(path.clone(), page);
            page
        });
        Some((page, to))
    }

    /// The same, but if there is no page for it, none is begun. `kept`: these are of other files.
    fn page_there(
        &self,
        path: &FilePath,
        then: &BTreeSet<&FilePath>,
        kept: &BTreeSet<PageId>,
    ) -> Option<(Option<PageId>, FilePath)> {
        if let Some(page) = self.paths.get(path) {
            return Some((Some(*page), path.clone()));
        }
        let name = self.directory.name_of_file(path.as_str());
        let Answer::Is(Some(page)) = self.directory.page_named(&name) else {
            return Some((None, path.clone()));
        };
        let has = self.sheets.get(&page).and_then(|s| s.path.clone());
        let has_file = self.pages.get(page).is_some_and(|p| p.file.is_some());
        // on some drives one file, and to the user the same path (M6)
        let is_one = has.as_ref().is_some_and(|has| name_key(has.as_str()) == name_key(path.as_str()));
        match has {
            Some(has) if then.contains(&has) => (!is_one).then(|| (None, path.clone())),
            _ if kept.contains(&page) => Some((None, path.clone())),
            Some(has) if has_file && is_one => Some((Some(page), has)),
            _ => Some((Some(page), path.clone())),
        }
    }

    // --- doing it

    pub(crate) fn restore(&mut self, wish: &Restore, waiting: &mut Waiting) -> (Outcome, Besides) {
        let nothing = Besides::default();
        let Old::Read(mut texts) = std::mem::take(&mut waiting.old) else { return (Outcome::NotHere, nothing) };
        let plan = self.plan(wish, waiting, &mut texts);
        let (mut edit, mut besides, mut left_out) = (Edit::default(), nothing, plan.left_out);
        if let (Restore::Page { .. }, true) = (wish, plan.comes.is_empty()) {
            waiting.old = Old::Read(texts);
            return (Outcome::Refused(Reason::NoOldText), besides);
        }
        let mut pages = BTreeSet::new();
        for (page, path, text) in plan.comes {
            // somebody has written on it meanwhile
            if texts.brought.get(&path).is_none_or(|b| !Arc::ptr_eq(&b.page, &page)) {
                let one = Bring { page: page.clone(), path: path.clone(), holds: text };
                texts.brought.insert(path.clone(), bring(&one, &self.settings.quiet, &mut self.stamps));
            }
            match &texts.brought[&path].comes {
                Some((changes, look)) => {
                    if !changes.is_empty() {
                        pages.insert(page.id);
                        edit.0.extend(changes.0.iter().cloned());
                        besides.looks.push((page.id, look.clone()));
                    }
                }
                None if matches!(wish, Restore::Page { .. }) => {
                    waiting.old = Old::Read(texts);
                    return (Outcome::Refused(Reason::NoOldText), besides);
                }
                None => left_out.push(path.to_string()),
            }
        }
        for page in &plan.goes {
            pages.insert(page.id);
            edit.0.extend(all_goes(page));
        }
        let is_new = |id: &PageId| match (waiting.backed_up.get(id), self.pages.get(*id)) {
            (Some(then), Some(now)) => !Arc::ptr_eq(then, now) && !is_the_same(then, &page::in_file(now)),
            (then, _) => then.is_none(),
        };
        let to_keep = |page: PageId| Some((page, self.page_to_keep(self.pages.get(page)?)?));
        besides.since = pages.iter().copied().filter(is_new).filter_map(to_keep).collect();
        let mut is_more = plan.settings.is_some();
        let mut files = pages.len() + usize::from(plan.settings.is_some());
        besides.settings = plan.settings;
        if let Others::Gone(replaced) = &texts.others {
            files += replaced.changes.len();
            is_more |= !replaced.changes.is_empty();
            left_out.extend(replaced.failed.iter().map(|(path, _)| path.to_string()));
        }
        let cursor = waiting.wish.given.cursor.after(
            &self.pages,
            &apply(&self.pages, &edit),
            waiting.wish.given.within,
            &self.settings.quiet,
        );
        left_out.sort_unstable();
        let mut told: Vec<Told> = besides.since.iter().map(|(page, _)| Told::Kept { page: *page }).collect();
        if let Restore::All(_) = wish {
            let before = if let Backup::Made { name, .. } = &waiting.backup { Some(name.clone()) } else { None };
            told.push(Told::Restored { files, left_out, before: before.filter(|_| is_more) });
        }
        waiting.old = Old::Read(texts);
        (Outcome::Edited(Edited { edit, cursor, told }), besides)
    }

    /// The last thing before the act: what no log knows of has to be done before it, or a crash between would leave it out
    /// and nobody would say so. `true`: it is under way.
    pub(crate) fn puts_other_files(&mut self, waiting: &mut Waiting, wish: &Restore) -> bool {
        let Old::Read(mut texts) = std::mem::take(&mut waiting.old) else { return false };
        let is_first = matches!(texts.others, Others::NotYet);
        if is_first {
            let others = self.plan(wish, waiting, &mut texts).others;
            texts.others = Others::Gone(Replaced::default());
            if let Restore::All(backup) = wish {
                self.restores_all(waiting);
                if !others.is_empty() {
                    let note = self.notes_restore(waiting, backup);
                    texts.others = Others::Going(self.store.replace(others, note));
                }
            }
        }
        let is_going = matches!(texts.others, Others::Going(_));
        waiting.old = Old::Read(texts);
        is_going
    }

    /// Before it is handed in, after the pages have their files.
    pub(crate) fn tries_besides(&mut self, besides: Besides, tried: &mut Tried, handed: &mut Handed) {
        for (page, look) in besides.looks {
            if let Some(sheet) = self.sheets.get_mut(&page) {
                tried.looks.push((page, std::mem::replace(&mut sheet.look, Arc::new(look))));
            }
        }
        if let Some(text) = besides.settings {
            let before = self.settings_file.is_to_say(Some(text));
            tried.settings.get_or_insert(before);
        }
        for (page, text) in besides.since {
            self.hands_in(text, &[page], handed);
        }
    }

    /// A page that can't be saved now (chapter 12: then nothing is restored).
    pub(crate) fn cannot_save(&self, wish: &Restore) -> Option<PageId> {
        let is_meant =
            |p: &PageId| matches!(wish, Restore::All(_)) || matches!(wish, Restore::Page { page, .. } if page == p);
        let is_it =
            |p: &&PageId| is_meant(p) && self.sheets.get(p).is_some_and(|s| s.why.is_some() || s.unwritable.is_some());
        self.owing.iter().find(is_it).copied()
    }

    // --- what there is

    pub(crate) fn wants_shelves(&mut self, sender: Sender, without: Option<String>) {
        let ticket = match without {
            Some(of) => self.store.remove_backups_of(&of),
            None => self.store.backups_of_others(),
        };
        self.old_texts.shelves.push((ticket, sender));
    }

    pub(crate) fn hear_shelves(&mut self, ticket: Ticket, all: Result<Vec<Shelved>, Why>) {
        let Some(i) = self.old_texts.shelves.iter().position(|(t, _)| *t == ticket) else { return };
        let (_, sender) = self.old_texts.shelves.remove(i);
        let shelf = |one: Shelved| Shelf {
            of: one.drawer,
            graph: one.graph.map(|g| g.display().to_string()),
            is_there: one.is_there,
            backups: crate::backups::listed(one.backups),
        };
        let all = all.map(|all| all.into_iter().map(shelf).collect()).map_err(|why| match why.kind {
            Hindrance::Busy => String::new(),
            _ => why.detail,
        });
        self.out.news.push((sender, News::Shelves(all)));
    }

    pub(crate) fn wants_old_texts(&mut self, sender: Sender, page: PageId) {
        let path = self.path_of_page(page);
        let reading = Reading {
            lines: |text| foreign::lines(&String::from_utf8_lossy(text)).map(print_of_line).collect(),
            changed: foreign::changed,
            words: self.lost.words(page),
            had: |words, text| standing(words, &String::from_utf8_lossy(text)),
        };
        let waits = path.map_or(vec![], |path| vec![self.store.in_backups(&path), self.store.versions(&path, reading)]);
        self.old_texts.of_pages.push(Asked { sender, page, waits, texts: vec![], failed: None });
        self.tells_old_texts();
    }

    pub(crate) fn hear_in_backups(&mut self, ticket: Ticket, all: Result<Vec<InBackup>, Why>) {
        let seen = |one: InBackup| OldTextSeen {
            from: OldText::Backup { backup: BackupId { of: None, name: one.backup }, file: one.path.to_string() },
            at: millis(one.made),
            bytes: one.len,
            ours: false,
            changed: None,
            had: 0,
        };
        self.hear_old_texts(ticket, all.map(|all| all.into_iter().map(seen).collect()));
    }

    pub(crate) fn hear_versions(&mut self, ticket: Ticket, all: Result<Vec<OldVersion>, Why>) {
        let seen = |one: OldVersion| OldTextSeen {
            from: OldText::Version(one.id.0),
            at: millis(one.at),
            bytes: one.len,
            ours: one.ours,
            changed: one.changed,
            had: one.had,
        };
        self.hear_old_texts(ticket, all.map(|all| all.into_iter().map(seen).collect()));
    }

    fn hear_old_texts(&mut self, ticket: Ticket, all: Result<Vec<OldTextSeen>, Why>) {
        let Some(asked) = self.old_texts.of_pages.iter_mut().find(|a| a.waits.contains(&ticket)) else { return };
        asked.waits.retain(|t| *t != ticket);
        match all {
            Ok(all) => asked.texts.extend(all),
            Err(why) => asked.failed = Some(why.detail),
        }
        self.tells_old_texts();
    }

    fn tells_old_texts(&mut self) {
        for Asked { sender, page, mut texts, failed, .. } in
            self.old_texts.of_pages.extract_if(.., |a| a.waits.is_empty())
        {
            texts.sort_by_key(|text| std::cmp::Reverse(text.at));
            self.out.news.push((sender, News::OldTexts { page, texts, failed }));
        }
    }

    /// Also at what has not been read yet: that would open a comparison which nobody closes.
    pub(crate) fn looks_no_more(&mut self, sender: Sender) {
        self.old_texts.of_pages.retain(|asked| asked.sender != sender);
        self.old_texts.shown.retain(|(_, of, ..)| *of != sender);
        self.old_texts.open.retain(|open| open.sender != sender);
    }

    /// Another program, or somebody in another window, has changed the page meanwhile. Told when that has come to rest, not at
    /// each letter.
    pub(crate) fn shows_old_texts_anew(&mut self) {
        let mut all = std::mem::take(&mut self.old_texts.open);
        for open in &mut all {
            let of = self.pages.get(open.page);
            if self.owing.contains(&open.page)
                || of.zip(open.of.as_ref()).is_some_and(|(now, was)| Arc::ptr_eq(now, was))
            {
                continue;
            }
            self.compares(open);
        }
        self.old_texts.open = all;
    }

    /// Beside the queue: the whole page is written out for it.
    fn compares(&mut self, open: &mut Open) {
        self.asked += 1;
        (open.asked, open.of) = (self.asked, self.pages.get(open.page).cloned());
        let page = open.of.clone().zip(self.look_of(open.page));
        let held = self.sheets.get(&open.page).and_then(|sheet| sheet.held.clone());
        let work = Compare { asked: open.asked, then: open.then.clone(), page, held, was: open.now.clone() };
        self.out.work.push(Work(Job::Compare(Box::new(work))));
    }

    pub(crate) fn hear_compared(&mut self, asked: u64, compared: Option<(Arc<str>, Vec<acts::Compared>)>) {
        let Some(open) = self.old_texts.open.iter_mut().find(|open| open.asked == asked) else { return };
        if let Some((now, beside)) = compared {
            open.now = Some(now);
            let news = News::OldText { page: open.page, from: open.from.clone(), beside: Ok(beside) };
            self.out.news.push((open.sender, news));
        }
    }

    pub(crate) fn wants_old_text(&mut self, sender: Sender, page: PageId, from: OldText) {
        // one at a time: he has gone on to this one
        self.old_texts.shown.retain(|(_, of, ..)| *of != sender);
        self.old_texts.open.retain(|open| open.sender != sender);
        if let Some(ticket) = self.reads(page, &from) {
            self.old_texts.shown.push((ticket, sender, page, from));
        }
    }

    /// The answer is what a backup would hold that has this file alone.
    fn reads(&mut self, page: PageId, from: &OldText) -> Option<Ticket> {
        Some(match from {
            OldText::Backup { backup: BackupId { of, name }, file } => {
                self.store.read_backup(of.as_deref(), name, Some(&FilePath::new(file)?))
            }
            OldText::Version(id) => {
                let path = self.path_of_page(page)?;
                let ticket = self.store.read_version(&path, &VersionId(id.clone()));
                self.old_texts.versions.push((ticket, path));
                ticket
            }
        })
    }

    /// Only because the user said so (D11).
    pub(crate) fn empties(&mut self, sender: Sender, page: Option<PageId>) {
        self.hurry();
        self.old_texts.to_empty.push((sender, page));
    }

    /// First the files hold what stands on the pages: the entry that brings it there says what stood there before, and that
    /// may be what the user wants to be gone.
    pub(crate) fn empties_what_is_saved(&mut self) {
        for (sender, page) in std::mem::take(&mut self.old_texts.to_empty) {
            let owes = |of: &&PageId| page.is_none_or(|page| page == **of);
            let owing: Vec<PageId> = self.owing.iter().filter(owes).copied().collect();
            let path = page.and_then(|page| self.path_of_page(page));
            let failed = match owing.iter().find_map(|of| self.sheets.get(of)?.why.clone()) {
                None if page.is_some() && path.is_none() => Some("its name belongs to another file".to_owned()),
                why => why,
            };
            if failed.is_some() {
                self.out.news.push((sender, News::Emptied { page, failed }));
            } else if !owing.is_empty() || !self.line.is_free() {
                self.old_texts.to_empty.push((sender, page));
            } else {
                let name = page.map_or(String::new(), |page| self.name(page));
                let ticket = self.store.empty(path.as_ref(), &name);
                self.old_texts.emptied.push((ticket, sender, page));
            }
        }
    }

    /// `false`: that was something else.
    pub(crate) fn hear_emptied(&mut self, ticket: Ticket, failed: Option<&Why>) -> bool {
        let Some(i) = self.old_texts.emptied.iter().position(|(t, ..)| *t == ticket) else { return false };
        let (_, sender, page) = self.old_texts.emptied.remove(i);
        if failed.is_none() {
            let name = page.map(|page| self.name(page));
            self.forgets_the_cut_of(name.as_deref());
            self.words_are_known(page); // nothing is left that has the words
        }
        self.asks_what_is_kept();
        self.slip_changes();
        self.out.news.push((sender, News::Emptied { page, failed: failed.map(|why| why.detail.clone()) }));
        true
    }

    pub(crate) fn hear_version_read(&mut self, ticket: Ticket, read: Result<Arc<[u8]>, Why>) {
        let Some(i) = self.old_texts.versions.iter().position(|(t, _)| *t == ticket) else { return };
        let (_, path) = self.old_texts.versions.remove(i);
        self.hear_backup_read(ticket, read.map(|text| BackedUp { files: vec![(path, text)], missing: vec![] }));
    }
}

fn print_of_line(line: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    line.hash(&mut hasher);
    hasher.finish()
}

fn millis(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis() as u64
}
