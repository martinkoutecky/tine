//! What is said to whom.
use crate::authority::{Authority, Writer};
use crate::slip::SLIP;
use acts::{Accepted, Cursor, Edited, Hears, News, PageNews, Sender, Told, Unsaved, Who, WouldDelete};
use page::{Answer, Card, print_of_page};
use rules::{Edit, Page, PageId, Pages, apply};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

/// Older debts are named in every window (D10).
pub(crate) const LONG: Duration = Duration::from_secs(60);
/// A command does not wait longer for the files (N8).
const PATIENCE: Duration = Duration::from_secs(10);

/// A command waits for the files of its pages.
pub(crate) struct Awaited {
    sender: Sender,
    ticket: u64,
    pages: Vec<(Arc<Page>, Arc<Page>)>,
    /// Those the wish is about, also if it found all done there: its day has got a file by its template, just before.
    about: Vec<PageId>,
    until: Duration,
}

impl Awaited {
    fn on(&self) -> impl Iterator<Item = PageId> {
        self.pages.iter().map(|(_, page)| page.id).chain(self.about.iter().copied())
    }
}

impl<W: Writer> Authority<W> {
    /// Each page it did not show before comes whole.
    pub(crate) fn listen(&mut self, sender: Sender, pages: Vec<PageId>) {
        let Some(one) = self.senders.get(sender) else { return };
        let before = std::mem::replace(&mut one.shows, pages.clone());
        for page in pages.into_iter().filter(|p| !before.contains(p)) {
            if let Some(news) = self.whole(page) {
                self.out.news.push((sender, news));
            }
            self.tells_what_came_before(page);
        }
    }

    /// Once somebody shows the page.
    pub(crate) fn tells_what_came_before(&mut self, page: PageId) {
        if self.listeners(page).is_empty() {
            return;
        }
        let Some(told) = self.untold.remove(&page) else { return };
        let edited = Edited { edit: Edit::default(), cursor: Cursor::Stays, told };
        self.accept(edited, self.pages.clone(), None, Who::Program, None);
    }

    fn whole(&self, page: PageId) -> Option<News> {
        let sheet = self.sheets.get(&page)?;
        let unread = !sheet.is_read;
        let (page, read_only, revision) = (self.named(page)?, self.read_only(page), self.revision);
        Some(News::Page(PageNews { revision, page, read_only, unread }))
    }

    /// The page by the name it has now.
    fn named(&self, page: PageId) -> Option<Arc<Page>> {
        let mut page = Page::clone(self.pages.get(page)?);
        page.name = self.name(page.id);
        Some(Arc::new(page))
    }

    pub(crate) fn listeners(&self, page: PageId) -> Vec<Sender> {
        self.senders.iter().filter(|(_, one)| one.shows.contains(&page)).map(|(s, _)| s).collect()
    }

    pub(crate) fn tell_whole(&mut self, page: PageId) {
        let Some(news) = self.whole(page) else { return };
        self.out.news.extend(self.listeners(page).into_iter().map(|s| (s, news.clone())));
    }

    /// `about`: those who show one of these pages hear it. `whole`: these an edit alone would not make there what they are.
    pub(crate) fn tell_accepted(
        &mut self,
        accepted: &Accepted,
        by: Option<Sender>,
        about: &[PageId],
        whole: &[PageId],
    ) {
        let is_for_all = accepted.told.iter().any(|told| match told.hears() {
            Hears::Windows => true,
            Hears::WindowsIfUnasked => by.is_none(),
            Hears::Page(_) | Hears::WhoDidIt => false,
        });
        for (sender, one) in self.senders.iter() {
            let holds = |page: &PageId| one.shows.contains(page);
            if Some(sender) != by && !about.iter().any(holds) && !(is_for_all && one.is_window) {
                continue;
            }
            // whether he holds the others only he knows: he may have let one go a moment ago
            let whole = whole.iter().filter(|p| holds(p)).filter_map(|p| self.named(*p)).collect();
            self.out.news.push((sender, News::Accepted(Accepted { whole, ..accepted.clone() })));
        }
    }

    // --- names

