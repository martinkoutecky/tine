//! Texts that found no place on a page: the list of them, and their way back (C12, D11).
use crate::authority::{Authority, Writer};
use crate::beside::tried;
use crate::errands::Sent;
use crate::prepare::Waiting;
use crate::slip::is_of_slip;
use crate::undo::Way;
use crate::wishes::Done;
use acts::{Add, KeptText, News, OfCore, Outcome, PutBack, Reason, Sender, What, Wish, World, act, links_left};
use page::{Answer, Kind};
use rules::{Block, BlockId, Change, Edit, Page, PageId, Pages, Run, Stamps, Stand, TYPED_BEFORE};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use store::{FilePath, Kept, KeptId, Number, Ticket, Unplaced};

#[derive(Default)]
pub(crate) struct KeptTexts {
    /// As the store said last, and when.
    pub(crate) list: Vec<Kept>,
    said: Duration,
    pub(crate) is_heard: bool,
    /// What was asked last: an older answer may still name what is forgotten since.
    asked: Option<Ticket>,
    /// What the windows have on their lists: the text of an id never changes.
    told: Vec<(KeptId, Option<PageId>, String)>,
    /// Handed in since then.
    pub(crate) new: usize,
    /// Those whose blocks are known and stand nowhere now.
    away: Vec<Away>,
    /// Nobody needs them any more once these pages owe their files nothing: mostly as they stand there.
    put_back: Vec<(KeptId, Vec<PageId>)>,
    /// What was cut last, unless Tine was started since.
    last_cut: Option<KeptId>,
    /// Something else is on the clipboard by now.
    is_replaced: bool,
    /// What the cut of the run before this one has left was told.
    is_cut_told: bool,
    handing_on: Option<Ticket>,
}

/// A kept text, and the blocks that say the same when they stand.
#[derive(Debug)]
pub(crate) struct Aside {
    pub(crate) id: KeptId,
    text: Arc<[u8]>,
    kind: Kind,
    /// It was cut, and is to be pasted so after the next start. Nobody is told of it, for the clipboard has it.
    to_paste: Option<String>,
    /// Where the blocks were seen, and with what words; the head too, if something of it came there.
    page: PageId,
    blocks: Vec<Arc<Block>>,
}

struct Away {
    aside: Arc<Aside>,
    /// The pages that were changed when it went: it can't come back but by a change of one of these.
    pages: Vec<PageId>,
}

/// What was handed in to be kept for an act that is not accepted yet, and with which pages.
pub(crate) type Handed = Vec<(KeptId, Vec<PageId>)>;

impl Aside {
    /// The pages of its blocks, if all of them stand and say what they said.
    fn stands_on(&self, pages: &Pages) -> Option<Vec<PageId>> {
        let ids: Vec<BlockId> = self.blocks.iter().map(|b| b.id).collect();
        let mut on = vec![];
        for (block, stand) in self.blocks.iter().zip(pages.find_all(self.page, &ids)) {
            let Stand::At { page, position, .. } = stand else { return None };
            let now = &pages.get(page)?.row()[position];
            if !now.is_here() || now.text() != block.text() {
                return None;
            }
            if !on.contains(&page) {
                on.push(page);
            }
        }
        Some(on)
    }
}

impl KeptTexts {
    pub(crate) fn count(&self) -> usize {
        self.all().count() + self.new
    }

    fn all(&self) -> impl Iterator<Item = &Kept> {
        self.list.iter().filter(|k| !k.is_last_cut && self.is_told(&k.what))
    }

    pub(crate) fn is_told(&self, text: &Unplaced) -> bool {
        let is_cut = |a: &Away| a.aside.id == text.id && a.aside.to_paste.is_some();
        let is_back = |(back, _): &(KeptId, _)| *back == text.id;
        !is_of_slip(text) && !self.away.iter().any(is_cut) && !self.put_back.iter().any(is_back)
    }

    pub(crate) fn get(&self, text: acts::KeptId) -> Option<&Unplaced> {
        self.all().find(|k| k.what.id == of_store(text)).map(|k| &k.what)
    }
}

