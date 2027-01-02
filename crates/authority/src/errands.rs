//! What goes into the log, and by it into the files: D2, D10, T4, T15.
use crate::authority::{Authority, SOON, Writer};
use crate::beside::{Job, Stood, Work};
use crate::deletion::{Deletion, Return};
use crate::sheet::{Owed, Sheet};
use acts::{Cursor, Edited, Reason, Told, Who};
use page::{FileFor, ReadOnly, Written, closing};
use rules::{BlockId, Change, Edit, Letters, Page, PageId, Pages, Place, Run, Spot, apply};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;
use store::{Answer, Entry, Errand, FilePath, Held, Logging, Number, Sighting, SightingId, Ticket, Unplaced, Why};

/// The one entry on its way to the log (T15), and what waits for the next besides the pages.
#[derive(Default)]
pub(crate) struct Line {
    pub(crate) on_its_way: Option<Sent>,
    /// The texts for the next entry are being made.
    pub(crate) is_writing: bool,
    /// The log takes nothing: single pages are saved without it (D10).
    pub(crate) is_stuck: bool,
    /// The next entry does not wait.
    pub(crate) is_urgent: bool,
    /// The store was told not to wait either.
    pub(crate) is_hurried: bool,
    pub(crate) answers: Vec<Late>,
    /// The revision of the texts that are being made.
    pub(crate) revision: u64,
    pub(crate) taken: Vec<Noted>,
    pub(crate) kept: Vec<Unplaced>,
    /// What a file held at the start that the log knows otherwise, if that cost words.
    pub(crate) seen: Vec<(FilePath, Held)>,
    /// Files whose pages have another now: `Entry::moved`.
    pub(crate) moved: Vec<(FilePath, FilePath)>,
    /// Since when one of these waits.
    pub(crate) since: Option<Duration>,
    /// The log refused an entry with something of this: it goes by itself, not before this. (No file has it: what a
    /// file still has is with its page.)
    pub(crate) apart: Option<Duration>,
    /// What the entry holds that is being made.
    turn: Turn,
    /// Why it last refused something, until it takes everything again.
    pub(crate) refused: Option<String>,
}

/// A version of another program that was taken in, and of which file. An errand of that file never goes into the log before
/// it: the store would take the errand for one that the version has overtaken.
#[derive(Clone)]
pub(crate) struct Noted {
    pub(crate) file: Option<FilePath>,
    pub(crate) id: SightingId,
    /// What the file held at the start, if no log says it yet: the entry has to, as it is over now.
    pub(crate) first: Held,
}

impl Noted {
    pub(crate) fn of(sighting: &Sighting) -> Self {
        Noted { file: Some(sighting.path.clone()), id: sighting.id, first: None }
    }
}

/// The entry says of these that they were taken in.
fn says(entry: &mut Entry, taken: &[Noted]) {
    entry.taken_in.extend(taken.iter().map(|t| t.id));
    let first = |t: &Noted| Some((t.file.clone()?, Some(t.first.clone()?)));
    entry.seen.extend(taken.iter().filter_map(first));
}

/// An entry that the log refuses, though it takes others (its drive has no room for a large one, or what is to be kept can't
/// be), is taken apart: each page of it goes by itself, so that one keeps nothing else from the log and the files.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Turn {
    /// All but what is apart.
    #[default]
    Usual,
    /// This page alone.
    Page(PageId),
    /// Only what this page has lost, before its file forgets it: the log does not take the page itself.
    KeptOf(PageId),
    /// What waits besides the pages.
    Besides,
}

/// An answer that is logged with what was done, not before: else after a crash it would be answered and not done (T2).
#[derive(Clone)]
pub(crate) struct Late {
    pub(crate) answer: Answer,
    pub(crate) revision: u64,
    pub(crate) pages: Vec<PageId>,
}

pub(crate) struct Sent {
    pub(crate) ticket: Ticket,
    errands: Vec<OfPage>,
    /// The errand of the settings file, if there is one: always the last of an entry.
    of_settings: Option<Number>,
    besides: Besides,
    /// How many of the kept texts in it are told of.
    told: usize,
    moved: Vec<(FilePath, FilePath)>,
    answers: Vec<Late>,
}

impl Sent {
    pub(crate) fn kept(&mut self) -> impl Iterator<Item = &mut Unplaced> {
        self.errands.iter_mut().flat_map(|e| &mut e.kept).chain(&mut self.besides.kept)
    }
}

struct OfPage {
    page: PageId,
    number: Number,
    before: Held,
    to: Held,
    since: Duration,
    goes_first: bool,
    /// `Sheet::unsaid`: this entry says it.
    unsaid: Held,
    /// It stands in the entry, too.
    taken: Vec<Noted>,
    kept: Vec<Unplaced>,
}

