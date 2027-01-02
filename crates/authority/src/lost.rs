//! Words typed here that another program took off a page without knowing them (chapter 12): which they were, until they stand
//! there again, or the user has looked at the older versions.
use crate::authority::{Authority, Writer};
use crate::beside::{Job, Work, words_in};
use crate::sheet::Sheet;
use acts::{News, WentFrom};
use foreign::how_often;
use page::Answer;
use rules::{Page, PageId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use store::{FilePath, Older, Ticket, Words};

#[derive(Default)]
pub(crate) struct Lost {
    pages: BTreeMap<PageId, OfPage>,
    /// Of the run before this one, until names lead somewhere.
    before: Note,
    /// Something has changed, and no window knows it yet.
    is_new: bool,
    /// Something has changed that the store does not have yet.
    is_to_be_noted: bool,
    /// What it was given last. `None`: nothing ever; empty: nobody knows what it has.
    noted: Option<Arc<[u8]>>,
    /// What the history is to be asked: whether the text that came is word for word an older one of its page.
    asks: Vec<Asks>,
    /// `None`: it is not of interest any more.
    asked: Option<(Ticket, Vec<Option<Asks>>)>,
    /// The history could not be read: the next start asks again.
    unanswered: Vec<Asks>,
    /// All pages have been read for the first time.
    are_all_read: bool,
}

/// What the next start has to know: once the log says that a text was seen, no start finds it again.
#[derive(Default, Serialize, Deserialize)]
struct Note {
    pages: Vec<WentFrom>,
    asks: Vec<NotAnswered>,
}

#[derive(Serialize, Deserialize)]
struct NotAnswered {
    page: String,
    holds: String,
    went: Words,
}

struct Asks {
    page: PageId,
    holds: Arc<[u8]>,
    /// `None`: the log knows nothing of what stood there before Tine was started.
    went: Option<Words>,
}

#[derive(Default)]
struct OfPage {
    words: Words,
    /// The page on which not all of them stood, when it was last looked at.
    seen: Option<Arc<Page>>,
    /// The question that is under way, whether they are back on that page.
    asked: Option<u64>,
}

impl Lost {
    pub(crate) fn from(&mut self, page: PageId, words: Words) {
        if words.is_empty() {
            return;
        }
        let of = self.pages.entry(page).or_default();
        for (word, needs) in words {
            let all = of.words.entry(word).or_default();
            *all = needs.max(*all);
        }
        (of.seen, of.asked) = (None, None);
        self.has_changed();
    }

    fn has_changed(&mut self) {
        (self.is_new, self.is_to_be_noted) = (true, true);
    }

    /// The log knows nothing of this page, whose file is read for the first time. One that comes later is new, or he has
    /// deleted the one before.
    pub(crate) fn nobody_knows(&mut self, page: PageId, holds: &Arc<[u8]>) {
        if !self.are_all_read {
            self.asks.push(Asks { page, holds: holds.clone(), went: None });
        }
    }

    /// The program begins: what the store was given last. What can't be read counts as nothing.
    pub(crate) fn of_before(&mut self, noted: Option<Arc<[u8]>>) {
        self.before = noted.as_deref().and_then(|note| serde_json::from_slice(note).ok()).unwrap_or_default();
        (self.is_new, self.noted) = (!self.before.pages.is_empty(), noted);
    }

    /// They are called otherwise from now on.
    pub(crate) fn renamed(&mut self) {
        if !self.pages.is_empty() {
            self.has_changed();
        }
    }

    /// Everybody is told once more, and so is the window that has just come.
    pub(crate) fn window_came(&mut self) {
        self.is_new |= !self.pages.is_empty() || !self.before.pages.is_empty();
    }

    /// The log has refused the entry with the note.
    pub(crate) fn is_not_noted(&mut self) {
        (self.is_to_be_noted, self.noted) = (true, Some(Arc::from([])));
    }

    pub(crate) fn words(&self, page: PageId) -> Words {
        self.pages.get(&page).map(|of| of.words.clone()).unwrap_or_default()
    }

    /// `None`: of all pages.
    fn is_over(&mut self, page: Option<PageId>) {
        match page {
            Some(page) if !self.pages.contains_key(&page) => return,
            Some(page) => drop(self.pages.remove(&page)),
            None => (self.pages, self.before) = Default::default(),
        }
        self.has_changed();
    }
}

/// So many of these stand in the text, each as often as it has to.
pub(crate) fn standing(words: &Words, text: &str) -> u32 {
    if words.is_empty() {
        return 0;
    }
    let there = how_often([text].into_iter());
    words.iter().filter(|(word, needs)| there.get(word.as_str()).is_some_and(|n| n >= needs)).count() as u32
}

/// Whether all of them stand on the page, each as often as it has to.
pub(crate) fn are_back(page: &Page, words: &Words) -> bool {
    let row = page::in_file(page);
    let there = how_often(row.iter().map(|b| b.text()));
    words.iter().all(|(word, needs)| there.get(word.as_str()).is_some_and(|n| n >= needs))
}

impl<W: Writer> Authority<W> {
    /// Another program's text stands in the file of this page now. `lost`: words typed here that he can't have known, as the
    /// log says; `went`: all that went. Whether the others were typed here, after a text that he has brought back, the
    /// history knows.
    pub(crate) fn words_went(&mut self, page: PageId, holds: &Arc<[u8]>, lost: Words, went: Words) {
        self.lost.from(page, lost);
        if !went.is_empty() {
            self.lost.asks.push(Asks { page, holds: holds.clone(), went: Some(went) });
            self.lost.is_to_be_noted = true;
        }
    }

    /// The user has looked at them, or says that it's all right, or has emptied the history. `None`: of all pages.
    pub(crate) fn words_are_known(&mut self, page: Option<PageId>) {
        let is_of = |asks: &Asks| page.is_none_or(|page| asks.page == page);
        self.lost.asks.retain(|asks| !is_of(asks));
        self.lost.unanswered.retain(|asks| !is_of(asks));
        self.lost.asked.iter_mut().flat_map(|(_, asked)| asked).for_each(|asks| drop(asks.take_if(|asks| is_of(asks))));
        if let Some(page) = page {
            // as long as pages are read, those of before are known by their names only
            let own = self.name(page);
            let Note { mut pages, mut asks } = std::mem::take(&mut self.lost.before);
            let is_other = |name: &str| *name != own && self.page_called(name) != Some(page);
            let so_many = pages.len();
            pages.retain(|went| is_other(&went.page));
            asks.retain(|asks| is_other(&asks.page));
            if pages.len() < so_many {
                self.lost.has_changed();
            }
            self.lost.before = Note { pages, asks };
        }
        self.lost.is_to_be_noted = true;
        self.lost.is_over(page);
    }

    /// For the store, if it has something else: which words went, and what the history has not answered yet.
    pub(crate) fn notes_what_went(&mut self) -> Option<Arc<[u8]>> {
        if !std::mem::take(&mut self.lost.is_to_be_noted) {
            return None;
        }
        let open = |Asks { page, holds, went }: &Asks| {
            let holds = std::str::from_utf8(holds).ok()?.to_owned();
            Some(NotAnswered { page: self.name(*page), holds, went: went.clone()? })
        };
        let Lost { before, asked, unanswered, asks, .. } = &self.lost;
        let asked = asked.iter().flat_map(|(_, asked)| asked).flatten();
        let mut open: Vec<_> = asked.chain(unanswered).chain(asks).filter_map(open).collect();
        let of_before = before.asks.iter();
        open.extend(of_before.map(|NotAnswered { page, holds, went }| NotAnswered {
            page: page.clone(),
            holds: holds.clone(),
            went: went.clone(),
        }));
        let note = Note { pages: self.what_went(), asks: open };
        let is_nothing = note.pages.is_empty() && note.asks.is_empty();
        if is_nothing && self.lost.noted.is_none() {
            return None;
        }
        let bytes: Arc<[u8]> = serde_json::to_vec(&note).expect("a note is JSON").into();
        let last = self.lost.noted.replace(bytes.clone());
        (last.as_ref() != Some(&bytes)).then_some(bytes)
    }

    fn what_went(&self) -> Vec<WentFrom> {
        let of = |(page, of): (&PageId, &OfPage)| WentFrom { page: self.name(*page), words: of.words.clone() };
        self.lost.pages.iter().map(of).chain(self.lost.before.pages.iter().cloned()).collect()
    }

    /// This was in the file at the start, and what Tine knew of it was another text. The log is told, or every start would
    /// find it anew. If an errand is on its way, that says it.
    pub(crate) fn stood_at_the_start(&mut self, page: PageId, holds: &Arc<[u8]>) {
        let is_so = |sheet: &&Sheet| sheet.held.as_ref() == Some(holds) && sheet.owed.is_empty();
        let Some(path) = self.sheets.get(&page).filter(is_so).and_then(|sheet| sheet.path.clone()) else { return };
        if self.line.seen.iter().all(|(seen, _)| *seen != path) {
            self.line.seen.push((path, Some(holds.clone())));
            self.line.since.get_or_insert(self.time.since_start);
        }
    }

    /// One question at a time, of all pages that have come meanwhile: a change of the Git branch brings a thousand.
    pub(crate) fn asks_the_history(&mut self) {
        self.lost.are_all_read |= !self.is_reading();
        if self.lost.asked.is_some() || self.is_reading() || self.lost.asks.is_empty() {
            return;
        }
        let asks = std::mem::take(&mut self.lost.asks).into_iter();
        let asks: Vec<_> = asks.filter_map(|asks| Some((self.path_of_page(asks.page)?, asks))).collect();
        let older = |(path, Asks { holds, went, .. }): &(FilePath, Asks)| Older {
            path: path.clone(),
            holds: holds.clone(),
            gone: went.clone(),
        };
        let ticket = self.store.took_back(asks.iter().map(older).collect(), words_in);
        self.lost.asked = Some((ticket, asks.into_iter().map(|(_, asks)| Some(asks)).collect()));
    }

    /// `all`: what was found for each, in the order in which they were asked; `None`: that could not be read.
    pub(crate) fn hear_took_back(&mut self, ticket: Ticket, all: Vec<Option<Words>>) {
        let Some((_, asked)) = self.lost.asked.take_if(|(asked, _)| *asked == ticket) else { return };
        for (asks, words) in asked.into_iter().zip(all) {
            let Some(asks) = asks else { continue };
            match words {
                _ if self.pages.get(asks.page).is_none() => {}
                None => {
                    self.lost.unanswered.push(asks);
                    continue;
                }
                Some(words) => {
                    if asks.went.is_none() && !words.is_empty() {
                        self.stood_at_the_start(asks.page, &asks.holds);
                    }
                    self.lost.from(asks.page, words);
                }
            }
            self.lost.is_to_be_noted |= asks.went.is_some();
        }
    }

    pub(crate) fn tell_what_went(&mut self) {
        self.finds_those_of_before();
        self.sees_what_is_back();
        if self.lost.is_to_be_noted {
            self.line.since.get_or_insert(self.time.since_start);
        }
        // what may be back in a moment is not said to be gone
        let is_sure = !self.lost.pages.values().any(|of| of.asked.is_some());
        if is_sure && std::mem::take(&mut self.lost.is_new) {
            self.tell_all_windows(&News::WordsWent(self.what_went()));
        }
    }

    fn finds_those_of_before(&mut self) {
        if self.is_reading() {
            return;
        }
        let Note { pages, asks } = std::mem::take(&mut self.lost.before);
        let is_changed = (self.lost.is_new, self.lost.is_to_be_noted);
        for WentFrom { page: name, words } in pages {
            match self.directory.page_named(&name) {
                Answer::Is(Some(page)) => self.lost.from(page, words),
                Answer::Is(None) => {
                    let page = self.page_without_file(&name);
                    self.lost.from(page, words);
                }
                Answer::NotYet => self.lost.before.pages.push(WentFrom { page: name, words }),
            }
        }
        (self.lost.is_new, self.lost.is_to_be_noted) = is_changed;
        for NotAnswered { page: name, holds, went } in asks {
            match self.directory.page_named(&name) {
                Answer::Is(Some(page)) => {
                    self.lost.asks.push(Asks { page, holds: holds.into_bytes().into(), went: Some(went) });
                }
                Answer::Is(None) => self.lost.is_to_be_noted = true, // the page is gone
                Answer::NotYet => self.lost.before.asks.push(NotAnswered { page: name, holds, went }),
            }
        }
    }

    /// Another program has written them back, or he has typed them again. Asked when the page has come to rest, not at each
    /// letter.
    fn sees_what_is_back(&mut self) {
        let mut back = vec![];
        for (page, of) in &mut self.lost.pages {
            if self.sheets.get(page).is_none_or(|sheet| sheet.path.is_none()) {
                back.push(*page); // the page is gone, and what it said is in the trash or among the kept texts
                continue;
            }
            let Some(now) = self.pages.get(*page).filter(|_| !self.owing.contains(page)) else { continue };
            if of.seen.as_ref().is_some_and(|seen| Arc::ptr_eq(seen, now)) {
                continue;
            }
            self.asked += 1;
            (of.seen, of.asked) = (Some(now.clone()), Some(self.asked));
            self.out.work.push(Work(Job::AreBack { asked: self.asked, page: now.clone(), words: of.words.clone() }));
        }
        back.into_iter().for_each(|page| self.lost.is_over(Some(page)));
    }

    /// An answer is good only to what was asked last: the page has changed since, or more words went.
    pub(crate) fn hear_are_back(&mut self, asked: u64, are_back: bool) {
        let Some((&page, of)) = self.lost.pages.iter_mut().find(|(_, of)| of.asked == Some(asked)) else { return };
        of.asked = None;
        if are_back {
            self.lost.is_over(Some(page));
        }
    }
}