/// How the store is told in what language a text is written.
fn written_as(kind: Kind) -> String {
    if kind == Kind::Org { ORG.to_owned() } else { String::new() }
}
pub(crate) fn kind_written(text: &Unplaced) -> Kind {
    if text.written_as.ends_with(ORG) { Kind::Org } else { Kind::Markdown }
}
const ORG: &str = "(written as Org)";

/// Whatever Tine breaks down over, the words are kept.
fn as_text(head: &str, blocks: &[Arc<Block>], from: Kind, to: Kind) -> String {
    let bare = || [head.into()].into_iter().chain(blocks.iter().map(|b| b.whole_text())).collect::<Vec<_>>().join("\n");
    tried(|| page::set_aside(head, blocks, from, to)).unwrap_or_else(bare)
}

fn of_store(text: acts::KeptId) -> KeptId {
    KeptId(Number { log: text.log, count: text.count })
}

impl<W: Writer> Authority<W> {
    // --- what is to be kept

    pub(crate) fn to_be_kept(&self, belongs_to: String, text: Arc<[u8]>, kind: Kind) -> Unplaced {
        Unplaced { id: self.store.names_kept(), belongs_to, written_as: written_as(kind), text }
    }

    /// All that the page says; `None`: nothing.
    pub(crate) fn page_to_keep(&self, page: &Page) -> Option<Unplaced> {
        let (row, kind) = (page::in_file(page), page.kind());
        let text = || as_text(row[0].text(), &row[1..], kind, kind);
        page::has_words(page).then(|| self.to_be_kept(self.name(page.id), text().into_bytes().into(), kind))
    }

    /// The same of a file, byte by byte.
    pub(crate) fn file_to_keep(&self, path: &FilePath, belongs_to: String, holds: &Arc<[u8]>) -> Option<Unplaced> {
        let kind = page::Kind::of(path.as_str()).unwrap_or(Kind::Markdown);
        let mut stamps = Stamps::of(0);
        let id = PageId(stamps.one());
        let mut read = || Page::of(id, String::new(), kind, page::read(holds, kind, &mut stamps).row);
        let has_words = tried(|| page::has_words(&read())).unwrap_or(true);
        has_words.then(|| self.to_be_kept(belongs_to, holds.clone(), kind))
    }

    /// With each of these pages, whose files must not forget it before.
    pub(crate) fn hands_in(&mut self, text: Unplaced, pages: &[PageId], handed: &mut Handed) {
        let now = self.now();
        let pages: Vec<PageId> = pages.iter().copied().filter(|page| self.sheets.contains_key(page)).collect();
        handed.push((text.id, pages.clone()));
        if pages.is_empty() {
            self.line.kept.push(text);
            self.line.since.get_or_insert(now);
            return;
        }
        for page in pages {
            let sheet = self.sheets.get_mut(&page).expect("just seen");
            sheet.kept.push(text.clone());
            sheet.changed.get_or_insert(now);
            self.count(page);
        }
    }

    /// The act was refused. The log may have failed after the text was written.
    pub(crate) fn is_not_handed_in(&mut self, handed: Handed) {
        for (id, pages) in handed {
            for page in pages {
                self.sheets.get_mut(&page).into_iter().for_each(|s| s.kept.retain(|t| t.id != id));
            }
            self.line.kept.retain(|t| t.id != id);
            self.store.forget(id);
        }
    }

    // --- what is kept

    pub(crate) fn asks_what_is_kept(&mut self) {
        self.kept.asked = Some(self.store.kept());
    }

    pub(crate) fn hear_kept(&mut self, ticket: Ticket, texts: Vec<Kept>) {
        if self.kept.asked != Some(ticket) {
            return;
        }
        (self.kept.list, self.kept.said, self.kept.new) = (texts, self.now(), 0);
        self.kept.is_heard = true;
        self.tell_all_kept();
    }

