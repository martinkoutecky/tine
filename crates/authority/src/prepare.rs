//! When a wish can be done, and what has to be at hand before: T3, T4, T17.
use crate::authority::{Authority, SOON, Writer};
use crate::renaming::Sought;
use crate::restoring::Old;
use crate::senders::{Ask, Senders};
use crate::today::FOR_THE_TEMPLATE;
use crate::undo::Way;
use acts::{
    Answers, Cause, Expects, News, OfCore, OldText, Paste, Press, Reason, Restore, Sender, Waits, WaitsFor, What, Who,
    Wish,
};
use rules::{Page, PageId};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use store::{FilePath, Held, Hindrance, Look, Ticket, Why};

pub(crate) struct Waiting {
    pub(crate) sender: Sender,
    pub(crate) ask: Ask,
    pub(crate) wish: Wish,
    /// Its place in the order of asking (T9).
    pub(crate) asked: u64,
    came: Duration,
    windows: Option<Windows>,
    /// Of each file it changes, since it was asked for.
    looks: BTreeMap<PageId, LookAt>,
    /// Pages it changes besides those it names, found when it was tried (T4).
    pub(crate) finds: BTreeSet<PageId>,
    /// Pages whose file it takes away: what they owe has to be in the log before, so that it comes to the trash.
    takes_files_of: Vec<PageId>,
    /// An act over several files, or one that gives or takes a file: it is prepared (T4).
    pub(crate) is_over_files: bool,
    /// It needs to know what every page says.
    needs_all_read: bool,
    pub(crate) sought: Sought,
    pub(crate) backup: Backup,
    pub(crate) old: Old,
    /// The pages that owed their files nothing when the backup before old texts come was made: what is on them is in it.
    pub(crate) backed_up: BTreeMap<PageId, Arc<Page>>,
    /// The settings then. `None`: they had not reached their file.
    pub(crate) settings_backed_up: Option<Held>,
    /// Its sender was told that it waits, and his row goes on (T17).
    pub(crate) told: Option<WaitsFor>,
}

struct LookAt {
    since: Duration,
    /// The last time: a file that can't be read is tried again.
    asked: Duration,
    ticket: Ticket,
    /// `None`: no answer yet.
    found: Option<Look>,
}

/// What the user did in the other windows before it (T3).
pub(crate) struct Windows {
    request: u64,
    /// The last number of each, once it is known.
    numbers: HashMap<Sender, Option<u64>>,
}

/// Before an act over many files (D11).
pub(crate) enum Backup {
    NotNeeded,
    /// What was owed then is saved first.
    Saving {
        since: Duration,
    },
    /// `first`: of these it is said when they are in it (`Holds`).
    Making {
        ticket: Ticket,
        first: Vec<FilePath>,
    },
    /// It is being made still, and the files that the act was to change then are read already (D11); `missing`: as of `Made`.
    Holds {
        ticket: Ticket,
        files: Vec<FilePath>,
        missing: Vec<String>,
    },
    /// These files could not be read, or folders: they are not in it.
    Made {
        name: String,
        missing: Vec<String>,
    },
    Failed(Why),
}

/// Until then a file that has become shorter is believed or was replaced (D9).
const SETTLED: Duration = Duration::from_secs(8);
/// An act over several files waits so long for one that does not answer (T17).
const PATIENCE: Duration = Duration::from_secs(10);

/// None that there is: what an Undo means before which nothing was done.
const NO_STEP: acts::Step = acts::Step(u64::MAX);

/// So long after a file could not be read, it is tried again.
const AGAIN: Duration = Duration::from_secs(1);

impl LookAt {
    fn is_to_be_tried_again(&self, now: Duration) -> bool {
        // what was in doubt may be as it was before, and of that the store says nothing by itself
        matches!(self.found, Some(Look::CannotBeRead(_) | Look::Waiting)) && now >= self.asked + AGAIN
    }
}

/// Of the place in the order of asking that an Undo has.
#[derive(Clone, Copy)]
pub(crate) enum Beside {
    Before(u64),
    After,
}

pub(crate) enum Ready {
    Yes,
    /// Until something comes, or until then. `on`: what its sender can be told it waits for.
    No {
        until: Option<Duration>,
        on: Option<WaitsFor>,
    },
    Never(Reason),
}

impl Waiting {
    pub(crate) fn new(sender: Sender, ask: Ask, wish: Wish, asked: u64, came: Duration) -> Self {
        Waiting {
            sender,
            ask,
            wish,
            asked,
            came,
            windows: None,
            looks: BTreeMap::new(),
            finds: BTreeSet::new(),
            takes_files_of: vec![],
            is_over_files: false,
            needs_all_read: false,
            sought: Sought::default(),
            backup: Backup::NotNeeded,
            old: Old::default(),
            backed_up: BTreeMap::new(),
            settings_backed_up: None,
            told: None,
        }
    }