    /// Tabs and the like are called by names and follow, also where the page is not shown, and whoever renamed it: a wish, a title
    /// that is typed, another program, or a second file that has taken the name.
    pub(crate) fn tell_renamed(&mut self) {
        let is_start = !self.are_names_known; // no name has led anywhere yet
        self.are_names_known |= self.unread.is_empty();
        if !self.directory.is_any_called_anew() {
            return;
        }
        let anew = Arc::make_mut(&mut self.directory).called_anew();
        if is_start || anew.is_empty() {
            return;
        }
        for (page, ..) in anew.iter().filter(|(.., by_itself)| !by_itself) {
            self.tell_whole(*page);
        }
        // Undo parts two pages that had become one: who is on the one that had the name all the time stays there.
        let has_it_still = |old: &str| {
            let Answer::Is(Some(page)) = self.directory.page_named(old) else { return false };
            let has_file = self.pages.get(page).is_some_and(|p| p.file.is_some()); // not what a rename has left behind
            has_file && !anew.iter().any(|(p, ..)| *p == page)
        };
        // Of two files with one name one is gone: who goes by the name is on the one that is left.
        let is_left_to_other = |gone: PageId, old: &str| {
            let has_file = |page: PageId| self.pages.get(page).is_some_and(|p| p.file.is_some());
            !has_file(gone) && self.directory.whose_own(old).is_some_and(has_file)
        };
        let stays = |page, old: &str| has_it_still(old) || is_left_to_other(page, old);
        let renamed = anew.iter().filter(|(page, old, by_itself)| !(*by_itself && stays(*page, old)));
        let renamed: Vec<_> = renamed.map(|(page, old, _)| (old.clone(), self.name(*page))).collect();
        if renamed.is_empty() {
            return;
        }
        self.kept_follow(&renamed);
        self.lost.renamed();
        let windows = self.senders.iter().filter(|(_, one)| one.is_window).map(|(s, _)| s);
        self.renames += 1;
        let news = News::Renamed { number: self.renames, pages: renamed };
        self.out.news.extend(windows.map(|s| (s, news.clone())));
    }

    pub(crate) fn windows(&self) -> impl Iterator<Item = Sender> {
        self.senders.iter().filter(|(_, one)| one.is_window).map(|(s, _)| s)
    }

    /// A notice about one of them may stand in any window, whoever has taken it back.
    pub(crate) fn tell_steps_gone(&mut self) {
        let gone = self.steps.gone();
        if !gone.is_empty() {
            let news: Vec<_> = self.windows().map(|s| (s, News::StepsGone(gone.clone()))).collect();
            self.out.news.extend(news);
        }
    }

    /// Its questions go with a window; what it has wished for is done all the same.
    pub(crate) fn asks_no_more(&mut self, gone: Sender) {
        self.names.retain(|(sender, _)| *sender != gone);
        self.ids.retain(|(sender, _)| *sender != gone);
        self.trash.lists.retain(|(_, sender)| *sender != gone);
        self.backups.asked.retain(|(_, sender)| *sender != gone);
        self.old_texts.shelves.retain(|(_, sender)| *sender != gone);
        self.looks_no_more(gone);
    }

    /// Every name leads to a page (P6), as soon as nobody still unread could claim it.
    pub(crate) fn answer_names(&mut self) {
        for (sender, name) in std::mem::take(&mut self.names) {
            if name == SLIP {
                match self.opens_slip() {
                    Some(page) => self.out.news.push((sender, News::Named { name, page })),
                    None => self.names.push((sender, name)),
                }
                continue;
            }
            let page = match self.directory.page_named(&name) {
                Answer::NotYet => {
                    self.names.push((sender, name));
                    continue;
                }
                Answer::Is(Some(page)) => page,
                Answer::Is(None) => self.page_without_file(&name),
            };
            self.out.news.push((sender, News::Named { name, page }));
        }
    }

    /// As with names: not before everybody who could claim it has been read.
    pub(crate) fn answer_ids(&mut self) {
        for (sender, id) in std::mem::take(&mut self.ids) {
            match self.directory.who_has(&id, &self.pages) {
                Answer::NotYet => self.ids.push((sender, id)),
                Answer::Is(at) => self.out.news.push((sender, News::BlockIs { id, at })),
            }
        }
    }

    pub(crate) fn page_without_file(&mut self, name: &str) -> PageId {
        let id = PageId(self.stamps.one());
        let page = Page::new(id, name.to_owned(), self.settings.preferred_kind, self.stamps.block());
        let sheet = crate::sheet::Sheet::new(None, self.young);
        Arc::make_mut(&mut self.directory).read(&page, Card::default());
        self.sheets.insert(id, sheet);
        self.pages.put(Arc::new(page));
        let is_it = |name: &mut String| matches!(self.directory.page_named(name), Answer::Is(Some(page)) if page == id);
        if self.gone.extract_if(.., is_it).count() > 0 {
            self.untold.insert(id, vec![Told::DeletedElsewhere { page: id }]);
        }
        id
    }