    /// He hears them now, and whenever they change.
    pub(crate) fn wants_kept(&mut self, sender: Sender) {
        if let Some(one) = self.senders.get(sender) {
            one.hears_kept = true;
            self.tell_kept(sender);
        }
    }

    /// What was cut is on nobody's list: mostly there is nothing to tell.
    fn tell_all_kept(&mut self) {
        let page = |kept: &Kept| (kept.what.id, self.page_called(&kept.what.belongs_to), kept.what.belongs_to.clone());
        let now: Vec<_> = self.kept.all().map(page).collect();
        if std::mem::replace(&mut self.kept.told, now) == self.kept.told {
            return;
        }
        let all: Vec<Sender> = self.senders.iter().filter(|(_, one)| one.hears_kept).map(|(s, _)| s).collect();
        all.into_iter().for_each(|sender| self.tell_kept(sender));
    }

    fn tell_kept(&mut self, sender: Sender) {
        let since = self.now().saturating_sub(self.kept.said);
        let told = |kept: &Kept| KeptText {
            id: acts::KeptId { log: kept.what.id.0.log, count: kept.what.id.0.count },
            page: self.page_called(&kept.what.belongs_to),
            name: kept.what.belongs_to.clone(),
            seconds: (kept.age + since).as_secs(),
            text: String::from_utf8_lossy(&kept.what.text).into_owned(),
        };
        let all = self.kept.all().map(told).collect();
        self.out.news.push((sender, News::Kept(all)));
    }

    /// The page of its own that a name has, also if it leads elsewhere while that page has no file.
    pub(crate) fn page_called(&self, name: &str) -> Option<PageId> {
        match self.directory.page_named(name) {
            Answer::Is(page) => self.directory.whose_own(name).or(page),
            Answer::NotYet => None,
        }
    }

    /// They go along with their pages: whoever has the old name later has nothing to do with them.
    pub(crate) fn kept_follow(&mut self, renamed: &[(String, String)]) {
        let here = self.kept.list.iter_mut().map(|k| &mut k.what);
        let sent = self.line.on_its_way.iter_mut().flat_map(Sent::kept);
        let soon = self.sheets.values_mut().flat_map(|sheet| &mut sheet.kept).chain(&mut self.line.kept);
        for text in here.chain(sent).chain(soon) {
            if let Some((_, new)) = renamed.iter().find(|(old, _)| *old == text.belongs_to) {
                text.belongs_to.clone_from(new);
            }
        }
        self.store.renamed(renamed);
        self.tell_all_kept();
    }

    /// Only at the user's word (D11).
    pub(crate) fn forget(&mut self, text: acts::KeptId) {
        let id = of_store(text);
        self.kept.away.retain(|a| a.aside.id != id);
        self.store.forget(id);
        self.asks_what_is_kept();
    }

    // --- back onto the page

    /// The page this kept text belongs to, if there is one.
    pub(crate) fn page_of_kept(&self, wish: &PutBack) -> Option<PageId> {
        self.page_called(&self.kept.get(wish.text)?.belongs_to)
    }

    /// Its page begins with it, if it never was.
    pub(crate) fn begin_page_of_kept(&mut self, wish: &PutBack) {
        let Some(name) = self.kept.get(wish.text).map(|k| k.belongs_to.clone()) else { return };
        if self.directory.page_named(&name) == Answer::Is(None) {
            self.page_without_file(&name);
        }
    }

    /// The text comes as blocks to the end of its page, and counts as typed here.
    pub(crate) fn put_back(&mut self, back: &PutBack, wish: &Wish) -> Outcome {
        let Some(kept) = self.kept.get(back.text) else { return Outcome::Refused(Reason::NotKept) };
        let Some(page) = self.page_of_kept(back) else { return Outcome::NotHere };
        let text = self.text_for(kept, page);
        let mut add =
            Wish { what: What::Add(Add { page, place: None, text, author: None, sent: None }), ..wish.clone() };
        add.given.stamps = Run::none_of(TYPED_BEFORE);
        self.adds(&add)
    }