    /// Whoever says what he expects, in no row, would rather wait than change what has just become another text (C5).
    fn is_patient(&self) -> bool {
        matches!(self.ask, Ask::Ticket(_)) && self.wish.expects != Expects::Nothing
    }

    /// T3: what was typed in any window counts before an Undo, and before a wish that comes from no window; a cut in
    /// another window, before the paste of it.
    fn comes_after_the_windows(&self, senders: &Senders) -> bool {
        let is_from_another = |p: &Paste| p.clip.as_ref().is_some_and(|c| !c.is_mine);
        let is_paste_from_another = matches!(&self.wish.what, What::Paste(paste) if is_from_another(paste));
        let restores = self.restores().is_some();
        let is_of_no_window = matches!(self.ask, Ask::Ticket(_)) || senders.is_no_window(self.sender);
        is_of_no_window || self.goes_back() || is_paste_from_another || restores
    }

    fn restores(&self) -> Option<&Restore> {
        if let What::OfCore(OfCore::Restore(restore)) = &self.wish.what { Some(restore) } else { None }
    }

    pub(crate) fn press(&self) -> Option<&Press> {
        if let What::OfCore(OfCore::Press(press)) = &self.wish.what { Some(press) } else { None }
    }
    /// How the plugin names it. Only what has a number in a row can be one.
    pub(crate) fn as_cause(&self) -> Option<Cause> {
        let Ask::Number(number) = self.ask else { return None };
        self.press().map(|_| Cause { sender: self.sender, number })
    }
    fn is_paste(&self) -> bool {
        matches!(self.wish.what, What::Paste(_))
    }

    fn goes_back(&self) -> bool {
        matches!(self.wish.what, What::OfCore(OfCore::Undo(_)) | What::OfCore(OfCore::Redo(_)))
    }

    pub(crate) fn takes_file_of(&self, page: PageId) -> bool {
        self.takes_files_of.contains(&page)
    }
    /// By the last look.
    pub(crate) fn cannot_write(&self, page: PageId) -> bool {
        self.looks.get(&page).is_some_and(|l| matches!(l.found, Some(Look::CannotBeWritten(_))))
    }
    /// Its file did not answer for so long that nobody waits for it any more (T17).
    pub(crate) fn cannot_be_read(&self, page: PageId, now: Duration) -> bool {
        let is_over = |l: &&LookAt| matches!(l.found, Some(Look::CannotBeRead(_))) && now >= l.since + PATIENCE;
        self.looks.get(&page).filter(is_over).is_some()
    }

    fn is_in_row(&self) -> bool {
        matches!(self.ask, Ask::Number(_)) && self.told.is_none()
    }
}

/// What a wish would change, seen when it was done on a copy.
pub(crate) struct Touched {
    /// Those with a file.
    pub(crate) files: Vec<PageId>,
    /// Of these the file goes.
    pub(crate) taken: Vec<PageId>,
    pub(crate) is_over_files: bool,
}

impl<W: Writer> Authority<W> {
    /// Does the next wish that can be done; `false`: none can now.
    pub(crate) fn go_on(&mut self) -> bool {
        for i in 0..self.waiting.len() {
            if self.deciding.is_some() {
                return false;
            }
            if self.is_behind_another(i) {
                continue;
            }
            if let Some(reason) = self.may_never_be(&self.waiting[i].wish) {
                let wish = self.waiting.remove(i);
                self.refuse(&wish, reason);
                return true;
            }
            self.asks_for_what_it_needs(i);
            match self.readiness(&self.waiting[i], i) {
                Ready::No { on, .. } => {
                    if self.has_to_be_told(i, on) {
                        return true;
                    }
                }
                Ready::Yes => {
                    let wish = self.waiting.remove(i);
                    self.do_wish(wish);
                    return true;
                }
                Ready::Never(reason) => {
                    let wish = self.waiting.remove(i);
                    self.refuse(&wish, reason);
                    return true;
                }
            }
        }
        false
    }

    /// What needs no looking, and so nobody is asked for it: a plugin's wish after its press was taken back, or for what only the
    /// core does, as no limits can be held against that (T11).
    fn may_never_be(&self, wish: &Wish) -> Option<Reason> {
        let is_taken_back = wish.because_of.is_some_and(|cause| self.steps.is_taken_back(cause));
        let is_of_core = matches!((&wish.from, &wish.what), (Who::Plugin(_), What::OfCore(_)));
        is_taken_back.then_some(Reason::TakenBack).or(is_of_core.then_some(Reason::NotAllowed))
    }