    /// Also what waits for a file is not saved.
    pub(crate) fn would_delete(&mut self, sender: Sender, page: PageId) {
        let waits = self.waiting.iter().any(|w| self.pages_of(w).contains(&page));
        let is_unsaved = waits || self.sheets.get(&page).is_some_and(|s| s.owes());
        let of = |(it, called): (&Arc<Page>, String)| WouldDelete { called, print: print_of_page(it), is_unsaved };
        let would = self.pages.get(page).zip(self.directory.unmistakable(page)).map(of);
        self.out.news.push((sender, News::WouldDelete { page, would }));
    }

    // --- files

    pub(crate) fn unsaved(&self, longer_than: Duration) -> Vec<Unsaved> {
        let now = self.now();
        let long =
            |page: &&PageId| self.sheets[page].owes_since().is_some_and(|s| now.saturating_sub(s) >= longer_than);
        let debts = self.owing.iter().filter(long);
        let named = |p: &PageId| {
            let may_come_back = self.deletion_that_fails(*p).is_some();
            Some(Unsaved { may_come_back, ..self.sheets[p].unsaved(*p, &self.name(*p), now)? })
        };
        debts.filter_map(named).collect()
    }

    pub(crate) fn tell_unsaved(&mut self) {
        let unsaved = self.unsaved(LONG);
        let pages: BTreeSet<_> = unsaved.iter().map(|u| (u.page, u.may_come_back)).collect();
        if pages != self.named_as_unsaved {
            self.named_as_unsaved = pages;
            // every window names them (D10), also one in which nothing was wished yet; a command doesn't listen for it
            self.out.news.extend(self.senders.iter().map(|(s, _)| (s, News::Unsaved(unsaved.clone()))));
        }
    }

    /// Whoever commands wants to know when it is in the files, and does not wait for the pauses of D2 and D10.
    pub(crate) fn awaits_files(
        &mut self,
        (sender, ticket): (Sender, u64),
        about: Vec<PageId>,
        pages: Vec<(Arc<Page>, Arc<Page>)>,
    ) {
        self.line.is_urgent = true;
        self.awaited.push(Awaited { sender, ticket, pages, about, until: self.now() + PATIENCE });
    }

    pub(crate) fn tell_in_files(&mut self) {
        let now = self.now();
        let owing = &self.owing;
        let is_in = |a: &Awaited| !a.on().any(|p| owing.contains(&p));
        for done in self.awaited.extract_if(.., |a| is_in(a) || now >= a.until) {
            let all = is_in(&done);
            self.out.news.push((done.sender, News::InFiles { ticket: done.ticket, all, pages: done.pages }));
        }
        let files: Vec<_> =
            self.awaited.iter().flat_map(Awaited::on).filter_map(|p| self.sheets.get(&p)?.path.clone()).collect();
        if !files.is_empty() && self.line.is_free() {
            self.store.hurry(Some(&files));
        }
    }

    /// When something has to be said that only the time brings.
    pub(crate) fn next_word(&self) -> Option<Duration> {
        let named = |p: &&PageId| !self.named_as_unsaved.iter().any(|(named, _)| named == *p);
        let old = self.owing.iter().filter(named).filter_map(|p| self.sheets[p].owes_since()).map(|s| s + LONG);
        self.awaited.iter().map(|a| a.until).chain(old).min()
    }

    /// At the end a window owes its answer, however long that takes, or its own end (T12). `request`: what it answers; `None`:
    /// it is gone.
    pub(crate) fn has_said_the_last(&mut self, sender: Sender, request: Option<u64>) {
        if let Some((asked, windows)) = &mut self.last_words
            && request.is_none_or(|r| r == *asked)
        {
            windows.retain(|s| *s != sender);
        }
    }
    pub(crate) fn windows_owe_an_answer(&self) -> bool {
        self.last_words.as_ref().is_some_and(|(_, windows)| !windows.is_empty())
    }
}

/// Whether a window that shows this page, and perhaps no other, finds by the edit alone what it says now (N7). It does not if
/// something reached the page by the name of another one, or by way of it, or if more was done to it than the edit says.
pub(crate) fn is_told_by(edit: &Edit, page: PageId, before: &Pages, after: &Pages) -> bool {
    let mut alone = Pages::default();
    before.get(page).into_iter().for_each(|p| alone.put(p.clone()));
    apply(&alone, edit).get(page) == after.get(page)
}