    /// In the language of this page.
    pub(crate) fn text_for(&self, kept: &Unplaced, page: PageId) -> String {
        let (from, to) = (kind_written(kept), self.pages.get(page).map_or(Kind::Markdown, |page| page.kind()));
        let text = String::from_utf8_lossy(&kept.text);
        if from == to { text.into_owned() } else { page::set_aside_in_kind(&text, from, to) }
    }

    pub(crate) fn adds(&self, add: &Wish) -> Outcome {
        let home = |page: &Page| self.file_to_be(page);
        act(
            World {
                pages: &self.pages,
                directory: Some(&self.directory),
                settings: &self.settings,
                stamps: Some(&self.typed_before),
                uses: None,
                gone: None,
                shut: &[],
                home: Some(&home),
            },
            add,
        )
    }

    // --- blocks that go off the pages and are kept, and come back

    /// Before the act is handed in or accepted: what it takes off the pages goes with it.
    pub(crate) fn sets_aside(&mut self, waiting: &Waiting, done: &mut Done) {
        let shows = self.senders.shows(waiting.sender);
        done.goes = match &waiting.wish.what {
            What::Cut(cut) => self.what_is_cut(cut.page, &done.edited.edit).into_iter().map(Arc::new).collect(),
            What::OfCore(OfCore::Undo(which)) => self.steps.asides(&Way::Undo, which, shows),
            What::OfCore(OfCore::Redo(which)) => self.steps.asides(&Way::Redo, which, shows),
            _ => return,
        };
        let pages = done.after.rewritten(&self.pages);
        let is_away = |aside: &Aside| self.kept.away.iter().any(|a| a.aside.id == aside.id);
        done.goes.retain(|aside| !is_away(aside) && aside.stands_on(&done.after).is_none());
        if pages.is_empty() {
            done.goes.clear(); // of a cut done again nothing is left to take: it went with the page, and is kept with that
        }
        for aside in &done.goes {
            let name = pages.first().map_or(String::new(), |page| self.name(*page));
            let text = Unplaced {
                id: aside.id,
                belongs_to: name,
                written_as: written_as(aside.kind),
                text: aside.text.clone(),
            };
            self.hands_in(text, &pages, &mut done.handed);
        }
    }

    /// Just those blocks that this edit takes away, in the language of the first.
    fn what_is_cut(&self, page: PageId, edit: &Edit) -> Option<Aside> {
        let mut parts: Vec<(Kind, Vec<Arc<Block>>)> = vec![];
        for change in &edit.0 {
            let Change::Remove { page, blocks } = change else { continue };
            let Some(from) = self.pages.get(*page) else { continue };
            let goes: HashSet<BlockId> = blocks.iter().copied().collect();
            parts.push((from.kind(), from.blocks().filter(|b| goes.contains(&b.id)).cloned().collect()));
        }
        let kind = parts.first()?.0;
        let text = |to| parts.iter().map(|(from, blocks)| as_text("", blocks, *from, to)).collect::<String>();
        let (kept, to_paste) = (text(kind).into_bytes().into(), Some(text(Kind::Markdown)));
        let blocks = parts.into_iter().flat_map(|(_, blocks)| blocks).collect();
        Some(Aside { id: self.store.names_kept(), text: kept, kind, to_paste, page, blocks })
    }

    /// The act is accepted. Answers with all kept texts that went or came back by it: they hang on its step.
    pub(crate) fn are_set_aside(
        &mut self,
        what: &What,
        edit: &Edit,
        goes: Vec<Arc<Aside>>,
        touched: &[PageId],
    ) -> Vec<Arc<Aside>> {
        let mut all = self.come_back(touched);
        if let What::Cut(_) = what {
            // the clipboard has something else now; the next entry has both, what went and that nobody needs the others
            let kept = &mut self.kept;
            let older = kept.away.extract_if(.., |a| a.aside.to_paste.is_some()).map(|a| a.aside.id);
            let of_before = kept.list.iter().filter(|k| k.is_last_cut).map(|k| k.what.id);
            kept.put_back.extend(older.chain(of_before).map(|id| (id, touched.to_vec())));
            (kept.last_cut, kept.is_replaced) = (goes.first().map(|aside| aside.id), goes.is_empty());
        }
        for aside in goes {
            self.kept.put_back.retain(|(id, _)| *id != aside.id);
            self.kept.away.push(Away { aside: aside.clone(), pages: touched.to_vec() });
            all.push(aside);
        }
        if let What::OfCore(OfCore::PutBack(back)) = what {
            all.extend(self.is_put_back(back.text, edit).map(Arc::new));
        }
        self.tell_all_kept();
        all
    }