    pub(crate) fn next_wish(&self) -> Option<Duration> {
        if self.opened.is_some() || self.deciding.is_some() {
            return None;
        }
        let first = (0..self.waiting.len()).filter(|i| !self.is_behind_another(*i));
        let times = first.flat_map(|i| {
            let Ready::No { until, on } = self.readiness(&self.waiting[i], i) else { return [None, None] };
            let waiting = &self.waiting[i];
            [until, (on.is_some() && self.is_to_be_told(waiting)).then_some(waiting.came + SOON)]
        });
        times.flatten().min()
    }

    fn is_behind_another(&self, i: usize) -> bool {
        let wish = &self.waiting[i];
        wish.is_in_row() && self.waiting[..i].iter().any(|w| w.is_in_row() && w.sender == wish.sender)
    }

    /// It waits on, in its old place.
    pub(crate) fn puts_back(&mut self, waiting: Waiting) {
        let i = self.waiting.partition_point(|w| w.asked < waiting.asked);
        self.waiting.insert(i, waiting);
    }

    // --- what it needs

    fn asks_for_what_it_needs(&mut self, i: usize) {
        let now = self.now();
        if self.waiting[i].windows.is_none() && self.waiting[i].comes_after_the_windows(&self.senders) {
            let sender = self.waiting[i].sender;
            let known = self.senders.iter().filter(|(s, one)| one.is_window && *s != sender);
            let mut numbers: HashMap<_, _> = known.map(|(s, one)| (s, Some(one.came))).collect();
            let (request, asked) = self.ask_windows(Some(sender));
            numbers.extend(asked.into_iter().map(|s| (s, None)));
            self.waiting[i].windows = Some(Windows { request, numbers });
        }
        if self.waiting[i].told.is_some()
            && self.waiting[i].goes_back()
            && self.has_all_of_the_windows(&self.waiting[i])
        {
            let asked = &self.waiting[i];
            if self.to_call_off(asked).is_none() {
                let mut wish = asked.wish.clone();
                self.names_its_step(asked.sender, &mut wish, Some(asked.asked));
                self.waiting[i].wish = wish;
            }
        }
        let pages = self.pages_to_prepare(&self.waiting[i]);
        if pages.len() > 1 {
            self.waiting[i].is_over_files = true;
        }
        // one that is owed something is looked at when that is carried out
        let is_asked = |p: &PageId| self.waiting[i].looks.get(p).is_some_and(|l| !l.is_to_be_tried_again(now));
        let sheet = |p: &PageId| self.sheets.get(p).filter(|s| !s.owes());
        let new = pages.into_iter().filter(|p| !is_asked(p));
        let to_look: Vec<(PageId, FilePath)> = new.filter_map(|p| Some((p, sheet(&p)?.path.clone()?))).collect();
        if !to_look.is_empty() {
            let files: Vec<FilePath> = to_look.iter().map(|f| f.1.clone()).collect();
            let ticket = self.store.look(&files);
            for (page, _) in to_look {
                let before = self.waiting[i].looks.remove(&page);
                let since = before.as_ref().map_or(now, |l| l.since);
                let found = before.and_then(|l| l.found).filter(|f| *f == Look::Waiting); // in doubt until it is not
                self.waiting[i].looks.insert(page, LookAt { since, asked: now, ticket, found });
            }
        }
        if self.waiting[i].takes_files_of.iter().any(|p| self.is_not_logged(*p)) {
            self.line.is_urgent = true;
        }
        if let Backup::Saving { since } = self.waiting[i].backup {
            self.saves_before_a_backup(i, since);
        }
    }

    fn is_not_logged(&self, page: PageId) -> bool {
        self.sheets.get(&page).is_some_and(|s| s.changed.is_some())
    }