/// What an entry holds besides the errands of pages and what goes with them.
#[derive(Default)]
struct Besides {
    taken: Vec<Noted>,
    kept: Vec<Unplaced>,
    seen: Vec<(FilePath, Held)>,
    /// The entry has the note of the words that went (`Lost`).
    has_note: bool,
    /// These pages need no errand: their files hold already what they say. If an act has made it so that the log refuses, they
    /// say something else again.
    pages: Vec<(PageId, Duration)>,
    /// All of it is of this page, whose file still waits.
    of: Option<PageId>,
}

type Whole = (Entry, Vec<OfPage>, Besides);

/// What an act takes off its pages, and where that goes.
#[derive(Default)]
struct Moved {
    loses: BTreeSet<PageId>,
    gives: BTreeMap<PageId, BTreeSet<PageId>>,
}

impl Moved {
    fn by(edit: &Edit) -> Moved {
        let mut moved = Moved::default();
        for change in &edit.0 {
            let (from, to) = match change {
                Change::Take { letters, to } => (letters.page, to.page),
                Change::Move { page, place, .. } => (*page, place.page),
                Change::Erase { letters } => (letters.page, letters.page),
                Change::Remove { page, .. } => (*page, *page),
                _ => continue,
            };
            if from != to {
                moved.gives.entry(from).or_default().insert(to);
            }
            if from != to || matches!(change, Change::Erase { .. } | Change::Remove { .. }) {
                moved.loses.insert(from);
            }
        }
        moved
    }

    /// The place of each: who gives something comes behind those he gives it to, otherwise they stay as they are. If two give
    /// to each other, one of them goes first all the same: what it has given stands in the log until the other is saved.
    fn receivers_first(&self, pages: impl Iterator<Item = PageId>) -> BTreeMap<PageId, usize> {
        fn goes(page: PageId, moved: &Moved, seen: &mut BTreeSet<PageId>, order: &mut BTreeMap<PageId, usize>) {
            if seen.insert(page) {
                moved.gives.get(&page).into_iter().flatten().for_each(|to| goes(*to, moved, seen, order));
                order.insert(page, order.len());
            }
        }
        let (mut seen, mut order) = (BTreeSet::new(), BTreeMap::new());
        pages.for_each(|page| goes(page, self, &mut seen, &mut order));
        order
    }
}
pub(crate) type Text = (Arc<Page>, Result<Written, BlockId>);

/// What the log has refused by itself is saved without it for so long; then the log is asked again.
const WITHOUT_LOG: Duration = Duration::from_secs(30);
/// What only the log can take is offered to it again so often.
const AGAIN: Duration = Duration::from_secs(5);

impl Line {
    pub(crate) fn is_free(&self) -> bool {
        self.on_its_way.is_none() && !self.is_writing
    }

    fn has_something(&self) -> bool {
        !self.taken.is_empty() || !self.kept.is_empty() || !self.seen.is_empty()
    }
}

impl Besides {
    fn is_nothing(&self) -> bool {
        self.taken.is_empty() && self.kept.is_empty() && self.seen.is_empty() && !self.has_note
    }
}

impl<W: Writer> Authority<W> {
    fn to_log(&self) -> impl Iterator<Item = (PageId, Duration)> {
        self.owing.iter().filter_map(|id| {
            let sheet = self.sheets.get(id).filter(|_| !self.is_striking(*id))?;
            let cannot = sheet.unwritable.as_ref().zip(self.pages.get(*id)).is_some_and(|(a, b)| Arc::ptr_eq(a, b));
            sheet.changed.filter(|_| sheet.taking.is_empty() && sheet.is_read && !cannot).map(|since| (*id, since))
        })
    }

    /// When the next entry is due, if nothing else is under way.
    pub(crate) fn next_entry(&self) -> Option<Duration> {
        if !self.line.is_free() || self.deciding.is_some() {
            return None;
        }
        self.next_turn().map(|(due, _)| due)
    }

    /// What goes next into the log or past it, and when.
    fn next_turn(&self) -> Option<(Duration, Turn)> {
        let due = |since: Duration| if self.line.is_urgent { self.now() } else { since + SOON };
        let usual = self.to_log().filter(|(id, _)| self.is_apart(*id).is_none()).map(|(_, since)| since);
        let besides = self.line.since.filter(|_| self.line.apart.is_none());
        let usual = usual.chain(besides).min().map(|since| (due(since), Turn::Usual));
        let besides = self.line.apart.filter(|_| self.line.since.is_some()).map(|apart| (apart, Turn::Besides));
        let alone = self.to_log().filter_map(|(id, since)| Some((due(since).max(self.is_apart(id)?), self.alone(id))));
        usual.into_iter().chain(besides).chain(alone).min_by_key(|(due, _)| *due)
    }

    fn alone(&self, id: PageId) -> Turn {
        let has_kept = self.sheets.get(&id).is_some_and(|s| !s.kept.is_empty());
        if has_kept && self.is_past_the_log(id) { Turn::KeptOf(id) } else { Turn::Page(id) }
    }

