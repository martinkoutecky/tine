use crate::beside::{Gone, Past};
use crate::deletion::Deletion;
use crate::errands::Noted;
use acts::Unsaved;
use page::{Kind, Look, ReadOnly};
use rules::{Letters, Page, PageId};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use store::{FilePath, Found, Held, Number, Sighting, Unplaced, Why};

/// So often a page is written back to other programs, if nobody touches it here, before it comes to rest (D13).
const ROUNDS: u32 = 5;

/// What the authority knows of one page besides the page: its file, and what is on the way there.
pub(crate) struct Sheet {
    pub(crate) path: Option<FilePath>,
    pub(crate) is_read: bool,
    pub(crate) read_only: Option<ReadOnly>,
    /// What the page said when it became read-only, and its file did not, is among the kept texts.
    pub(crate) is_put_away: bool,
    /// Something was accepted before it became read-only: it still goes into the file (T16).
    pub(crate) has_last_words: bool,
    pub(crate) look: Arc<Look>,
    /// What the file is to hold by the last entry handed in, or was last seen to hold.
    pub(crate) held: Held,
    /// The page as that entry has it.
    pub(crate) logged: Option<Arc<Page>>,
    /// Everything done up to here is in that page.
    pub(crate) logged_revision: u64,
    /// Since when there is something for the next entry (T15).
    pub(crate) changed: Option<Duration>,
    /// Handed in and not finished yet.
    pub(crate) owed: Vec<Owed>,
    /// Handed in before another program's version was taken in, and carried out all the same: a deletion, and what comes
    /// after it.
    pub(crate) overtaken: Vec<Owed>,
    /// Why the last try to write it failed.
    pub(crate) why: Option<String>,
    /// This cannot be written so that it would be read again as it is (P3).
    pub(crate) unwritable: Option<Arc<Page>>,
    /// Lines that Tine has put there to close a code block or the like (P3).
    pub(crate) closings: Vec<Letters>,
    /// Foreign versions, seen and not taken in yet; the first may be worked on.
    pub(crate) taking: VecDeque<Taking>,
    /// Taken in, to be named in the next entry (D3).
    pub(crate) taken: Vec<Noted>,
    /// What the file held when it was first read, as long as neither the log nor an entry says it.
    pub(crate) unsaid: Held,
    pub(crate) kept: Vec<Unplaced>,
    pub(crate) past: Past,
    /// The page was deleted here and has not been begun anew.
    pub(crate) deletion: Option<Deletion>,
    /// The file has to go to the trash before what the page says now is written: another program has written into it after the
    /// page was deleted (D3).
    pub(crate) goes_first: bool,
    /// An act has given the page its file, not only the text on it: it gets one also if there is no text.
    pub(crate) is_begun: bool,
    pub(crate) rounds: Rounds,
    /// The log has refused an entry with this page: it goes by itself, not before this.
    pub(crate) apart: Option<Duration>,
    /// It has refused this page alone: until then it is saved without the log.
    pub(crate) loosely: Option<Duration>,
}

/// How often a foreign version was taken in and the page written back since a wish here touched it (D13).
#[derive(Default)]
pub(crate) struct Rounds {
    written: u32,
    has_taken_in: bool,
}

impl Rounds {
    pub(crate) fn taken_in(&mut self) {
        self.has_taken_in = true;
    }
    pub(crate) fn written_back(&mut self) {
        self.written += u32::from(std::mem::take(&mut self.has_taken_in));
    }
    pub(crate) fn are_enough(&self) -> bool {
        self.written >= ROUNDS
    }
}

pub(crate) struct Owed {
    pub(crate) number: Number,
    /// Else it is on its way there.
    pub(crate) is_in_log: bool,
    pub(crate) since: Duration,
    /// What the file holds then.
    pub(crate) to: Held,
}

pub(crate) struct Taking {
    pub(crate) sighting: Sighting,
    pub(crate) is_worked_on: bool,
    /// How often the page was changed while it was worked on (T1).
    pub(crate) again: u32,
}