    /// The page has gone, and this is what it said. Its blocks may come back one by one.
    pub(crate) fn is_kept_whole(&mut self, text: Unplaced, page: &Page) {
        let blocks = page.row().iter().filter(|b| b.is_here() && (b.id != page.head().id || !b.says_nothing()));
        let (kind, blocks) = (kind_written(&text), blocks.cloned().collect());
        let aside = Aside { id: text.id, text: text.text, kind, to_paste: None, page: page.id, blocks };
        self.kept.away.push(Away { aside: Arc::new(aside), pages: vec![page.id] });
    }

    /// Those that stand again on these pages, whoever did it.
    pub(crate) fn come_back(&mut self, touched: &[PageId]) -> Vec<Arc<Aside>> {
        let KeptTexts { away, put_back, .. } = &mut self.kept;
        let mut all = vec![];
        away.retain(|a| {
            let may_be = a.pages.iter().any(|page| touched.contains(page));
            let Some(on) = Some(&a.aside).filter(|_| may_be).and_then(|a| a.stands_on(&self.pages)) else {
                return true;
            };
            put_back.push((a.aside.id, on));
            all.push(a.aside.clone());
            false
        });
        all
    }

    /// The blocks that the edit has made of it say from now on what it says.
    fn is_put_back(&mut self, text: acts::KeptId, edit: &Edit) -> Option<Aside> {
        let kept = self.kept.get(text)?.clone();
        let made = edit.0.iter().flat_map(|change| match change {
            Change::Put { place, blocks } => blocks.iter().map(|b| (place.page, b.id)).collect(),
            Change::Type { spot, .. } => vec![(spot.page, spot.block)],
            _ => vec![],
        });
        let made: Vec<(PageId, BlockId)> = made.collect();
        let page = made.first()?.0;
        let ids: HashSet<BlockId> = made.into_iter().map(|(_, block)| block).collect();
        let blocks = self.pages.get(page)?.row().iter().filter(|b| ids.contains(&b.id)).cloned().collect();
        let aside =
            Aside { id: kept.id, text: kept.text.clone(), kind: kind_written(&kept), to_paste: None, page, blocks };
        self.kept.away.retain(|a| a.aside.id != aside.id);
        self.kept.put_back.push((aside.id, vec![page]));
        Some(aside)
    }

    // --- the last cut

    /// What was cut can't be pasted any more: now references to it lead nowhere (chapter 04). Of a cut this is said before it is
    /// wished for.
    pub(crate) fn clipboard_is_replaced(&mut self) {
        if std::mem::replace(&mut self.kept.is_replaced, true) {
            return;
        }
        let last = self.kept.last_cut;
        let Some(cut) = self.kept.away.iter().find(|a| Some(a.aside.id) == last).map(|a| a.aside.clone()) else {
            return;
        };
        let ids = cut.blocks.iter().filter_map(|block| page::meaning(block, cut.kind).id());
        let told = links_left(&self.directory, ids);
        self.tell_all_of(told.into_iter().collect(), self.steps.that_took(cut.id));
    }

    /// Is this cut, done again, on the clipboard still?
    pub(crate) fn can_be_pasted(&self, cut: &[Arc<Aside>]) -> bool {
        !self.kept.is_replaced && cut.iter().any(|aside| Some(aside.id) == self.kept.last_cut)
    }