    /// The log has refused this page: when it goes again, by itself.
    pub(crate) fn is_apart(&self, id: PageId) -> Option<Duration> {
        self.sheets.get(&id)?.apart
    }

    /// The log has refused this page by itself, not long ago.
    fn is_past_the_log(&self, id: PageId) -> bool {
        self.sheets.get(&id).and_then(|s| s.loosely).is_some_and(|until| until > self.now())
    }

    /// Something can't be logged: the log takes nothing, or not this (a large entry finds no place where small ones do).
    pub(crate) fn cannot_log(&self) -> bool {
        let is_page =
            |(id, s): (&PageId, &Sheet)| s.apart.is_some() && (s.changed.is_some() || self.is_past_the_log(*id));
        self.line.is_stuck || self.line.apart.is_some() || self.sheets.iter().any(is_page)
    }

    /// The texts that are to be kept and that the log does not have yet.
    pub(crate) fn to_keep(&self) -> impl Iterator<Item = &Unplaced> {
        let on_its_way = self.line.on_its_way.iter();
        let on_its_way = on_its_way.flat_map(|s| s.errands.iter().flat_map(|e| &e.kept).chain(&s.besides.kept));
        self.sheets.values().flat_map(|s| &s.kept).chain(&self.line.kept).chain(on_its_way)
    }

    /// He hears of it when it begins and when the reason is another one (12), but not of each entry.
    pub(crate) fn is_refused(&mut self, why: &Why) {
        let last = self.line.refused.replace(why.detail.clone());
        if last.as_ref() != Some(&why.detail) {
            self.tell_all(vec![Told::NoLog { why: why.detail.clone() }]);
        }
    }

    pub(crate) fn is_stuck(&mut self, why: Option<Why>) {
        self.line.is_stuck = why.is_some();
        match why {
            Some(why) => self.is_refused(&why),
            None if !self.line.taken.is_empty() => self.line.since = Some(self.now()),
            None => {}
        }
    }

    pub(crate) fn log_what_is_due(&mut self) {
        if self.next_entry().is_none_or(|due| due > self.now()) {
            return;
        }
        self.line.turn = self.next_turn().map_or(Turn::Usual, |(_, turn)| turn);
        if let Turn::KeptOf(page) = self.line.turn {
            self.line.revision = self.revision;
            return self.sends_kept_of(page);
        }
        let pages = self.pages_to_log(&[]);
        self.line.is_writing = true;
        self.line.revision = self.revision;
        if pages.is_empty() {
            return self.hear_written(vec![]);
        }
        let stamps = self.stamps.clone();
        self.out.work.push(Work(Job::Write { pages, stamps }));
    }

    fn sends_kept_of(&mut self, page: PageId) {
        let Some(sheet) = self.sheets.get_mut(&page) else { return };
        let kept = std::mem::take(&mut sheet.kept);
        let entry = Entry { kept: kept.clone(), ..Entry::default() };
        self.line.is_urgent = false;
        self.send((entry, vec![], Besides { kept, of: Some(page), ..Besides::default() }));
    }

    /// `touched`: by an act over several files, which is one entry, whatever the log has refused before.
    fn pages_to_log(&self, touched: &[PageId]) -> Vec<(Arc<Page>, Arc<page::Look>)> {
        let is_in = |id: &PageId| match self.line.turn {
            Turn::Usual => self.is_apart(*id).is_none() || touched.contains(id),
            Turn::Page(page) => page == *id,
            Turn::Besides | Turn::KeptOf(_) => false,
        };
        let page = |id: PageId| Some((self.pages.get(id)?.clone(), self.sheets.get(&id)?.look.clone()));
        self.to_log().filter(|(id, _)| is_in(id)).filter_map(|(id, _)| page(id)).collect()
    }

    pub(crate) fn hear_written(&mut self, pages: Vec<Text>) {
        self.line.is_writing = false;
        let Some(pages) = self.are_written_for_an_act(pages) else { return };
        self.line.is_urgent = false;
        let (entry, closing) = self.entry_of(pages, &[]);
        entry.and_then(|entry| self.send(entry));
        if !closing.is_empty() {
            let after = apply(&self.pages, &closing);
            let edited = Edited { edit: closing, cursor: Cursor::Stays, told: vec![] };
            let before = self.pages.clone();
            self.accept(edited, after, None, Who::Tine, None); // P3
            self.closings_go(&before); // it may have been mended while it was written
        }
        self.go_on_deciding();
    }