    /// What was owed by then; a page that could not be saved at the last try does not hold it up.
    fn saves_before_a_backup(&mut self, i: usize, since: Duration) {
        let sheets = || self.owing.iter().filter_map(|p| self.sheets.get(p));
        let owes = |s: &&crate::sheet::Sheet| s.owes_since().is_some_and(|then| then <= since);
        let mut owing = sheets().filter(owes).filter(|s| s.why.is_none() && s.unwritable.is_none()).peekable();
        if owing.peek().is_some() {
            if owing.any(|s| s.changed.is_some()) {
                self.line.is_urgent = true;
            } else if self.line.is_free() {
                self.store.hurry(None);
            }
            return;
        }
        // the settings, too; if they can't be saved, they stay as they are
        if self.waiting[i].restores().is_some() && self.settings_file.owes() && !self.settings_file.cannot_be_saved() {
            if self.settings_file.waits_for_log() {
                self.line.is_urgent = true;
            } else if self.line.is_free() {
                self.store.hurry(None);
            }
            return;
        }
        self.waiting[i].settings_backed_up = self.settings_file.saved();
        if self.waiting[i].restores().is_some() {
            // one may owe something in spite of all: another program's version has come, and letters go on top of it
            let is_in_its_file = |p: &&Arc<Page>| self.sheets.get(&p.id).is_none_or(|s| !s.owes());
            let backed_up = self.pages.iter().filter(is_in_its_file).map(|p| (p.id, p.clone())).collect();
            self.waiting[i].backed_up = backed_up;
        }
        // what comes back is read out of backups and compared with what stands now: it waits for the whole
        let first = match self.waiting[i].restores() {
            Some(_) => vec![],
            None => self.files_to_prepare(&self.waiting[i]),
        };
        let ticket = match self.waiting[i].restores() {
            // never let go by itself (chapter 12)
            Some(Restore::All(_)) => self.makes_backup("before a backup was restored", true, None, vec![]),
            Some(Restore::Page { from, .. }) => {
                let own = match from {
                    OldText::Backup { backup, .. } if backup.of.is_none() => Some(backup.name.clone()),
                    OldText::Backup { .. } | OldText::Version(_) => None,
                };
                self.makes_backup("before a page was restored", false, own, vec![])
            }
            None => self.makes_backup("before a change of many files", false, None, first.clone()),
        };
        self.waiting[i].backup = Backup::Making { ticket, first };
    }

    pub(crate) fn hear_backup(&mut self, ticket: Ticket, made: Result<store::Backup, Why>) {
        let is_it = |w: &Waiting| matches!(&w.backup, Backup::Making { ticket: t, .. } | Backup::Holds { ticket: t, .. } if *t == ticket);
        let waiting = self.waiting.iter().position(is_it);
        self.is_backed_up(ticket, &made, waiting.is_some());
        if let Some(i) = waiting {
            self.waiting[i].backup =
                made.map_or_else(Backup::Failed, |b| Backup::Made { name: b.name, missing: b.missing });
        }
    }

    pub(crate) fn hear_backup_holds(&mut self, ticket: Ticket, missing: Vec<String>) {
        for waiting in &mut self.waiting {
            if let Backup::Making { ticket: t, first } = &mut waiting.backup
                && *t == ticket
            {
                waiting.backup = Backup::Holds { ticket, files: std::mem::take(first), missing: missing.clone() };
            }
        }
    }

    fn files_to_prepare(&self, waiting: &Waiting) -> Vec<FilePath> {
        self.pages_to_prepare(waiting).iter().filter_map(|p| self.sheets.get(p)?.path.clone()).collect()
    }

    pub(crate) fn hear_look(&mut self, ticket: Ticket, answers: Vec<(FilePath, Look)>) {
        for (path, found) in answers {
            let Some(page) = self.paths.get(&path) else { continue };
            let looks = self.waiting.iter_mut().filter_map(|w| w.looks.get_mut(page));
            looks.filter(|l| l.ticket == ticket).for_each(|l| l.found = Some(found.clone()));
        }
    }

    /// What was in doubt is not any more: it is taken in.
    pub(crate) fn is_settled(&mut self, path: &FilePath) {
        let Some(page) = self.paths.get(path) else { return };
        let looks = self.waiting.iter_mut().filter_map(|w| w.looks.get_mut(page));
        looks.filter(|l| l.found == Some(Look::Waiting)).for_each(|l| l.found = Some(Look::Changed));
    }

    pub(crate) fn hear_last_number(&mut self, sender: Sender, request: u64, number: u64) {
        let it = self.waiting.iter_mut().filter_map(|w| w.windows.as_mut()).filter(|w| w.request == request);
        for windows in it {
            windows.numbers.entry(sender).and_modify(|n| *n = Some(number));
        }
        self.senders.has_answered(sender, request);
        self.has_said_the_last(sender, Some(request));
    }

    /// Asks each window but this one that may owe something. Answers with the number of the request, and with whom it went to.
    pub(crate) fn ask_windows(&mut self, but: Option<Sender>) -> (u64, Vec<Sender>) {
        let (request, windows) = self.senders.asks(but);
        self.out.news.extend(windows.iter().map(|s| (*s, News::YourLast { request })));
        (request, windows)
    }

    /// The user has said so: what those windows still owe comes after his acts.
    pub(crate) fn waits_for_no_window(&mut self, sender: Sender) {
        for i in 0..self.waiting.len() {
            if self.waiting[i].sender == sender && self.waiting[i].told.is_some() {
                let owing = self.owing_windows(&self.waiting[i]);
                self.waiting[i].windows.iter_mut().for_each(|w| w.numbers.retain(|s, _| !owing.contains(s)));
            }
        }
    }