    /// Tine has ended with a cut that was pasted nowhere. Told to who is there when all pages are read.
    pub(crate) fn tells_of_the_cut_before(&mut self) {
        let has_window = || self.senders.iter().any(|(_, one)| one.is_window);
        if self.kept.is_cut_told || !self.kept.is_heard || self.is_reading() || !has_window() {
            return;
        }
        self.kept.is_cut_told = true;
        let Answer::Is(Some(text)) = self.last_cut() else { return };
        let mut stamps = Stamps::of(0);
        let read = || page::read(text.as_bytes(), Kind::Markdown, &mut stamps).row;
        let Some(cut) = tried(read) else { return };
        let ids = cut[1..].iter().filter_map(|block| page::meaning(block, Kind::Markdown).id());
        let told = links_left(&self.directory, ids);
        self.tell_all(told.into_iter().collect());
    }

    /// Of the run before this one, unless something else was cut or copied since. `NotYet`: the store has not said it.
    pub fn last_cut(&self) -> Answer<Option<String>> {
        let is_over = self.kept.is_replaced || self.kept.last_cut.is_some();
        if !self.kept.is_heard && !is_over {
            return Answer::NotYet;
        }
        let last = self.kept.list.iter().rfind(|k| k.is_last_cut && !is_over);
        Answer::Is(last.map(|k| String::from_utf8_lossy(&k.what.text).into_owned()))
    }

    /// It is not to come back at the next start, as all kept texts of this page, or of all, have been emptied.
    pub(crate) fn forgets_the_cut_of(&mut self, name: Option<&str>) {
        let is_of = |page: &PageId| name.is_none_or(|name| self.directory.name_of(*page) == Some(name));
        self.kept.away.retain(|a| !a.pages.first().is_some_and(is_of));
    }

    /// Tine is closed in good order: nobody is told of the last cut when he comes back, but he can paste it still, unless
    /// something else is on the clipboard. `false`: it is on its way into the log.
    pub(crate) fn hands_on_the_cut(&mut self) -> bool {
        if self.kept.handing_on.is_some() {
            return false;
        }
        let last = self.kept.last_cut;
        let last = self.kept.away.iter().find(|a| Some(a.aside.id) == last);
        if self.kept.is_replaced {
            let id = last.map(|a| a.aside.id);
            let of_before = self.kept.list.iter().filter(|k| k.is_last_cut).map(|k| k.what.id);
            id.into_iter().chain(of_before).for_each(|id| _ = self.store.forget(id));
        } else if let Some(Away { aside, pages }) = last {
            let text = aside.to_paste.clone().unwrap_or_default().into_bytes().into();
            let name = pages.first().map_or(String::new(), |page| self.name(*page));
            let text = self.to_be_kept(name, text, Kind::Markdown);
            self.kept.handing_on = Some(self.store.keep_last_cut(text));
            return false;
        }
        true
    }

    /// If it could not be flushed, it stays as it was after the cut, and is told at the next start.
    pub(crate) fn cut_is_handed_on(&mut self, ticket: Ticket, is_flushed: bool) {
        if self.kept.handing_on.take_if(|t| *t == ticket).is_some()
            && let Some(id) = self.kept.last_cut.take()
        {
            self.kept.away.retain(|a| a.aside.id != id);
            if is_flushed {
                self.store.forget(id);
            }
        }
    }

    /// Dying before this, it stands in both places.
    pub(crate) fn forget_what_is_back(&mut self) {
        if self.kept.put_back.is_empty() {
            return;
        }
        let mut waiting = std::mem::take(&mut self.kept.put_back);
        let is_needed = |id: &KeptId, pages: &[PageId]| {
            pages.iter().any(|page| self.owing.contains(page)) || self.to_keep().any(|text| text.id == *id)
        };
        let over: Vec<_> = waiting.extract_if(.., |(id, pages)| !is_needed(id, pages)).collect();
        self.kept.put_back = waiting;
        if over.is_empty() {
            return;
        }
        for (id, _) in over {
            self.store.forget(id);
            self.kept.list.retain(|k| k.what.id != id);
        }
        self.asks_what_is_kept();
    }
}