    /// An entry of these texts and of everything else that waits, and the closing lines the pages lack. The pages count as
    /// handed in from here on. `act`: the pages of an act over several files, which come first; no other waits for them, nor
    /// they for it.
    fn entry_of(&mut self, pages: Vec<Text>, act: &[PageId]) -> (Option<Whole>, Edit) {
        let mut entry = Entry::default();
        let mut closing = Edit::default();
        let mut of_pages = Vec::new();
        let mut besides = Besides::default();
        for (page, written) in pages {
            let is_same = self.pages.get(page.id).is_some_and(|p| Arc::ptr_eq(p, &page));
            let written = if self.is_slip(page.id) {
                besides.kept.extend(self.slip_to_keep(&page));
                entry.answers.extend(self.slip_to_log());
                Ok(Written::default())
            } else {
                written
            };
            let now = self.now();
            let Some(sheet) = self.sheets.get_mut(&page.id).filter(|s| s.taking.is_empty()) else { continue };
            let is_done = sheet.read_only.is_some() && !(std::mem::take(&mut sheet.has_last_words) && written.is_ok());
            if is_done {
                // its file is not touched, and nobody waits for its text (T14)
                besides.taken.append(&mut sheet.taken);
                besides.kept.append(&mut sheet.kept);
                sheet.changed = (!is_same).then_some(now);
                self.count(page.id);
                continue;
            }
            let written = match written {
                Ok(written) => written,
                Err(_) => {
                    sheet.unwritable = Some(page);
                    continue;
                }
            };
            sheet.unwritable = None;
            let (mut taken, mut kept) = (std::mem::take(&mut sheet.taken), std::mem::take(&mut sheet.kept));
            let since = sheet.changed.take().unwrap_or(now);
            sheet.changed = (!is_same).then_some(now);
            sheet.logged = Some(page.clone());
            sheet.logged_revision = self.line.revision;
            let is_deleted = page.file.is_none();
            // typed and taken back before it was saved
            let is_nothing = written.bytes.is_empty() && sheet.held.is_none() && !sheet.is_begun;
            let to: Held = (!is_deleted && !is_nothing).then(|| written.bytes.into());
            let goes_first = std::mem::take(&mut sheet.goes_first);
            if to != sheet.held
                && let Some(path) = &sheet.path
            {
                let mut before = std::mem::replace(&mut sheet.held, to.clone());
                let mut unsaid = sheet.unsaid.take();
                sheet.rounds.written_back();
                let number = Number { log: 0, count: 0 }; // known when it is handed in
                if goes_first && to.is_some() && before.is_some() {
                    let from = before.take();
                    entry.errands.push(Errand { path: path.clone(), from: from.clone(), to: None });
                    let (taken, kept) = (vec![], vec![]);
                    of_pages.push(OfPage {
                        page: page.id,
                        number,
                        before: from,
                        to: None,
                        since,
                        goes_first,
                        unsaid: unsaid.take(),
                        taken,
                        kept,
                    });
                    sheet.past.is_deleted(now);
                }
                entry.errands.push(Errand { path: path.clone(), from: before.clone(), to: to.clone() });
                let its = self.line.taken.extract_if(.., |t| t.file.as_ref() == Some(path));
                let taken: Vec<_> = its.chain(std::mem::take(&mut taken)).collect();
                let kept = std::mem::take(&mut kept);
                says(&mut entry, &taken);
                entry.kept.extend(kept.iter().cloned());
                let before_it = before.clone();
                of_pages.push(OfPage {
                    page: page.id,
                    number,
                    before: before_it,
                    to,
                    since,
                    goes_first,
                    unsaid,
                    taken,
                    kept,
                });
                if is_deleted {
                    sheet.deletion =
                        Some(Deletion { number: None, held: before, back: Return::NotKnown, is_alone: true });
                    sheet.past.is_deleted(now);
                } else {
                    sheet.deletion = None; // what its file held before counts again
                    if sheet.past.is_empty() {
                        sheet.past.there_was_no_file(now);
                    }
                    let (row, at) = (written.row, Ok(now));
                    sheet
                        .past
                        .add(Stood { row, ours: true, at, number: None, is_in_file: false, is_meant: false }, now);
                }
            } else {
                besides.pages.push((page.id, since));
                self.count(page.id); // the others when their errands have numbers
            }
            besides.taken.append(&mut taken);
            besides.kept.append(&mut kept);
            let closes = |c: &Change| match c {
                Change::Type { spot, first, text } => {
                    let runs = vec![Run::new(*first, text.len() as u32)];
                    Some(Letters { page: spot.page, block: spot.block, runs })
                }
                _ => None,
            };
            let lines = written.closing.0.iter().filter_map(closes);
            self.sheets.get_mut(&page.id).expect("it was written").closings.extend(lines);
            closing.0.extend(written.closing.0);
        }
        let has_besides = match self.line.turn {
            Turn::Usual => self.line.apart.is_none(),
            Turn::Besides => true,
            Turn::Page(_) | Turn::KeptOf(_) => false,
        };
        if has_besides {
            besides.taken.append(&mut self.line.taken);
            besides.kept.append(&mut self.line.kept);
            besides.seen.append(&mut self.line.seen);
            self.line.since = None;
        }
        if has_besides {
            let of_settings = self.settings_file.hand_in();
            if !act.is_empty() {
                entry.rests_on.extend(of_settings.iter().map(|e| e.path.clone()));
            }
            entry.errands.extend(of_settings);
            entry.remembers = self.notes_what_went();
            besides.has_note = entry.remembers.is_some();
        }
        if act.len() > 1 {
            entry.rests_on.extend(act.iter().filter_map(|page| self.sheets.get(page)?.path.clone()));
        }
        entry.apart = entry.errands.len() - of_pages.iter().filter(|p| act.contains(&p.page)).count();
        says(&mut entry, &besides.taken);
        entry.kept.extend(besides.kept.iter().cloned());
        entry.seen.extend(besides.seen.iter().cloned());
        let is_nothing = entry.errands.is_empty() && entry.kept.is_empty() && besides.is_nothing();
        if !is_nothing {
            entry.moved.append(&mut self.line.moved);
        }
        ((!is_nothing).then_some((entry, of_pages, besides)), closing)
    }