    /// Those whose last wish before this act is not known, or not done.
    fn owing_windows(&self, act: &Waiting) -> Vec<Sender> {
        // the next in the row of a window may itself wait for windows; if it was asked for later it goes later too, or the two
        // would wait for each other
        let is_held_by_a_later_one = |sender: Sender| {
            let next = self.waiting.iter().find(|w| w.sender == sender && w.is_in_row());
            next.is_some_and(|w| w.windows.is_some() && w.asked > act.asked)
        };
        let owes = |(sender, number): (&Sender, &Option<u64>)| {
            let done = self.senders.done(*sender)?; // else it is gone
            let has_all = number.is_some_and(|n| done >= n || is_held_by_a_later_one(*sender));
            (!has_all).then_some(*sender)
        };
        act.windows.iter().flat_map(|w| &w.numbers).filter_map(owes).collect()
    }

    fn has_all_of_the_windows(&self, act: &Waiting) -> bool {
        self.owing_windows(act).is_empty()
    }

    /// On which side of an Undo that waits for windows this belongs, though it is done before it; `None`: no such Undo waits.
    pub(crate) fn beside_an_undo(&self, sender: Sender, ask: Ask) -> Option<Beside> {
        let waits = |w: &&Waiting| w.goes_back() && w.windows.is_some();
        let is_before = |undo: &&Waiting| {
            let last = undo.windows.as_ref().and_then(|w| w.numbers.get(&sender));
            let is_of_those =
                |last: &Option<u64>| last.is_none_or(|n| matches!(ask, Ask::Number(number) if number <= n));
            undo.sender != sender && last.is_some_and(is_of_those)
        };
        let all = || self.waiting.iter().filter(waits);
        let before = all().find(is_before).map(|undo| Beside::Before(undo.asked));
        before.or_else(|| all().next().map(|_| Beside::After))
    }

    /// The pages the wish names.
    pub(crate) fn pages_of(&self, waiting: &Waiting) -> Vec<PageId> {
        let shows = self.senders.shows(waiting.sender);
        match &waiting.wish.what {
            What::OfCore(OfCore::Undo(which)) => self.steps.pages(&Way::Undo, which, shows),
            What::OfCore(OfCore::Redo(which)) => self.steps.pages(&Way::Redo, which, shows),
            What::OfCore(OfCore::PutBack(back)) => self.page_of_kept(back).into_iter().collect(),
            What::OfCore(OfCore::Restore(Restore::Page { page, .. })) => vec![*page],
            what @ (What::Carry(_) | What::Capture(_)) => {
                what.pages().into_iter().chain(self.where_it_goes(&waiting.wish)).collect()
            }
            what => what.pages(),
        }
    }

    pub(crate) fn cannot_write(&self, page: PageId) -> Reason {
        let path = self.sheets.get(&page).and_then(|sheet| sheet.path.as_ref());
        Reason::CannotWrite(page, path.map_or_else(|| self.name(page), |path| path.as_str().to_owned()))
    }

    fn pages_to_prepare(&self, waiting: &Waiting) -> BTreeSet<PageId> {
        self.pages_of(waiting).into_iter().chain(waiting.finds.iter().copied()).collect()
    }

    // --- whether it is there

