//! The box for captures (chapter 15): a page that has no file and is on no list. What one does there is an ordinary act. What it says
//! is among the kept texts, with a mark of its own, and stands there again after a start, until it is filed (`acts::Capture`).
use crate::authority::{Authority, Writer};
use crate::beside::tried;
use crate::sheet::Sheet;
use acts::{Add, Cursor, Edited, Expects, Given, MayChange, News, OfCore, Outcome, Sender, What, Who, Wish};
use page::{Captures, Look};
use rules::{Change, Edit, Fresh, Page, PageId, Place, Run, TYPED_BEFORE, apply};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use store::{Answer, KeptId, Number, Unplaced};

/// What it is called, for whoever asks for its page. Nobody types the first sign, so no page of the graph is meant.
pub const SLIP: &str = "\u{2060}Quick capture";

#[derive(Default)]
pub(crate) struct Slip {
    /// Since somebody has asked for it.
    pub(crate) page: Option<PageId>,
    /// What stands in the field for the name of a page.
    to: String,
    /// The kept text that says what stands there; `None`: nothing does.
    kept: Option<KeptId>,
    /// Pages to which something went from there. Until their files have it, it stays among the kept texts.
    went_to: BTreeSet<PageId>,
    /// So often something went from there or came back. Each kept text says how often before it, and each entry of the log how
    /// often with it: so after a start what was filed doesn't stand there again, though it is still kept.
    times: u64,
    /// The last time is part of this revision.
    last_at: u64,
    /// An act over several files that is in the log before it is accepted (T4) takes something from there or brings it back.
    is_going: bool,
    /// `times` in the text that was written last for the log.
    written: u64,
    /// `times` as the log knows it at the start.
    logged: u64,
}

/// With the number of `Slip::times`, before `Unplaced::written_as` of what stands there.
const MARK: &str = "(in the capture box, ";

pub(crate) fn is_of_slip(text: &Unplaced) -> bool {
    text.written_as.starts_with(MARK)
}
fn times_before(text: &Unplaced) -> Option<u64> {
    text.written_as.strip_prefix(MARK)?.split(')').next()?.parse().ok()
}

/// No sender has this name.
const NOBODY: Number = Number { log: 0, count: 0 };

impl Slip {
    pub(crate) fn new(answers: &[Answer]) -> Self {
        let its = answers.iter().filter(|a| a.sender == NOBODY);
        let logged = its.filter_map(|a| str::from_utf8(&a.bytes).ok()?.parse().ok()).max().unwrap_or(0);
        Slip { times: logged, written: logged, logged, ..Slip::default() }
    }
}

impl<W: Writer> Authority<W> {
    pub(crate) fn is_slip(&self, page: PageId) -> bool {
        self.slip.page == Some(page)
    }

    /// The slip, if this has changed something there.
    pub(crate) fn slip_among(&self, changed: &[PageId]) -> Option<PageId> {
        self.slip.page.filter(|slip| changed.contains(slip))
    }

    /// `None`: nobody knows yet what was kept of it.
    pub(crate) fn opens_slip(&mut self) -> Option<PageId> {
        if self.slip.page.is_some() || !self.kept.is_heard {
            return self.slip.page;
        }
        // it lies as pages do, so that a link to a file says the same there
        let kind = self.settings.preferred_kind;
        let file = format!("{}/capture.{}", self.settings.pages_folder, kind.name());
        let id = PageId(self.stamps.one());
        let page = Page::new(id, SLIP.to_owned(), &*file, self.stamps.block());
        self.sheets.insert(id, Sheet { look: Arc::new(Look::new(kind)), ..Sheet::new(None, self.young) });
        self.pages.put(Arc::new(page));
        self.slip.page = Some(id);
        // the last text of each time; two, if it broke off while the log took a filing and what was typed after it
        let texts = self.kept.list.iter().filter_map(|k| Some((times_before(&k.what)?, k.what.clone())));
        let stand: BTreeMap<u64, Unplaced> = texts.filter(|(times, _)| *times >= self.slip.logged).collect();
        for (times, text) in stand {
            self.slip.times = times;
            self.slip.to.clone_from(&text.belongs_to);
            let edited = self.stands_there_again(id, &text);
            let after = apply(&self.pages, &edited.edit);
            self.accept(edited, after, None, Who::Tine, None);
        }
        self.tell_all_windows(&self.where_slip_goes()); // the box may have asked before
        self.slip.page
    }