    fn send(&mut self, (mut entry, mut of_pages, besides): Whole) -> Option<Ticket> {
        let is_past_it = self.line.is_stuck || matches!(self.line.turn, Turn::Page(page) if self.is_past_the_log(page));
        // What is to be kept only the log's thread keeps, and before a file forgets it (`KeptOf`).
        if is_past_it && entry.kept.is_empty() {
            self.line.moved = entry.moved.clone(); // until the log takes something
            let its = of_pages.iter_mut().flat_map(|p| std::mem::take(&mut p.taken));
            self.line.taken.extend(its.chain(besides.taken));
            self.line.seen.extend(besides.seen);
            if besides.has_note {
                self.lost.is_not_noted();
            }
            if self.line.turn == Turn::Besides {
                self.line.apart = Some(self.now() + AGAIN); // or what is to be noted would be offered without a pause
            }
            if !self.line.is_stuck && self.line.has_something() {
                self.line.since.get_or_insert(self.now());
            }
            let numbers = entry.errands.iter().map(|errand| self.store.loose(errand.clone())).collect::<Vec<_>>();
            self.are_owed(&entry, &mut of_pages, &numbers, true); // no log will have them
            return None;
        }
        let answers = self.answers_to_log();
        entry.answers.extend(answers.iter().map(|a| a.answer.clone()));
        let told = entry.kept.iter().filter(|t| self.kept.is_told(t)).count();
        self.kept.new += told;
        let Logging { ticket, errands } = self.store.log(entry.clone());
        let of_settings = self.are_owed(&entry, &mut of_pages, &errands, false);
        if std::mem::take(&mut self.line.is_hurried) || self.ending.is_some() {
            self.store.hurry(None);
        }
        let moved = entry.moved;
        self.line.on_its_way = Some(Sent { ticket, errands: of_pages, of_settings, besides, told, moved, answers });
        Some(ticket)
    }

    /// They have these numbers. Answers with that of the settings file.
    fn are_owed(
        &mut self,
        entry: &Entry,
        of_pages: &mut [OfPage],
        numbers: &[Number],
        is_in_log: bool,
    ) -> Option<Number> {
        for (of_page, number) in of_pages.iter_mut().zip(numbers) {
            of_page.number = *number;
            self.owes(of_page, is_in_log);
        }
        let (errand, number) = entry.errands.iter().zip(numbers).nth(of_pages.len())?;
        self.settings_file.is_owed(*number, errand.from.clone(), self.now());
        Some(*number)
    }

    /// Those of which everything is in the texts that go with them, or was there before.
    fn answers_to_log(&mut self) -> Vec<Late> {
        let sheets = &self.sheets;
        let is_in = |page: &PageId, revision: u64| {
            sheets.get(page).is_none_or(|s| s.changed.is_none() || s.logged_revision >= revision)
        };
        self.line.answers.extract_if(.., |a| a.pages.iter().all(|p| is_in(p, a.revision))).collect()
    }

    fn owes(&mut self, of_page: &OfPage, is_in_log: bool) {
        if let Some(sheet) = self.sheets.get_mut(&of_page.page) {
            let OfPage { number, since, to, .. } = of_page;
            sheet.owed.push(Owed { number: *number, is_in_log, since: *since, to: to.clone() });
            sheet.past.numbered(of_page.number);
            sheet.deletion.iter_mut().for_each(|d| d.number = Some(of_page.number));
        }
        self.count(of_page.page);
    }