    /// Whether it can be done now. `i`: its place in the order of asking. The one answer to this: before it is done, and when
    /// it has turned out what it touches (`is_prepared`); else what is put back there would be ready here, again and again.
    fn readiness(&self, waiting: &Waiting, i: usize) -> Ready {
        if let Some(press) = waiting.press() {
            return match self.senders.done(press.plugin) {
                Some(_) if waiting.as_cause().is_some() => Ready::No { until: None, on: Some(WaitsFor::Plugin) },
                _ => Ready::Never(Reason::CalledOff), // nobody is there, or could name it
            };
        }
        if self.is_to_come(waiting) {
            return Ready::No { until: None, on: Some(WaitsFor::File) };
        }
        if let Some(page) = waiting.restores().and_then(|restore| self.cannot_save(restore)) {
            return Ready::Never(self.cannot_write(page)); // what stands there would be in no backup
        }
        // what has been cut needs no more waiting; until then it stands in the notes, so the paste may wait (Q31)
        let has_come = |wish: &Wish| matches!(&wish.what, What::Paste(paste) if !paste.stands_elsewhere(&self.pages));
        if !self.has_all_of_the_windows(waiting) && !has_come(&waiting.wish) {
            return Ready::No { until: None, on: Some(WaitsFor::Window) };
        }
        if waiting.needs_all_read && !self.unread.is_empty() {
            return Ready::No { until: None, on: Some(WaitsFor::Reading) };
        }
        if matches!(waiting.sought, Sought::UnderWay) {
            return Ready::No { until: None, on: Some(WaitsFor::Reading) };
        }
        let pages = self.pages_to_prepare(waiting);
        if self.comes_after_the_template(&waiting.wish) {
            let until = waiting.came + FOR_THE_TEMPLATE;
            // no text is lost with this one, and the template would not come any more behind tasks out of files
            if matches!(waiting.wish.what, What::Carry(_)) {
                return Ready::No { until: None, on: Some(WaitsFor::Reading) };
            } else if self.now() < until {
                return Ready::No { until: Some(until), on: None };
            }
        }
        if let Some(on) = self.earlier(waiting, i, &pages) {
            return Ready::No { until: None, on: Some(on) };
        }
        let are_several = waiting.is_over_files && pages.len() > 1;
        for page in pages {
            if self.is_left_out(waiting, page) {
                continue;
            }
            match self.is_file_ready(waiting, page, are_several) {
                Ready::Yes => {}
                other => return other,
            }
        }
        match &waiting.backup {
            Backup::NotNeeded | Backup::Holds { .. } | Backup::Made { .. } => self.old_texts_are_ready(waiting),
            Backup::Saving { .. } if self.line.is_stuck => Ready::Never(Reason::CannotLog),
            Backup::Saving { .. } | Backup::Making { .. } => Ready::No { until: None, on: Some(WaitsFor::Backup) },
            Backup::Failed(why) => Ready::Never(Reason::NoBackup(why.detail.clone())),
        }
    }

    /// T17: two acts over files that share a page are done in the order of asking, and so are an Undo and the next one.
    /// What this one waits for with the other. `i`: its place among those that wait.
    fn earlier(&self, waiting: &Waiting, i: usize, pages: &BTreeSet<PageId>) -> Option<WaitsFor> {
        self.waiting[..i].iter().filter(|w| w.is_over_files).find_map(|other| {
            let theirs = self.pages_to_prepare(other);
            let shared = pages.intersection(&theirs).next().filter(|_| waiting.is_over_files);
            let page = shared.or_else(|| theirs.first().filter(|_| waiting.goes_back() && other.goes_back()))?;
            Some(other.told.clone().unwrap_or(WaitsFor::Page(*page)))
        })
    }

    /// `are_several`: all or none of these files change, so each must be there. A page alone that is deleted or gets another
    /// name is no different from one that is written on: what its file refuses is tried on (D10).
    fn is_file_ready(&self, waiting: &Waiting, page: PageId, are_several: bool) -> Ready {
        let Some(sheet) = self.sheets.get(&page) else { return Ready::Yes };
        let on = waiting.is_over_files.then_some(WaitsFor::Page(page));
        if self.is_striking(page) || !sheet.taking.is_empty() {
            return Ready::No { until: None, on }; // the answer comes
        }
        if waiting.takes_files_of.contains(&page) && self.is_not_logged(page) {
            return match sheet.unwritable {
                Some(_) => Ready::Never(Reason::ReadOnly(page, page::ReadOnly::NotWritableBack)),
                None if self.line.is_stuck => Ready::Never(Reason::CannotLog),
                None => Ready::No { until: None, on },
            };
        }
        let look = waiting.looks.get(&page);
        let found = look.and_then(|l| l.found.as_ref());
        // the next look; at one that is owed something none is taken before that is carried out
        let next = look.filter(|l| l.found.is_some() && !sheet.owes()).map(|l| l.asked + AGAIN);
        let sooner = |until: Duration| Some(next.map_or(until, |next| next.min(until)));
        // a command hears at once that it can't be done; in a window the text stays and is saved later
        if (are_several || matches!(waiting.ask, Ask::Ticket(_))) && matches!(found, Some(Look::CannotBeWritten(_))) {
            return Ready::Never(self.cannot_write(page));
        }
        if are_several && let Some(Look::CannotBeRead(_)) = found {
            let end = look.expect("it was found").since + PATIENCE;
            let is_over = self.now() >= end;
            let until = sooner(end);
            return if is_over { Ready::Never(Reason::NoAnswer(page)) } else { Ready::No { until, on } };
        }
        let is_in_doubt = found == Some(&Look::Waiting);
        if !sheet.is_read || look.is_some_and(|l| l.found.is_none()) || is_in_doubt {
            // for one page nobody waits longer than this (T3)
            if waiting.is_patient() && look.is_some_and(|l| l.found.is_none()) {
                return Ready::No { until: None, on: Some(WaitsFor::Page(page)) }; // whoever asked can call it off
            }
            let patience = match is_in_doubt {
                _ if are_several => PATIENCE,
                true if waiting.is_patient() => SETTLED,
                true => return Ready::Yes,
                false => SOON,
            };
            let until = look.map_or(waiting.came, |l| l.since) + patience;
            if self.now() < until {
                return Ready::No { until: sooner(until), on };
            }
            let is_done_all_the_same = !are_several && !is_in_doubt;
            return if is_done_all_the_same { Ready::Yes } else { Ready::Never(Reason::NoAnswer(page)) };
        }
        Ready::Yes
    }