    fn stands_there_again(&mut self, page: PageId, last: &Unplaced) -> Edited {
        let text = self.text_for(last, page);
        let what = What::Add(Add { page, place: None, text: text.clone(), author: None, sent: None });
        let given = Given {
            time: self.time.moment,
            stamps: Run::none_of(TYPED_BEFORE),
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        let wish = Wish {
            what,
            given,
            from: Who::Tine,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        };
        if let Some(Outcome::Edited(edited)) = tried(|| self.adds(&wish)) {
            return edited;
        }
        let (id, first) = (self.stamps.block(), self.stamps.take(text.len()).first);
        let place = Place { page, under: None, after: None };
        let edit = Edit(vec![Change::Put { place, blocks: vec![Fresh { id, depth: 0, text, first }] }]);
        Edited { edit, cursor: Cursor::Stays, told: vec![] }
    }

    /// `to`: that stands in the field for the page now.
    pub(crate) fn hear_slip(&mut self, sender: Sender, to: Option<String>) {
        if let Some(to) = to.filter(|to| *to != self.slip.to) {
            self.slip.to = to;
            self.slip_changes();
        }
        self.out.news.push((sender, self.where_slip_goes()));
    }
    fn where_slip_goes(&self) -> News {
        let goes_to = Captures::goes_to("", self.time.moment.day, &self.settings);
        News::Slip { to: self.slip.to.clone(), goes_to }
    }

    /// An Undo without a page is that of what is done there, in a window that shows it.
    pub(crate) fn undo_here(&self, sender: Sender, wish: &mut Wish) {
        let slip = self.slip_among(self.senders.shows(sender));
        if let What::OfCore(OfCore::Undo(which) | OfCore::Redo(which)) = &mut wish.what
            && which.step.is_none()
        {
            which.page = which.page.or(slip);
        }
    }

    /// It is to be kept anew.
    pub(crate) fn slip_changes(&mut self) {
        let now = self.now();
        let Some(id) = self.slip.page else { return };
        self.sheets.get_mut(&id).into_iter().for_each(|sheet| _ = sheet.changed.get_or_insert(now));
        self.count(id);
    }

    /// An act that changes these is written for the log before it is accepted; answers with the slip if it is among them.
    pub(crate) fn slip_goes_with(&mut self, changed: &[PageId]) -> Option<PageId> {
        let slip = self.slip_among(changed);
        self.slip.is_going = slip.is_some() && changed.len() > 1;
        slip
    }

    /// Something was done there, and with it on these pages.
    pub(crate) fn slip_was_changed(&mut self, slip: PageId, with: &[PageId]) {
        let others = with.iter().filter(|page| **page != slip);
        self.slip.went_to.extend(others);
        self.slip.is_going = false;
        if with.len() > 1 {
            (self.slip.times, self.slip.last_at) = (self.slip.times + 1, self.revision + 1);
        }
    }

    /// It was filed: the next capture goes where the settings say.
    pub(crate) fn slip_is_filed(&mut self) {
        self.slip.to.clear();
        self.line.is_urgent = true;
    }

    /// What the next entry of the log keeps of it.
    pub(crate) fn slip_to_keep(&mut self, page: &Page) -> Option<Unplaced> {
        self.line.kept.retain(|text| !is_of_slip(text)); // the log has refused that one
        if self.slip.last_at <= self.line.revision {
            self.slip.written = self.slip.times + u64::from(self.slip.is_going);
        }
        let mut text = self.page_to_keep(page);
        if let Some(text) = &mut text {
            text.belongs_to.clone_from(&self.slip.to);
            text.written_as.insert_str(0, &format!("{MARK}{})", self.slip.written));
        }
        self.slip.kept = text.as_ref().map(|text| text.id);
        text
    }

    /// What an entry says that has what stands there: how often something went from there. `None`: the log has refused a page to
    /// which it went, and does not know all of that.
    pub(crate) fn slip_to_log(&self) -> Option<Answer> {
        let is_known = self.slip.went_to.iter().all(|page| self.is_apart(*page).is_none());
        is_known.then(|| Answer { sender: NOBODY, number: 0, bytes: self.slip.written.to_string().into_bytes().into() })
    }

    pub(crate) fn forgets_old_slips(&mut self) {
        let Some(sheet) = self.slip.page.and_then(|id| self.sheets.get(&id)) else { return };
        if sheet.changed.is_some() || !self.line.is_free() {
            return;
        }
        self.slip.went_to.retain(|page| self.owing.contains(page));
        if !self.slip.went_to.is_empty() {
            return;
        }
        let is_old = |kept: &mut store::Kept| is_of_slip(&kept.what) && Some(kept.what.id) != self.slip.kept;
        for old in self.kept.list.extract_if(.., is_old) {
            self.store.forget(old.what.id);
        }
    }
}