    pub(crate) fn flushed(&mut self, ticket: Ticket) {
        if let Some(sent) = self.line.on_its_way.take_if(|s| s.ticket == ticket) {
            if !sent.besides.kept.is_empty() || sent.errands.iter().any(|e| !e.kept.is_empty()) {
                self.asks_what_is_kept();
            }
            for of_page in &sent.errands {
                if let Some(sheet) = self.sheets.get_mut(&of_page.page) {
                    (sheet.apart, sheet.loosely) = (None, None);
                    sheet.owed.iter_mut().filter(|o| o.number == of_page.number).for_each(|o| o.is_in_log = true);
                }
            }
            let whole = sent.errands.iter().map(|of_page| of_page.page).filter(|page| !self.goes_on(*page));
            let all_there: Vec<&FilePath> = whole.filter_map(|page| self.sheets.get(&page)?.path.as_ref()).collect();
            self.store.goes_on(&all_there, false);
            if sent.besides.of.is_none() && (!sent.besides.is_nothing() || sent.of_settings.is_some()) {
                self.line.apart = None;
            }
            if !self.cannot_log() {
                self.line.refused = None;
            }
            self.is_decided(ticket, true);
            self.go_on_deciding();
        }
    }

    /// As if it had never been handed in: everything in it waits for the next (T15).
    pub(crate) fn failed(&mut self, ticket: Ticket, why: &Why) {
        let Some(sent) = self.line.on_its_way.take_if(|s| s.ticket == ticket) else { return };
        let now = self.now();
        let is_deciding = self.is_deciding(ticket);
        let mut besides = sent.besides;
        let mut pages = BTreeSet::new();
        for OfPage { page, number, before, since, goes_first, unsaid, taken, kept, .. } in
            sent.errands.into_iter().rev()
        {
            // else another program's version has taken its place
            let is_owed = |s: &&mut Sheet| s.owed.iter().any(|o| o.number == number);
            let Some(sheet) = self.sheets.get_mut(&page) else {
                besides.taken.extend(taken);
                besides.kept.extend(kept);
                continue;
            };
            pages.insert(page);
            if !taken.is_empty() || !kept.is_empty() {
                sheet.changed.get_or_insert(now); // so that they go with the next
            }
            sheet.taken.splice(0..0, taken);
            sheet.kept.splice(0..0, kept);
            let Some(sheet) = Some(sheet).filter(is_owed) else {
                self.count(page);
                continue;
            };
            sheet.owed.retain(|o| o.number != number);
            sheet.past.failed(number);
            sheet.deletion.take_if(|d| d.number == Some(number));
            (sheet.held, sheet.goes_first, sheet.unsaid) = (before, goes_first, unsaid);
            (sheet.logged, sheet.logged_revision) = (None, 0);
            sheet.changed = Some(since);
            sheet.why = Some(why.detail.clone());
            self.count(page);
        }
        for (page, since) in std::mem::take(&mut besides.pages) {
            if let Some(sheet) = self.sheets.get_mut(&page) {
                sheet.changed.get_or_insert(since);
                (sheet.logged, sheet.logged_revision) = (None, 0);
            }
            self.count(page);
        }
        if let Some(number) = sent.of_settings {
            self.settings_file.failed(number);
        }
        self.kept.new = self.kept.new.saturating_sub(sent.told);
        if let Some(sheet) = besides.of.and_then(|page| self.sheets.get_mut(&page)) {
            sheet.kept.splice(0..0, std::mem::take(&mut besides.kept));
            let again = now + AGAIN;
            (sheet.apart, sheet.loosely) = (Some(again), Some(again + WITHOUT_LOG));
        } else if !is_deciding {
            self.takes_apart(&pages, !besides.is_nothing() || sent.of_settings.is_some());
        }
        self.line.taken.splice(0..0, besides.taken);
        self.line.kept.splice(0..0, besides.kept);
        self.line.seen.splice(0..0, besides.seen);
        if besides.has_note {
            self.lost.is_not_noted();
        }
        self.line.moved.splice(0..0, sent.moved);
        self.line.answers.splice(0..0, sent.answers);
        if self.line.has_something() || sent.of_settings.is_some() {
            self.line.since = Some(now);
        }
        self.is_decided(ticket, false);
        self.go_on_deciding();
        self.is_refused(why);
    }

    /// The log has refused an entry of these pages.
    fn takes_apart(&mut self, pages: &BTreeSet<PageId>, has_besides: bool) {
        let now = self.now();
        let is_alone = pages.len() + usize::from(has_besides) == 1;
        if has_besides {
            self.line.apart = Some(if is_alone { now + AGAIN } else { now });
        }
        for page in pages {
            let Some(sheet) = self.sheets.get_mut(page) else { continue };
            sheet.apart = Some(now);
            if is_alone {
                sheet.loosely = Some(now + WITHOUT_LOG);
            }
        }
    }

    /// The pages as an act over several files leaves them, with all others that wait to be logged (T4, T15).
    pub(crate) fn writes_for_an_act(&mut self, touched: &[PageId]) {
        let now = self.now();
        for page in touched {
            if let Some(sheet) = self.sheets.get_mut(page) {
                sheet.changed.get_or_insert(now);
            }
            self.count(*page);
        }
        self.line.revision = self.revision + 1; // what the act will be
        self.line.turn = Turn::Usual;
        self.line.is_writing = true;
        let (pages, stamps) = (self.pages_to_log(touched), self.stamps.clone());
        self.out.work.push(Work(Job::Write { pages, stamps }));
    }