    /// T4: does the act that would touch these files have everything at hand? Else it waits on, and is done anew then.
    pub(crate) fn is_prepared(&mut self, waiting: &mut Waiting, touched: Touched) -> bool {
        waiting.is_over_files = true;
        self.names_its_step(waiting.sender, &mut waiting.wish, None);
        let owes = |p: &PageId| self.sheets.get(p).is_some_and(|s| s.owes());
        let has_all_looks = touched.files.iter().all(|p| waiting.looks.contains_key(p) || owes(p));
        waiting.takes_files_of = touched.taken;
        waiting.finds.extend(&touched.files);
        let i = self.waiting.partition_point(|w| w.asked < waiting.asked);
        let has_all = has_all_looks && matches!(self.readiness(waiting, i), Ready::Yes);
        if has_all && touched.files.len() >= self.many && matches!(waiting.backup, Backup::NotNeeded) {
            waiting.backup = Backup::Saving { since: self.now() };
            return false;
        }
        if let Backup::Holds { files, .. } = &waiting.backup {
            let is_in_it =
                |p: &PageId| self.sheets.get(p).and_then(|s| s.path.as_ref()).is_none_or(|p| files.contains(p));
            if !touched.files.iter().all(is_in_it) {
                waiting.backup = Backup::Saving { since: self.now() }; // another, with these
                return false;
            }
        }
        if let Backup::Made { missing, .. } | Backup::Holds { missing, .. } = &waiting.backup
            && let Some(path) = touched.files.iter().find_map(|p| self.path_among(*p, missing))
        {
            waiting.backup = Backup::Failed(Why { kind: Hindrance::Failed, detail: path });
            return false;
        }
        has_all
    }

    /// The file of this page, if it is one of these or lies in one of them.
    pub(crate) fn path_among(&self, page: PageId, paths: &[String]) -> Option<String> {
        let path: &Path = self.sheets.get(&page)?.path.as_ref()?.as_ref();
        paths.iter().any(|p| path.starts_with(p)).then(|| path.display().to_string())
    }

    /// An Undo that waits doesn't mean what is done meanwhile. `by`: its place in the order of asking, if some of that is done
    /// already.
    pub(crate) fn names_its_step(&self, sender: Sender, wish: &mut Wish, by: Option<u64>) {
        let (way, which) = match &mut wish.what {
            What::OfCore(OfCore::Undo(which)) => (Way::Undo, which),
            What::OfCore(OfCore::Redo(which)) => (Way::Redo, which),
            _ => return,
        };
        if which.step.is_none() {
            let shows = self.senders.shows(sender);
            which.step = self.steps.which(&way, which, shows, by).or(by.map(|_| NO_STEP));
        }
    }

    /// Done on a copy it has turned out to change this page, too.
    pub(crate) fn waits_for_page(&mut self, mut waiting: Waiting, page: PageId) {
        self.names_its_step(waiting.sender, &mut waiting.wish, None);
        waiting.finds.insert(page);
        self.puts_back(waiting);
    }

    pub(crate) fn waits_until_all_are_read(&mut self, mut waiting: Waiting) {
        waiting.needs_all_read = true;
        self.puts_back(waiting);
    }

    // --- telling (T17)

    /// Not of a capture: what he types on meanwhile is the next one, and waits for this. But at the end it is called off.
    fn is_to_be_told(&self, waiting: &Waiting) -> bool {
        waiting.told.is_none() && (self.ending.is_some() || !matches!(waiting.wish.what, What::Capture(_)))
    }