impl Sheet {
    /// `path`: of a file that still has to be read.
    pub(crate) fn new(path: Option<FilePath>, young: Duration) -> Self {
        let kind = path.as_ref().and_then(|p| Kind::of(p.as_str())).unwrap_or(Kind::Markdown);
        Sheet {
            is_read: path.is_none(),
            path,
            read_only: None,
            is_put_away: false,
            has_last_words: false,
            look: Arc::new(Look::new(kind)),
            held: None,
            logged: None,
            logged_revision: 0,
            changed: None,
            owed: vec![],
            overtaken: vec![],
            why: None,
            unwritable: None,
            closings: vec![],
            taking: VecDeque::new(),
            taken: vec![],
            unsaid: None,
            kept: vec![],
            past: Past::new(young),
            deletion: None,
            goes_first: false,
            is_begun: false,
            rounds: Rounds::default(),
            apart: None,
            loosely: None,
        }
    }

    /// The file does not hold everything that is on the page.
    pub(crate) fn owes(&self) -> bool {
        self.changed.is_some() || !self.owed.is_empty()
    }

    /// A deletion is still to take the file away; `page`: as it is now.
    pub(crate) fn has_to_go(&self, page: &Page) -> bool {
        let is_deleted = page.file.is_none() && self.held.is_some();
        self.goes_first || is_deleted || self.owed.iter().any(|o| self.past.is_deletion(o.number))
    }

    /// The file is to hold more than what it owes by the log.
    pub(crate) fn goes_on(&self) -> bool {
        self.changed.is_some() || self.owed.last().is_some_and(|o| !o.is_in_log)
    }

    /// Since when (D10): the age of the oldest letter that is not in the file.
    pub(crate) fn owes_since(&self) -> Option<Duration> {
        self.owed.iter().map(|o| o.since).chain(self.changed).min()
    }

    pub(crate) fn unsaved(&self, page: PageId, name: &str, now: Duration) -> Option<Unsaved> {
        let seconds = now.saturating_sub(self.owes_since()?).as_secs() as u32;
        let why = match &self.unwritable {
            Some(_) => "it could not be read again as it is".to_owned(),
            None => self.why.clone().unwrap_or_default(),
        };
        Some(Unsaved { page, name: name.to_owned(), seconds, why, may_come_back: false })
    }

    /// Another program's version counts now, and what was owed is over (D3).
    /// To be named in the next entry, and before it what stood there first.
    pub(crate) fn takes(&mut self, sighting: &Sighting) {
        self.taken.push(Noted { first: self.unsaid.take(), ..Noted::of(sighting) });
    }

    pub(crate) fn is_overtaken(&mut self) {
        let from = self.owed.iter().position(|o| self.past.is_deletion(o.number)).unwrap_or(self.owed.len());
        self.overtaken.extend(self.owed.drain(..).skip(from));
    }

    pub(crate) fn finished(&mut self, number: Number, now: Duration) {
        let overtaken = self.overtaken.iter().find(|o| o.number == number).map(|o| o.to.clone());
        self.overtaken.retain(|o| o.number > number);
        self.owed.retain(|o| o.number > number);
        let gone = self.past.finished(number);
        self.why = None;
        if gone.is_some() {
            self.goes_first = false;
            // what was seen in the file until now has gone along with it
            let in_place = self.taking.iter_mut().filter(|t| t.sighting.found == Found::InPlace);
            in_place.for_each(|t| t.sighting.found = Found::SwappedOut(number));
        }
        let holds = overtaken.or((gone == Some(Gone::WithHisText)).then_some(None));
        if let Some(holds) = holds.filter(|_| self.owed.is_empty()) {
            // the page has his words since then, and the next errand has to begin from this
            self.held = holds;
            self.changed.get_or_insert(now);
        }
    }

    pub(crate) fn late(&mut self, why: Why) {
        self.why = Some(why.detail);
    }
}