    /// `None`: nothing in the files changes.
    pub(crate) fn log_the_act(
        &mut self,
        mut texts: Vec<Text>,
        touched: &[PageId],
        edit: &Edit,
    ) -> Result<(Option<Ticket>, Edit), Reason> {
        if self.line.is_stuck {
            return Err(Reason::CannotLog); // since it was begun: by single pages it could be done in part (D10)
        }
        if let Some((page, _)) = texts.iter().find(|(p, t)| t.is_err() && touched.contains(&p.id)) {
            return Err(Reason::ReadOnly(page.id, ReadOnly::NotWritableBack));
        }
        // files that lose nothing come first (D4), and those that go last
        let grows = |(page, text): &Text| {
            let held = self.sheets.get(&page.id).and_then(|s| s.held.as_ref()).map_or(0, |h| h.len());
            text.as_ref().is_ok_and(|t| t.bytes.len() > held)
        };
        let moved = Moved::by(edit);
        let key = |text: &Text| (text.0.file.is_none(), moved.loses.contains(&text.0.id), !grows(text));
        texts.sort_by_key(|text| (!touched.contains(&text.0.id), key(text)));
        let order = moved.receivers_first(texts.iter().map(|text| text.0.id));
        texts.sort_by_key(|text| order.get(&text.0.id).copied());
        let (entry, closing) = self.entry_of(texts, touched);
        if let Some((entry, pages, _)) = &entry {
            // those of other pages that were only waiting are no part of it; behind the pages come the settings
            let is_its = |i: usize| pages.get(i).is_none_or(|p| touched.contains(&p.page));
            self.records(entry.errands.iter().enumerate().filter(|(i, _)| is_its(*i)).map(|(_, errand)| errand));
        }
        Ok((entry.and_then(|entry| self.send(entry)), closing))
    }

    /// Each page with text has a file; a new one gets its name here, one that was deleted has its own again. Answers
    /// with that change: whoever shows the page hears it.
    pub(crate) fn give_files(&mut self, pages: &mut Pages, touched: &[PageId]) -> Edit {
        let mut given = Edit::default();
        let mut does = |pages: &mut Pages, changes: Vec<Change>| {
            let edit = Edit(changes);
            *pages = apply(pages, &edit);
            given.0.extend(edit.0);
        };
        let mut touched: Vec<PageId> = touched.iter().rev().copied().collect();
        while let Some(id) = touched.pop() {
            let Some(page) = pages.get(id).cloned() else { continue };
            let file = match self.home_of(&page) {
                Some(Home::File(file)) => file,
                Some(Home::Page(there)) => {
                    let changes = self.goes_to_its_page(pages, &page, there);
                    does(pages, changes);
                    let head =
                        pages.get(there).and_then(|p| closing(there, p.head(), p.kind(), &self.settings.quiet, None));
                    does(pages, head.into_iter().collect());
                    touched.push(there); // the same act may have taken its file away
                    // its old file it has again all the same: what comes into that belongs here
                    let Some(path) = self.sheets.get(&id).and_then(|s| s.path.as_ref()) else { continue };
                    path.as_str().to_owned()
                }
                Some(Home::Nowhere(_)) | None => continue,
            };
            let Some(path) = FilePath::new(&file) else { continue };
            self.takes_over(pages, id, &path);
            let Some(sheet) = self.sheets.get_mut(&id) else { continue };
            sheet.path = Some(path.clone());
            sheet.look = Arc::new(page::Look::new(page::Kind::of(&file).unwrap_or(page::Kind::Markdown)));
            self.paths.insert(path, id);
            does(pages, vec![Change::File { page: id, file: Some(file) }]);
        }
        given
    }

    /// The page begins a file that another one had, which was deleted: all that is known of the file and what it is owed go
    /// along, for whoever has a file hears what becomes of it.
    fn takes_over(&mut self, pages: &mut Pages, id: PageId, path: &FilePath) {
        let Some(had) = self.paths.get(path).copied().filter(|had| *had != id) else { return };
        let Some(old) = self.sheets.get_mut(&had).filter(|s| s.path.as_ref() == Some(path)) else { return };
        let old = std::mem::replace(old, Sheet { is_read: true, ..Sheet::new(None, self.young) });
        if let Some(sheet) = self.sheets.get_mut(&id) {
            let mine = std::mem::replace(sheet, old);
            sheet.kept.extend(mine.kept);
            sheet.goes_first |= sheet.changed.is_some() && sheet.held.is_some(); // its deletion is not logged yet
            sheet.changed = mine.changed.or(sheet.changed);
            (sheet.is_begun, sheet.read_only) = (mine.is_begun, mine.read_only);
        }
        knows_what_went(pages, id, had);
        self.count(had);
    }