    /// `true`: he was told, or it was called off.
    fn has_to_be_told(&mut self, i: usize, on: Option<WaitsFor>) -> bool {
        // of a file or a plugin at once, as his row may not wait for it
        let is_time = |on: &WaitsFor| {
            matches!(on, WaitsFor::File | WaitsFor::Plugin) || self.now() >= self.waiting[i].came + SOON
        };
        let Some(on) = on.filter(|on| self.is_to_be_told(&self.waiting[i]) && is_time(on)) else {
            return false;
        };
        if self.ending.is_some() && !self.waiting[i].is_paste() {
            let wish = self.waiting.remove(i);
            self.refuse(&wish, Reason::CalledOff); // T12
            return true;
        }
        let mut waiting = self.waiting.remove(i);
        if on != WaitsFor::Window {
            self.names_its_step(waiting.sender, &mut waiting.wish, None); // else it is known only when they have answered
        }
        waiting.told = Some(on);
        let (sender, ask) = (waiting.sender, waiting.ask);
        if let Some((cause, press)) = waiting.as_cause().zip(waiting.press()) {
            self.out.news.push((press.plugin, News::Pressed { cause, press: press.clone() }));
        }
        self.waiting.insert(i, waiting);
        self.senders.goes_on(sender, ask);
        self.tells_that_it_waits(sender, ask)
    }

    /// `false`: there is no such wish, or it has not waited long enough to be told of.
    pub(crate) fn tells_that_it_waits(&mut self, sender: Sender, ask: Ask) -> bool {
        let told = self.waiting.iter().find(|w| (w.sender, w.ask) == (sender, ask)).and_then(|w| w.told.clone());
        let news = told.map(|on| News::Waits(Waits { answers: ask.answers(sender), on }));
        let is_told = news.is_some();
        self.out.news.extend(news.map(|n| (sender, n)));
        is_told
    }

    /// Its sender is told what became of it, by the refusal or by the answer he has had. No other wish is touched.
    pub(crate) fn calls_off_asked(&mut self, answers: Answers) {
        let is_it = |w: &Waiting| w.ask.answers(w.sender) == answers;
        if let Some(i) = self.waiting.iter().position(is_it) {
            let wish = self.waiting.remove(i);
            self.refuse(&wish, Reason::CalledOff);
        }
    }

    /// A plugin is switched off: nothing that it has wished for is done any more. Presses that wait for it see that themselves
    /// (`readiness`).
    pub(crate) fn calls_off_plugin(&mut self, gone: Sender) {
        let is_its = |w: &mut Waiting| w.sender == gone && matches!(w.wish.from, Who::Plugin(_));
        for wish in self.waiting.extract_if(.., is_its).collect::<Vec<_>>() {
            self.refuse(&wish, Reason::CalledOff);
        }
    }

    /// The plugin has done all it does because of this press. If nothing came of it, it is no step and waits no longer.
    pub(crate) fn is_over(&mut self, cause: Cause) {
        if let Some(press) = self.takes_press(cause) {
            self.steps.take_back(Some(cause));
            self.accept_as_done(&press);
        }
    }

    /// The press, if nothing was done because of it yet.
    pub(crate) fn takes_press(&mut self, cause: Cause) -> Option<Waiting> {
        let i = self.waiting.iter().position(|w| w.told.is_some() && w.as_cause() == Some(cause))?;
        Some(self.waiting.remove(i))
    }

    pub(crate) fn acts_that_wait(&self) -> Vec<Waits> {
        let told = self.waiting.iter().filter_map(|w| Some((w, w.told.clone()?)));
        told.map(|(w, on)| Waits { answers: w.ask.answers(w.sender), on }).collect()
    }

    /// Tine is closed (T12).
    pub(crate) fn calls_off_what_waits(&mut self) {
        // a paste waits for windows alone, and so does the end
        for wish in self.waiting.extract_if(.., |w| w.told.is_some() && !w.is_paste()).collect::<Vec<_>>() {
            self.refuse(&wish, Reason::CalledOff);
        }
    }

    /// T9: the act that waits and was asked for after every step this Undo could take.
    fn to_call_off(&self, undo: &Waiting) -> Option<usize> {
        let What::OfCore(OfCore::Undo(which)) = &undo.wish.what else { return None };
        let is_mine =
            |w: &Waiting| w.told.is_some() && w.wish.from == Who::Me && !w.goes_back() && w.asked < undo.asked;
        let is_on = |w: &Waiting, page: PageId| match w.press() {
            Some(press) => press.page == Some(page),
            None => self.pages_to_prepare(w).contains(&page),
        };
        let is_there = |w: &Waiting| which.page.is_none_or(|page| is_on(w, page));
        let last = self.waiting.iter().rposition(|w| is_mine(w) && is_there(w)).filter(|_| which.step.is_none());
        let step = self.steps.asked(which, self.senders.shows(undo.sender), undo.asked);
        let is_newest = |i: &usize| step.is_none_or(|step| step < self.waiting[*i].asked);
        last.filter(is_newest)
    }

    pub(crate) fn calls_off(&mut self, undo: &Waiting) -> bool {
        let Some(i) = self.to_call_off(undo) else { return false };
        let wish = self.waiting.remove(i);
        self.refuse(&wish, Reason::CalledOff);
        true
    }
}