    /// Where what stands on this page is saved. `None`: it has its file, or nothing to save.
    fn home_of(&self, page: &Page) -> Option<Home> {
        if page.file.is_some() || !has_text(page) { None } else { self.home_to_be(page) }
    }

    /// The file that this page, which has none, gets with the first that comes to it.
    pub(crate) fn file_to_be(&self, page: &Page) -> Option<String> {
        if let Home::File(file) = self.home_to_be(page)? { Some(file) } else { None }
    }

    fn home_to_be(&self, page: &Page) -> Option<Home> {
        let had = self.sheets.get(&page.id)?.path.as_ref();
        Some(match (self.directory.file_for(&page.name), had) {
            (FileFor::Taken(there), _) if there != page.id && self.has_name(there, &page.name) => Home::Page(there),
            (_, Some(path)) => Home::File(path.as_str().to_owned()),
            (FileFor::Free(file), None) => Home::File(file),
            (FileFor::Taken(there), None) => Home::Nowhere(ReadOnly::FileOf(self.name(there))),
            (FileFor::LeftOut, None) => Home::Nowhere(ReadOnly::LeftOut),
        })
    }

    /// By its own name: if a second file has that too, the page is called by name and file.
    fn has_name(&self, page: PageId, name: &str) -> bool {
        self.directory.own_name_of(page).is_some_and(|own| page::name_key(own) == page::name_key(name))
    }

    /// What stands on this page, or would, can be saved nowhere (T14).
    pub(crate) fn has_no_home(&self, page: &Page) -> Option<ReadOnly> {
        if page.file.is_some() {
            return None;
        }
        match self.home_to_be(page)? {
            Home::Nowhere(why) => Some(why),
            Home::File(_) | Home::Page(_) => None,
        }
    }

    /// The page had gone into another one, by whose name it was called since, and another program has written its file again:
    /// so it is a page of its own, called as its file is (S099).
    pub(crate) fn is_a_page_again(&self, pages: &mut Pages, id: PageId) -> Edit {
        let Some(page) = pages.get(id).filter(|page| has_text(page)) else { return Edit::default() };
        let (home, path) = (self.home_to_be(page), self.sheets.get(&id).and_then(|s| s.path.as_ref()));
        let (Some(Home::Page(_)), Some(path)) = (home, path) else { return Edit::default() };
        let (name, file) = (self.directory.name_of_file(path.as_str()), Some(path.as_str().to_owned()));
        if page::name_key(&name) == page::name_key(&page.name) {
            return Edit::default();
        }
        let edit = Edit(vec![Change::Name { page: id, name }, Change::File { page: id, file }]);
        *pages = apply(pages, &edit);
        edit
    }

    /// Another page has got the name that this one, without a file, was called by: what is written here belongs there, the
    /// blocks under its last one and the page's properties behind its own.
    fn goes_to_its_page(&mut self, pages: &Pages, page: &Page, there: PageId) -> Vec<Change> {
        let Some(to) = pages.get(there) else { return vec![] };
        let mut changes = vec![];
        let roots: Vec<BlockId> = page.blocks().filter(|b| b.depth == 0).map(|b| b.id).collect();
        if !roots.is_empty() {
            let after = to.blocks().rfind(|b| b.depth == 0).map(|b| b.id);
            changes.push(Change::Move { page: page.id, roots, place: Place { page: there, under: None, after } });
        }
        let (head, its) = (page.head(), to.head());
        if !head.says_nothing() {
            let letters = |runs| Letters { page: page.id, block: head.id, runs };
            if head.hides_any() {
                changes.push(Change::Show { letters: letters(head.hidden_letters()) });
            }
            let mut spot = Spot { page: there, block: its.id, behind: its.behind(its.text().len()) };
            if !its.text().is_empty() {
                let first = self.stamps.one();
                changes.push(Change::Type { spot, first, text: "\n".to_owned() });
                spot.behind = Some(first);
            }
            changes.push(Change::Take { letters: letters(head.whole_letters()), to: spot });
        }
        changes
    }
}

/// What stood in the file that `page` gets from `had` may stand on other pages by now.
pub(crate) fn knows_what_went(pages: &mut Pages, page: PageId, had: PageId) {
    let known = pages.get(page).zip(pages.get(had)).and_then(|(page, had)| page.with_marks_of(had));
    known.into_iter().for_each(|page| pages.put(Arc::new(page)));
}

/// Where the text of a page without a file goes.
enum Home {
    /// Into this file, which the page gets.
    File(String),
    /// To this page, which has the name.
    Page(PageId),
    /// The file is another page's, which is called otherwise, or would be no page.
    Nowhere(ReadOnly),
}

pub(crate) fn has_text(page: &Page) -> bool {
    page.blocks().next().is_some() || !page.head().says_nothing()
}
