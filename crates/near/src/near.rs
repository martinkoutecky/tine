use crate::cursor::{Came, Cursor, Picked};
use crate::find::Finding;
use crate::held::{About, Held};
use crate::left::{Awaited, page_with_blocks};
use crate::nested::{JustGone, Section};
use crate::rows::{Line, Look, Sayings, above};
use crate::utf16::{OnScreen, Said};
use crate::{
    Arrow, Begun, Brought, Caret, Child, Children, CodeHere, Copied, Done, Embed, Part, PasteAs, Pastes, Planned, Row,
    Rows, SectionPage, Shape, Shown, Stamped, Submission, Waiting, Waypoint,
};
use acts::{
    Accepted, Answers, Clip, Cursor as Left, Expects, Given, Hears, Hello, LARGEST_PASTE, Leave, MayChange, News,
    OfCore, Outcome, PageNews, Paste, PasteAt, Reason, Refused, Retitle, Seen, Sender, Step, Told, Type, Waits, What,
    Who, Wish, behind_links,
};
use page::{
    By, DateKind, Direction, GivenId, Mark, Moment, Pasted, Print, Settings, Slot, Source, meaning, own_name, print_of,
    print_of_page, title_of,
};
use rules::{Block, BlockId, Letters, PageId, Pages, Run, Spot, Stamp, Stamps, Stand};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// More than the link to a file has letters: twice its way, which no system lets grow over 4,096 bytes, each written with three.
const A_LINK: u32 = 1 << 15;
/// For an act that can't be done here yet.
const USUAL: u32 = 1 << 12;

/// Accepted state + unanswered wishes = what is shown (W1).
pub struct Near {
    me: Sender,
    pub(crate) stamps: Stamps,
    pub(crate) held: Held,
    pub(crate) sections: BTreeMap<u32, Section>,
    pub(crate) sayings: Sayings,
    pub(crate) cursor: Option<Cursor>,
    picked: Option<Picked>,
    /// What its page was called when the cursor came into a block that may say so, and the title it had.
    called: HashMap<BlockId, (String, Option<String>)>,
    /// The title of a page that another page has, and what it was called before: links and file still say so, and follow the next
    /// one.
    unfollowed: HashMap<PageId, (String, String)>,
    /// Where it was last, or the blocks that an act left selected, for while there is none (C14).
    pub(crate) was: Left,
    /// Where blocks were selected when an act was done on them, by the first of them; and where the last act was done.
    pub(crate) chosen_in: HashMap<BlockId, u32>,
    pub(crate) acted_in: Option<u32>,
    pub(crate) awaited: Option<Awaited>,
    /// Where the cursor was in an embed when something was done to the block that holds it: the core was told only that block.
    /// `None`: the embed has gone since, as with a deletion, and an Undo may make another.
    pub(crate) inside: HashMap<BlockId, (Option<u32>, Spot)>,
    /// An Undo has brought this block back, and the cursor was there in what it embeds: to be put there when that is seen.
    pub(crate) comes_back: Option<(BlockId, Spot)>,
    /// What an embed showed that has just gone with the cursor in it: an Undo is to bring all back in one go, and the next letter
    /// may come right behind it. Until something else is done.
    pub(crate) just_gone: Option<JustGone>,
    pub(crate) composing: Option<Composing>,
    /// Where that is what an embed on the screen names, a page or a block of one; `None`: nowhere.
    pub(crate) sources: HashMap<Source, Option<(PageId, Option<BlockId>)>>,
    /// Rows under which somebody else puts sections (`put_under`).
    pub(crate) put: HashSet<(u32, BlockId)>,
    /// Those of which that is not known yet, and those that were asked for.
    pub(crate) sought: HashSet<Source>,
    pub(crate) asked: HashSet<Source>,
    /// As last told.
    pub(crate) embeds: Vec<Embed>,
    pub(crate) finding: Finding,
    /// Rows that read already as they were typed; what the page says of them is to be looked at.
    pub(crate) touched: HashSet<BlockId>,
    pub(crate) rows_made: usize,
    last_number: u64,
    pub(crate) last_section: u32,
}

/// The row that is left alone (W4).
pub(crate) struct Composing {
    pub(crate) section: u32,
    pub(crate) said: Arc<Said>,
}

impl Near {
    pub fn new(hello: Hello) -> Self {
        Near {
            me: hello.sender,
            stamps: Stamps::of(hello.writer),
            held: Held::new(hello.settings),
            sections: BTreeMap::new(),
            sayings: Sayings::default(),
            cursor: None,
            picked: None,
            called: HashMap::new(),
            unfollowed: HashMap::new(),
            was: Left::Stays,
            chosen_in: HashMap::new(),
            acted_in: None,
            awaited: None,
            inside: HashMap::new(),
            comes_back: None,
            just_gone: None,
            composing: None,
            sources: HashMap::new(),
            put: HashSet::new(),
            sought: HashSet::new(),
            asked: HashSet::new(),
            embeds: vec![],
            finding: Finding::default(),
            touched: HashSet::new(),
            rows_made: 0,
            last_number: 0,
            last_section: 0,
        }
    }

    /// Shows a page in a new section; returns its number. A page that is held already has its rows at once, else they come
    /// once `News::Page` was heard.
    pub fn show(&mut self, page: PageId) -> u32 {
        self.show_part(page, Look::default())
    }
    /// The same, of one block with what is under it (W3). If the block goes to another page, the section goes along.
    pub fn show_block(&mut self, page: PageId, block: BlockId) -> u32 {
        self.show_part(page, Look { root: Some(block), ..Look::default() })
    }
    /// The same, folded if the page has it so.
    pub fn show_as_there(&mut self, page: PageId, block: BlockId) -> u32 {
        self.show_part(page, Look { root: Some(block), keeps_fold: true, ..Look::default() })
    }
    /// The same if only a `Waypoint` from before a restart is known. `SectionPage::root_is_gone` says that it was not found.
    pub fn show_sought(&mut self, page: PageId, nth: usize, print: Print, id: Option<GivenId>) -> u32 {
        self.show_part(page, Look { sought: Some((nth, print, id)), ..Look::default() })
    }
    /// Of one block its words alone, to write in a cell of a table.
    pub fn show_words(&mut self, page: PageId, block: BlockId) -> u32 {
        if !self.sections.values().any(|s| s.look.is_words && s.look.root == Some(block)) {
            self.sayings.begins_words(block);
        }
        self.show_part(page, Look { root: Some(block), is_words: true, ..Look::default() })
    }
    fn show_part(&mut self, page: PageId, look: Look) -> u32 {
        let number = self.new_section(Section {
            page,
            left: vec![],
            look,
            lines: vec![],
            holder: None,
            stands: true,
            made: None,
        });
        self.redraw();
        self.embeds_anew();
        number
    }
    /// With all embeds in it. If the cursor is there, that has to `go` before.
    pub fn hide(&mut self, section: u32) {
        self.hide_all(&[section]);
    }
    /// Hides several sections in one go, letting go of unneeded pages once.
    pub fn hide_all(&mut self, sections: &[u32]) {
        let mut gone = Vec::new();
        for &section in sections {
            self.anew(section);
            gone.extend(self.sections.keys().copied().filter(|n| self.stands_in(*n, section)));
        }
        if gone.is_empty() {
            return;
        }
        let gone_set: HashSet<u32> = gone.iter().copied().collect();
        self.sections.retain(|n, _| !gone_set.contains(n));
        self.put.retain(|(n, _)| !gone_set.contains(n));
        if let Some(cursor) = self.cursor.take_if(|c| gone_set.contains(&c.section)) {
            self.was = Left::At(cursor.spot);
        }
        self.composing.take_if(|c| gone_set.contains(&c.section));
        self.chosen_in.retain(|_, n| !gone_set.contains(n));
        self.inside.retain(|_, (n, _)| n.is_none_or(|n| !gone_set.contains(&n)));
        self.finding.without(&gone);
    }
    /// The pages the core is to be asked to `listen` for, in place of those before. Ask again whenever something was wished, heard,
    /// shown or hidden. All others are let go here and nowhere else: the core sends a page only to who did not follow it before,
    /// so one that was let go without its knowledge would never come again.
    pub fn follows(&mut self) -> Vec<PageId> {
        let pages = self.pages();
        self.let_go(&pages);
        pages
    }
    /// Those shown, and those with something unanswered. What was shown first comes first, and so does today: each is drawn
    /// when it comes, and an older day alone in the window would be seen before it.
    pub fn pages(&self) -> Vec<PageId> {
        let shown = self.sections.values().flat_map(|s| s.left.iter().copied().chain([s.page]));
        let cursor = self.cursor.iter().map(|c| c.spot.page);
        let cursor = cursor.chain(self.just_gone.iter().flat_map(|gone| gone.pages.iter().copied()));
        let wished = self.held.unanswered().flat_map(|w| w.wish.what.pages());
        let mut named = HashSet::new();
        shown.chain(cursor).chain(wished).filter(|page| named.insert(*page)).collect()
    }

    /// Everything the core says may come here. It changes nothing for `InFiles`, `Next`, `YourLast`, `Renamed`, `Unsaved` and
    /// `Kept`.
    pub fn hear(&mut self, news: News) -> Shown {
        let mut shown = Shown::default();
        let mut undone = self.undone_by(&news);
        let mut before = None;
        match news {
            News::Page(news) => self.hear_page(news),
            News::Accepted(mut news) => {
                if let Left::At(spot) = news.cursor
                    && self.my_number(news.answers).is_some()
                {
                    let block = spot.block;
                    shown.behind =
                        Some(Stamped { section: 0, block, spot, letters: None, is_before: false, waited: None });
                }
                if undone.as_ref().is_some_and(|u| u.is_late) {
                    news.cursor = Left::Stays; // he writes elsewhere by now (W6)
                }
                let left = news.cursor.clone();
                let left_on = self.hear_accepted(news, &mut shown);
                if let Some(undone) = &mut undone {
                    self.awaited = None;
                    if let Left::At(spot) = &left {
                        let spot = *spot;
                        self.goes_back_inside(spot);
                    }
                    undone.left = left_on.filter(|_| !undone.is_late).map(|page| match left {
                        Left::Selects { blocks, .. } => Left::Selects { page, blocks },
                        _ => left,
                    });
                }
                undone.iter().for_each(|u| self.leaves_folded(u));
            }
            News::Refused(Refused { answers, reason }) => {
                if let Some(number) = self.my_number(answers) {
                    let wish = self.held.unanswered().find(|s| s.number == number).map(|s| &s.wish.what);
                    if let Some(What::Retitle(Retitle { page, .. })) = wish
                        && let Reason::TitleIsTaken { name, old, .. } = &reason
                    {
                        self.unfollowed.insert(*page, (name.clone(), old.clone()));
                    }
                    self.held.accept(|_| {}, Some(number));
                    if reason == Reason::CalledOff {
                        shown.called_off.push(number);
                    }
                    shown.refused.push(reason);
                    shown.refused_by = Some(number);
                }
            }
            News::Stands { page, read_only } => {
                if let Some(about) = self.held.about.get_mut(&page) {
                    about.read_only = read_only;
                }
            }
            News::Waits(Waits { answers, on }) => {
                if let Some(number) = self.my_number(answers) {
                    self.held.goes_on(number, on);
                }
            }
            News::Settings(settings) => {
                self.finding.forget();
                let had = std::mem::replace(&mut self.held.settings, *settings);
                let now = &self.held.settings;
                before = Some(had).filter(|had| had.macros != now.macros || had.properties != now.properties);
            }
            News::BlockIs { id, at } => {
                self.sources.insert(Source::Block(id), at.map(|(page, block)| (page, Some(block))));
            }
            News::Named { name, page } => {
                self.sources.insert(Source::Page(name), Some((page, None)));
            }
            News::InFiles { .. }
            | News::Next { .. }
            | News::Pressed { .. }
            | News::YourLast { .. }
            | News::Renamed { .. }
            | News::StepsGone(_)
            | News::Unsaved(_)
            | News::Kept(_)
            | News::Backups(_)
            | News::Shelves(_)
            | News::Slip { .. }
            | News::WouldDelete { .. }
            | News::WouldRestore { .. }
            | News::RestoreCut(_)
            | News::FirstCopy(_)
            | News::OldTexts { .. }
            | News::OldText { .. }
            | News::Emptied { .. }
            | News::WordsWent(_)
            | News::Trash(_)
            | News::FileStays { .. }
            | News::FromTrash { .. } => {}
        }
        let answers_stand = undone.is_none();
        let undone = undone.or_else(|| self.comes_back(&mut shown));
        let mut shown = self.draw(shown);
        shown.settled = self.settled();
        if let Some(had) = before {
            shown.rows.extend(self.look_different(&had));
        }
        match undone {
            Some(undone) => self.shows_undone(undone, answers_stand, shown),
            None => shown,
        }
    }

    /// Rows that say the same as with those settings, and yet look different: they have macros of the user's, or links in values.
    fn look_different(&self, had: &Settings) -> Vec<Rows> {
        let is_other = |said: &Arc<Said>| said.marks(had) != said.marks(&self.held.settings);
        let mut again = Vec::new();
        for (number, section) in self.sections.iter().filter(|(_, s)| s.holder.is_none()) {
            let lines = section
                .lines
                .iter()
                .enumerate()
                .filter(|(_, line)| self.said(line.section, line.block).is_some_and(is_other));
            again.extend(lines.map(|(at, line)| Rows { section: *number, at, gone: 1, rows: vec![line.row()] }));
        }
        again
    }

    /// Titles that are not the other page's any more; what is still being written may be left as a name later.
    fn settled(&mut self) -> Vec<PageId> {
        let (held, called) = (&self.held, &self.called);
        let is_other = |page: PageId, taken: &str| held.shown.get(page).is_some_and(|p| own_name(p) != taken);
        let settled =
            self.unfollowed.iter().filter(|(page, (taken, _))| is_other(**page, taken)).map(|(page, _)| *page);
        let settled = settled.collect::<Vec<_>>();
        self.unfollowed
            .retain(|page, (taken, _)| !settled.contains(page) || called.values().any(|(name, _)| name == taken));
        settled
    }

    fn hear_page(&mut self, news: PageNews) {
        let id = news.page.id;
        let empty = self.held.about.get(&id).map_or_else(|| self.stamps.block(), |a| a.empty);
        self.held.about.insert(id, About { read_only: news.read_only, unread: news.unread, empty });
        self.held.accept(|pages| pages.put(news.page), None);
    }

    /// The page on which it leaves the cursor, if that is not shown.
    fn hear_accepted(&mut self, news: Accepted, shown: &mut Shown) -> Option<PageId> {
        let number = self.my_number(news.answers);
        let is_empty = news.edit.0.is_empty();
        // what an Undo tells is of no step that a notice could take back
        let wish = number.and_then(|n| self.held.unanswered().find(|s| s.number == n)).map(|s| &s.wish.what);
        let is_undo = matches!(wish, Some(What::OfCore(acts::OfCore::Undo(_))));
        let is_awaited = number.is_some_and(|number| self.awaits_files_at_the_cursor(number));
        let change = |pages: &mut Pages| {
            *pages = rules::apply(pages, &news.edit);
            news.whole.into_iter().for_each(|p| pages.put(p));
        };
        let stood = self.cursor_page();
        let on = page_with_blocks(&news.edit);
        let waited = self.held.accept(change, number);
        let mut left_on = None;
        if waited || is_awaited {
            left_on = self.leaves_cursor(news.cursor, stood, on, shown);
            self.tells_unseen(left_on, &news.edit, shown);
        }
        // what answers another window or a command is told there; but the box for captures goes with what it has filed
        let is_ours = number.is_some() || news.told.iter().any(|told| matches!(told, Told::Captured { .. }));
        let is_for_all = news.told.iter().any(|told| told.hears() == Hears::Windows);
        if is_ours || is_for_all || news.answers == Answers::Nobody {
            shown.told = news.told;
            // what is said later of a step says of which
            shown.step = (is_ours && !is_empty && !is_undo).then_some(Step(news.revision)).or(news.because_of);
        }
        left_on
    }

    /// The cursor still stands where it was when files were put in by this wish. (Whoever writes elsewhere by now goes on there.)
    fn awaits_files_at_the_cursor(&self, number: u64) -> bool {
        let wish = self.held.unanswered().find(|s| s.number == number).map(|s| &s.wish);
        let Some(Wish { what: What::Attach(_), given: Given { cursor: Left::At(was), links, .. }, .. }) = wish else {
            return false;
        };
        self.cursor.is_some_and(|c| self.is_same_place(c.spot, *was, links))
    }

    pub(crate) fn my_number(&self, answers: Answers) -> Option<u64> {
        match answers {
            Answers::Wish { sender, number } if sender == self.me => Some(number),
            _ => None,
        }
    }

    /// The part `at.at..to` of a row's text, as last drawn, is exchanged for `text`; the cursor then stands behind it. To
    /// be told before the letters are drawn: `Shown` holds what will differ from the screen with them on it. `pressed`: see
    /// `Given`.
    pub fn typed(
        &mut self,
        at: Caret,
        to: usize,
        text: &str,
        composition: Option<u32>,
        pressed: u32,
        now: Moment,
    ) -> Done {
        let Some((page, said)) = self.drawn(at.section, at.block) else { return self.nothing() };
        (self.comes_back, self.just_gone) = (None, None);
        let gap = said.gap(at.place());
        let behind = self.behind(at, &said);
        let part = at.place()..OnScreen::of(to);
        let meant = self.meant(at, &said, part.clone());
        self.picked = None;
        let text = match text {
            "" => String::new(),
            _ => [if gap.behind_sign { " " } else { "" }, text, if gap.before_own { "\n" } else { "" }].concat(),
        };
        let spot = Spot { page, block: at.block, behind };
        let instead_of = self.these(spot, &meant);
        let known = self.held.known_as(spot);
        let was = self.place(None, &[]);
        let mut submit = self.moved(Some((at.section, spot, at.block)), now);
        let what = What::Type(Type { spot: known, text: text.clone(), instead_of });
        let given =
            Given { cursor: was, composition, pressed: Some(pressed), ..self.given(&what, Some(at.section), now) };
        let wish = Wish {
            what,
            given,
            from: Who::Me,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        };
        let typed = text.len().saturating_sub(usize::from(gap.before_own));
        let last = typed.checked_sub(1).map(|n| wish.given.stamps.first.plus(n as u32));
        let run = Run::new(wish.given.stamps.first, text.len() as u32); // more may be given than are typed
        if said.is_words && !text.is_empty() {
            self.sayings.types_words(at.block, run);
        }
        self.on_screen(at, said.typed(&gap, run, &text, said.letters(part)));

        let mut shown = Shown::default();
        submit.extend(self.submit(wish, &mut shown));
        // By the same name as the letter: only here may it stand in this row.
        let behind = last.or(behind);
        self.set_cursor(at.section, at.block, if last.is_some() { Spot { behind, ..known } } else { spot });
        if let Some(cursor) = &mut self.cursor {
            cursor.came.wrote = true;
        }
        Done { submit, shown: self.draw(shown) }
    }

    /// The letters of a part of the row, for what is done to them: if it is what is selected, those that were there when it was.
    fn meant(&self, at: Caret, said: &Said, part: Range<OnScreen>) -> Vec<Run> {
        let letters = said.letters(part.clone());
        let is_its_row = |c: &Cursor| (c.section, c.row) == (at.section, at.block);
        let picked = self.picked.as_ref().filter(|_| self.cursor.as_ref().is_some_and(is_its_row));
        match picked.filter(|p| said.place_of(&p.runs) == Some(part)) {
            Some(picked) => picked.of(&letters),
            None => letters,
        }
    }

    /// Letters of the row in which the spot is, for a wish.
    pub(crate) fn these(&self, spot: Spot, runs: &[Run]) -> Option<Letters> {
        let last = runs.last()?;
        let Spot { page, block, .. } = self.held.known_as(Spot { behind: Some(last.last()), ..spot });
        Some(Letters { page, block, runs: runs.to_vec() })
    }

    /// What was copied goes to the clipboard so: the text of these blocks with all that stands under them, and which they are.
    /// `None`: none of them stands on the page any more, though a row may still show it to the cursor (W5).
    pub fn copied(&self, section: u32, blocks: &[BlockId]) -> Option<Copied> {
        let page = self.held.shown.get(self.sections.get(&section)?.page)?;
        let mut roots: Vec<usize> = Vec::new();
        let mut all: Vec<usize> = blocks.iter().filter_map(|b| page.position(*b)).collect();
        all.sort_unstable();
        for position in all {
            if roots.last().is_none_or(|r| position >= page.end_of(*r)) {
                roots.push(position);
            }
        }
        let along = roots.iter().flat_map(|r| &page.row()[*r..page.end_of(*r)]).filter(|b| b.is_here());
        let clip = Clip { page: page.id, blocks: along.map(|b| b.id).collect(), is_mine: true };
        (!clip.blocks.is_empty()).then(|| Copied { text: page::copied(page, &roots), clip })
    }

    /// What is pasted in a row, in place of the letters up to `to`: letters to be `typed`, or a wish.
    pub fn pasted(&self, at: Caret, to: usize, brought: Brought) -> Option<Pastes> {
        let (page, said) = self.drawn(at.section, at.block)?;
        let is_plain = said.is_words
            || brought.how == PasteAs::Plain
            || meaning(&said.block, said.kind).is_in_code(said.in_block_at(at.place()));
        let is_letters = brought.text.len() <= LARGEST_PASTE; // more is refused where any paste is
        if is_plain && is_letters {
            return Some(Pastes::Letters(page::with_plain_ends(&brought.text)));
        }
        let over = said.words(at.place().min(OnScreen::of(to))..OnScreen::of(to));
        if let Some(link) = page::pasted_over(over, &brought.text, brought.how == PasteAs::Link, said.kind) {
            return Some(Pastes::Letters(link));
        }
        let text = brought.formed(said.kind);
        if is_letters
            && let Pasted::Words(words) = page::pasted(&text, said.kind)
            && !(said.block.text().is_empty() && page::is_only_properties(&words))
        {
            return (!words.is_empty()).then_some(Pastes::Letters(words));
        }
        let spot = Spot { page, block: at.block, behind: self.behind(at, &said) };
        let instead_of = self.these(spot, &self.meant(at, &said, at.place()..OnScreen::of(to)));
        let at = PasteAt::Spot(self.held.known_as(spot));
        Some(Pastes::Wish(What::Paste(Paste { at, text, instead_of, clip: brought.clip, is_plain: false })))
    }

    /// What is pasted where blocks are selected.
    pub fn pasted_behind(&self, section: u32, blocks: &[BlockId], brought: Brought) -> Option<What> {
        let page = self.held.shown.get(self.sections.get(&section)?.page)?;
        let at = PasteAt::Blocks { page: page.id, blocks: blocks.to_vec() };
        let text = brought.formed(page.kind());
        Some(What::Paste(Paste { at, text, instead_of: None, clip: brought.clip, is_plain: false }))
    }

    /// How one refers to these blocks from elsewhere, or shows them `whole` there; of several each is a block when it is
    /// pasted. `None`: one has no `id::` yet.
    pub fn references(&self, section: u32, blocks: &[BlockId], whole: bool) -> Option<String> {
        let all: Vec<String> = self.ids(section, blocks)?.iter().map(|id| id.reference(whole)).collect();
        Some(if let [one] = &all[..] { one.clone() } else { format!("- {}", all.join("\n- ")) })
    }

    /// The `id::` of each of these blocks. `None`: one has none yet.
    pub fn ids(&self, section: u32, blocks: &[BlockId]) -> Option<Vec<GivenId>> {
        let page = self.held.shown.get(self.sections.get(&section)?.page)?;
        let kind = page.kind();
        blocks.iter().map(|b| meaning(page.block(*b)?, kind).id()).collect()
    }

    /// The row reads like this on the screen, before anything is drawn.
    fn on_screen(&mut self, at: Caret, said: Said) {
        self.touched.insert(at.block);
        let said = Arc::new(said);
        for around in self.sections.keys().copied().filter(|n| self.stands_in(at.section, *n)).collect::<Vec<_>>() {
            let lines = self.sections.get_mut(&around).map(|s| &mut s.lines);
            let is_it = |l: &&mut Line| (l.section, l.block) == (at.section, at.block);
            if let Some(line) = lines.and_then(|l| l.iter_mut().find(is_it)) {
                line.text = said.text.clone();
            }
        }
        match &mut self.composing {
            Some(row) if (row.section, row.said.block.id) == (at.section, at.block) => row.said = said,
            _ => self.sayings.set(said),
        }
    }

    /// The row's text on the screen is this, whichever event told of it, or none (W4). If it differs from what was last
    /// drawn or submitted there, that is one more wish.
    pub fn reads(&mut self, row: Caret, text: &str, composition: Option<u32>, pressed: u32, now: Moment) -> Done {
        let Some((_, said)) = self.drawn(row.section, row.block) else { return self.nothing() };
        match said.difference(text) {
            Some((Range { start, end }, new)) => {
                self.typed(row.moved(start), end.units(), new, composition, pressed, now)
            }
            None => self.nothing(),
        }
    }

    /// Everything that is not letters. Its targets are those the user saw (W2). `selected`: the blocks that are, where no
    /// cursor is; `section`: the one in which the targets were seen, for an act stays in it (C15). What is refused here is
    /// not sent.
    pub fn wish(
        &mut self,
        what: What,
        expects: Expects,
        section: Option<u32>,
        selected: &[BlockId],
        now: Moment,
    ) -> Done {
        let mut shown = Shown::default();
        self.comes_back = None;
        self.just_gone.take_if(|_| !matches!(what, What::OfCore(OfCore::Undo(_) | OfCore::Redo(_))));
        // what is done to an embed is done as with the cursor in the block that holds it: the core knows of no embeds
        let holder = section.and_then(|n| Some((n, self.holds_cursor(n)?)));
        let place = holder.and_then(|(n, block)| {
            let spot = Spot { page: self.sections.get(&n)?.page, block, behind: None };
            Some(Left::At(self.held.known_as(spot)))
        });
        if let (Some((_, block)), Some(cursor)) = (holder, self.cursor) {
            self.inside.insert(block, (Some(cursor.section), cursor.spot));
        }
        let is_in_it = holder.is_none();
        self.acted_in = section.or(self.acted_in);
        if let (Some(section), [first, ..]) = (section, selected) {
            self.chosen_in.insert(*first, section);
        }
        let before = self.cursor.map(|c| Came { wrote: c.came.wrote || is_in_it, ..c.came });
        let cursor = place.unwrap_or_else(|| self.place(section, selected));
        let folds = matches!(&what, What::Fold(f) if holder.is_some_and(|h| f.shut.contains(&h.1)));
        if let What::Fold(fold) = &what {
            fold.shut.iter().for_each(|block| self.folded_by_hand(fold.page, *block));
        }
        let given = Given { cursor, ..self.given(&what, section, now) };
        let wish = Wish { what, given, from: Who::Me, because_of: None, expects, may_change: MayChange::Everything };
        let mut submit: Vec<Submission> = self.submit(wish, &mut shown).into_iter().collect();
        if let Some((section, block)) = holder.filter(|_| folds && !submit.is_empty()) {
            self.comes_out(section, block);
        }
        if let Some(cursor) = self.cursor.as_mut().filter(|_| is_in_it && !submit.is_empty()) {
            cursor.came.wrote = true;
        }
        if let Some(before) = before.filter(|b| self.cursor.is_none_or(|c| c.came.block != b.block)) {
            submit.extend(self.leave(before, now));
        }
        Done { submit, shown: self.draw(shown) }
    }

    /// The user moved the cursor there, or nowhere; not to be told after `typed`, unless it stands inside of what was
    /// typed, as in a composition. If it leaves a block it has changed, that is the wish `leave`.
    pub fn go(&mut self, to: Option<Caret>, now: Moment) -> Done {
        let submit = self.goes(to, now);
        Done { submit, shown: self.draw(Shown::default()) }
    }
    fn goes(&mut self, to: Option<Caret>, now: Moment) -> Vec<Submission> {
        let to = to.and_then(|at| {
            let (page, said) = self.drawn(at.section, at.block)?;
            Some((at.section, Spot { page, block: at.block, behind: said.gap(at.place()).behind }, at.block))
        });
        self.moved(to, now)
    }

    /// The same with letters selected, from there to here.
    pub fn select(&mut self, to: Caret, anchor: usize, now: Moment) -> Done {
        let Some((_, said)) = self.drawn(to.section, to.block) else { return self.nothing() };
        let submit = self.goes(Some(to), now);
        let (at, anchor) = (to.place(), OnScreen::of(anchor));
        let runs = said.letters(at.min(anchor)..at.max(anchor));
        self.picked = Some(Picked::new(Some(&said), runs, at < anchor));
        Done { submit, shown: self.draw(Shown::default()) }
    }

    /// What the user has before him at this place of a row, with the letters from there to `anchor` if they are selected, for
    /// whatever is done later.
    pub fn stamped(&self, at: Caret, anchor: Option<usize>) -> Option<Stamped> {
        let (from, to) = (at.at.min(anchor.unwrap_or(at.at)), at.at.max(anchor.unwrap_or(at.at)));
        let letters = self.part(Caret { at: from, ..at }, to).map(|p| p.letters);
        let is_before = anchor.is_some_and(|a| at.at < a);
        let is_start = at.at == 0 && self.drawn(at.section, at.block)?.1.end() != at.place();
        let waited = (letters.is_none() && !is_start).then(|| self.stamps.rest().first);
        Some(Stamped { section: at.section, block: at.block, spot: self.spot(at)?, letters, is_before, waited })
    }

    /// The cursor goes to where that is now, and what was selected is so again. `section`: in this one, which shows the same page.
    /// `None`: it has no place there any more; what was meant for it is to be offered back. `in_turn`: it has waited for its turn, so
    /// what this window has written since was typed before he named it: if that came right there, it is behind that. Who comes back
    /// to a place comes before it.
    pub fn go_to(&mut self, section: Option<u32>, place: &Stamped, in_turn: bool, now: Moment) -> Option<Done> {
        let section = section.unwrap_or(place.section);
        let to = self.is_now(section, place, in_turn)?;
        let submit = self.moved(Some((section, to, to.block)), now);
        let said = self.drawn(section, to.block).map(|(_, said)| said);
        let letters = place.letters.as_ref().map(|l| l.runs.clone());
        self.picked = letters.map(|runs| Picked::new(said.as_deref(), runs, place.is_before));
        Some(Done { submit, shown: self.draw(Shown::default()) })
    }
    fn is_now(&mut self, section: u32, place: &Stamped, in_turn: bool) -> Option<Spot> {
        let page = self.sections.get(&section)?.page;
        let to = match self.held.shown.stand(place.spot) {
            Stand::At { page: there, position, at } if there == page => {
                let block = &self.held.shown.get(page)?.row()[position];
                let is_own = |run: &Run| {
                    in_turn && place.waited.is_some_and(|w| w.writer() == run.first.writer() && w <= run.first)
                };
                let own = block.letters(at..block.text().len()).into_iter().take_while(is_own).last();
                Spot { page, block: block.id, behind: own.map(Run::last).or_else(|| block.behind(at)) }
            }
            Stand::Never => Spot { page, block: self.empty_row(page)?, behind: None },
            _ => return None,
        };
        (self.can_show(section, to) && self.held.read_only(page).is_none()).then_some(to)
    }
    /// Where that is on the screen now, for what is drawn beside it at once. `None`: it can't be seen.
    pub fn place_of(&mut self, place: &Stamped) -> Option<Caret> {
        let spot = self.is_now(place.section, place, false)?;
        self.caret_at(place.section, spot.block, spot)
    }

    /// The user comes to see this block: the cursor goes to its start, and as long as it is there the folds over it are open
    /// here, and nowhere else.
    pub fn enter(&mut self, section: u32, block: BlockId, now: Moment) -> Done {
        let Some((page, said)) = self.of_section(section, block) else { return self.nothing() };
        let spot = Spot { page, block, behind: said.gap(OnScreen::of(0)).behind };
        let submit = self.moved(Some((section, spot, block)), now);
        Done { submit, shown: self.draw(Shown::default()) }
    }
    /// The user comes to go on writing: the cursor goes into the last block if that is empty, else into an empty row under all
    /// blocks. It becomes one of them with its first letter, and is gone when the cursor leaves it (W7). Where only one block
    /// with its children is shown, that row would be out of sight: there it goes to the end of the last one.
    pub fn write_at_end(&mut self, section: u32, now: Moment) -> Done {
        let Some(shown) = self.sections.get(&section) else { return self.nothing() };
        let Some(page) = self.held.shown.get(shown.page) else { return self.nothing() };
        let last = page.blocks().next_back().map(|b| b.id);
        let row = shown.lines.iter().rfind(|l| l.section == section);
        let row = row.filter(|l| shown.look.root.is_some() || (Some(l.block) == last && l.text.is_empty()));
        let (page, row) = (page.id, row.map(|l| (l.block, OnScreen::behind(&l.text))));
        let spot = match row {
            Some((block, end)) => self.drawn(section, block).map(|(_, said)| (block, said.gap(end).behind)),
            None => self.empty_row(page).map(|block| (block, None)),
        };
        let Some((block, behind)) = spot else { return self.nothing() };
        let submit = self.moved(Some((section, Spot { page, block, behind }, block)), now);
        Done { submit, shown: self.draw(Shown::default()) }
    }
    /// A block that never was.
    pub(crate) fn empty_row(&mut self, page: PageId) -> Option<BlockId> {
        let about = self.held.about.get_mut(&page)?;
        if self.held.shown.get(page)?.remembered_position(about.empty).is_some() {
            about.empty = self.stamps.block();
        }
        Some(about.empty)
    }
    fn of_section(&self, section: u32, block: BlockId) -> Option<(PageId, Said)> {
        let page = self.held.shown.get(self.sections.get(&section)?.page)?;
        let block = page.block(block)?;
        Some((page.id, Said::of(block, page.kind())))
    }

    /// The row in which this block is seen: its own, or that of the fold it is in.
    pub fn row_for(&self, section: u32, block: BlockId) -> Option<BlockId> {
        let shown = self.sections.get(&section)?;
        let is_drawn = |b: &BlockId| shown.lines.iter().any(|l| (l.section, l.block) == (section, *b));
        let page = self.held.shown.get(shown.page)?;
        let over = above(page, page.remembered_position(block)?);
        let row = page.row().iter().rev().map(|b| b.id).skip_while(|b| *b != block);
        row.filter(|b| *b == block || over.contains(b)).find(is_drawn)
    }

    /// The cursor goes into the text that names the embedded block, which shows as long as it is there (W9).
    pub fn open_embed(&mut self, section: u32, block: BlockId, now: Moment) -> Done {
        let spot = self.sections.get(&section).map(|s| Spot { page: s.page, block, behind: None });
        let to = spot.filter(|s| self.can_show(section, *s)).map(|spot| (section, spot, block));
        let submit = self.moved(to, now);
        Done { submit, shown: self.draw(Shown::default()) }
    }

    /// The cursor goes into this row, or nowhere; the block it leaves gets what is due.
    fn moved(&mut self, to: Option<(u32, Spot, BlockId)>, now: Moment) -> Vec<Submission> {
        let before = self.cursor.take();
        self.comes_back = None;
        self.picked = None;
        if let Some(cursor) = before {
            self.was = Left::At(cursor.spot);
        }
        if let Some((section, spot, row)) = to.filter(|t| self.held.read_only(t.1.page).is_none()) {
            self.inside.remove(&row); // from now on its own text is meant
            let stays = before.filter(|c| (c.section, c.row) == (section, row));
            let came = stays.map(|c| c.came).unwrap_or_else(|| self.came(spot.page, row));
            self.cursor = Some(Cursor { section, spot, row, came, is_chosen: true });
            if stays.is_some() {
                return vec![];
            }
            self.went_into(section, row);
        }
        before.map(|c| self.leave(c.came, now)).unwrap_or_default()
    }

    fn leave(&mut self, came: Came, now: Moment) -> Vec<Submission> {
        let called = self.called.remove(&came.block);
        let is_here = self.held.shown.block(came.page, came.block).is_some();
        if !came.wrote {
            return vec![];
        }
        let left = What::Leave(Leave { page: came.page, block: came.block, state: came.state, astray: came.astray });
        let is_nowhere = self.cursor.is_none();
        let mut submit = if is_here { self.submits(left, now) } else { vec![] };
        // now, as the page may have its title by that; also if the line went with it: then it is called by its file again. A page
        // renamed meanwhile has the title it had: what he wrote here is no new name then, nor one step of Undo with one
        let is_otherwise = |(name, title): &(String, Option<String>)| {
            self.held.shown.get(came.page).is_some_and(|page| own_name(page) != *name && title_of(page) != *title)
        };
        let retitled = called.filter(is_otherwise).map(|(called, _)| {
            let before = self.unfollowed.get(&came.page).filter(|(taken, _)| *taken == called);
            What::Retitle(Retitle { page: came.page, old: before.map_or(called, |(_, old)| old.clone()) })
        });
        submit.extend(retitled.into_iter().flat_map(|what| self.submits(what, now)));
        if is_nowhere {
            self.cursor = None; // the user has left the text, also if what he left becomes other rows
        }
        submit
    }

    fn submits(&mut self, what: What, now: Moment) -> Vec<Submission> {
        let given = Given { cursor: self.place(None, &[]), ..self.given(&what, None, now) };
        let wish = Wish {
            what,
            given,
            from: Who::Me,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        };
        self.submit(wish, &mut Shown::default()).into_iter().collect()
    }

    fn came(&mut self, page: PageId, block: BlockId) -> Came {
        if let Some(there) =
            self.held.shown.get(page).filter(|p| p.row().iter().filter(|b| b.is_here()).take(2).any(|b| b.id == block))
        {
            self.called.entry(block).or_insert_with(|| (own_name(there), title_of(there)));
        }
        let found = self.held.shown.remembered_block(page, block).map(|(p, at)| (&p.row()[at], p.kind()));
        let state = found.and_then(|(row, kind)| meaning(row, kind).state).map(|s| s.0);
        let astray = found.map_or(0, |(row, kind)| page::astray(row, kind).places);
        Came { page, block, state, astray, wrote: false }
    }

    fn given(&mut self, what: &What, section: Option<u32>, time: Moment) -> Given {
        let within = section.and_then(|s| self.sections.get(&s)?.look.root);
        Given {
            time,
            stamps: self.stamps.rest(),
            cursor: Left::Stays,
            within,
            composition: None,
            pressed: None,
            links: what.at().map_or_else(Vec::new, |spot| self.links_to_come(spot)),
        }
    }

    /// Of the files on their way to this very spot: the core may have their links there before this window hears of it.
    fn links_to_come(&self, spot: Spot) -> Vec<Run> {
        let links = self.held.unanswered().map(|s| &s.wish).filter(|wish| {
            matches!(wish.what, What::Attach(_))
                && wish.what.at().is_some_and(|at| self.is_same_place(spot, at, &wish.given.links))
        });
        links.map(|wish| wish.given.stamps).collect()
    }

    /// Whether what goes to `at`, behind these links, comes to where this spot is.
    fn is_same_place(&self, spot: Spot, at: Spot, links: &[Run]) -> bool {
        let pages = &self.held.shown;
        match (pages.stand(spot), pages.stand(behind_links(pages, at, links))) {
            (Stand::Never, Stand::Never) => spot.block == at.block,
            (here, there) => here == there,
        }
    }

    /// Where the cursor is, for a wish (C14).
    fn place(&self, section: Option<u32>, selected: &[BlockId]) -> Left {
        let page = section.and_then(|n| Some(self.sections.get(&n)?.page)).filter(|_| !selected.is_empty());
        let place = match self.cursor {
            Some(cursor) => Left::At(cursor.spot),
            None => match page {
                Some(page) => Left::Selects { page, blocks: selected.to_vec() },
                None => self.was.clone(),
            },
        };
        if let Left::At(spot) = place { Left::At(self.held.known_as(spot)) } else { place }
    }

    /// Does the wish here; `None`: it was refused, and nobody hears of it.
    fn submit(&mut self, mut wish: Wish, shown: &mut Shown) -> Option<Submission> {
        let closed =
            wish.what.pages().into_iter().find_map(|p| Some(Reason::ReadOnly(p, self.held.read_only(p)?.clone())));
        let (outcome, taken) = closed.map_or_else(|| self.held.act_and_count(&wish), |why| (Outcome::Refused(why), 0));
        // its new letters are called so here, also if only the core can do it: he sees it before the answer if the page comes
        let taken = match (&outcome, &wish.what) {
            (_, What::OfCore(_)) => 0,
            (Outcome::Edited(_) | Outcome::Refused(_), _) => taken,
            (_, What::Type(typed)) => taken.max(typed.text.len() as u32),
            // by these the core knows the links when letters come that were typed before one saw them (T17)
            (_, What::Attach(attach)) => A_LINK * attach.files.len() as u32,
            _ => taken.max(USUAL),
        };
        wish.given.stamps = self.stamps.take(taken as usize);
        if let Outcome::Refused(reason) = outcome {
            shown.refused.push(reason);
            return None;
        }
        self.last_number += 1;
        let submission = Submission { number: self.last_number, wish };
        let stood = self.cursor_page();
        self.held.add(submission.clone(), &outcome);
        if let Outcome::Edited(done) = outcome {
            shown.made = match &done.cursor {
                acts::Cursor::At(spot) => Some(spot.block),
                _ => None,
            };
            let left_on = self.leaves_cursor(done.cursor, stood, page_with_blocks(&done.edit), shown);
            self.tells_unseen(left_on, &done.edit, shown);
            shown.told.extend(done.told);
        }
        Some(submission)
    }

    /// The page on which the cursor's block stands now.
    pub(crate) fn cursor_page(&self) -> Option<PageId> {
        match self.held.shown.stand(self.cursor?.spot) {
            Stand::At { page, .. } => Some(page),
            _ => None,
        }
    }

    /// `seen`: the row it is in, if the section can't show the one in which the spot stands.
    pub(crate) fn set_cursor(&mut self, section: u32, seen: BlockId, spot: Spot) {
        let row = self.row_of(section, spot).unwrap_or(seen);
        if self.cursor.is_none_or(|c| (c.section, c.row) != (section, row)) {
            self.picked = None;
        } else if let Some(mut picked) = self.picked.take()
            && let Stand::At { page, position, at } = self.held.shown.stand(spot)
            && let Some(part) = self.held.shown.get(page).and_then(|p| page::place_of(&p.row()[position], &picked.runs))
            && (at == part.start || at == part.end)
        {
            picked.is_before = at == part.start;
            self.picked = Some(picked); // an act has left it at one end of them
        }
        let came = self.cursor.map(|c| c.came).filter(|c| c.block == row).unwrap_or_else(|| self.came(spot.page, row));
        let is_chosen = self.cursor.is_some_and(|c| c.is_chosen && (c.section, c.row) == (section, row));
        self.cursor = Some(Cursor { section, spot, row, came, is_chosen });
    }

    /// The block in which a spot stands now, if the section can show it.
    pub(crate) fn row_of(&self, section: u32, spot: Spot) -> Option<BlockId> {
        let Stand::At { page, position, .. } = self.held.shown.stand(spot) else { return None };
        let section = self.sections.get(&section).filter(|s| s.page == page)?;
        let page = self.held.shown.get(page)?;
        section.look.part(page)?.contains(&position).then(|| page.row()[position].id)
    }
    /// Also where the block never was, as in an empty row, if the section is a whole page.
    pub(crate) fn can_show(&self, section: u32, spot: Spot) -> bool {
        match self.sections.get(&section) {
            Some(Section { page, look: Look { root: None, sought: None, .. }, .. }) => *page == spot.page,
            _ => self.row_of(section, spot).is_some(),
        }
    }

    /// Opens so many levels of this section and folds what is deeper, here only (W11); if its page is on its way, once it
    /// is there. Blocks that come later are as they say themselves. `None`: all are.
    pub fn open_levels(&mut self, section: u32, levels: Option<u16>) -> Shown {
        self.anew(section);
        if let Some(section) = self.sections.get_mut(&section) {
            section.look.levels = levels;
            section.look.folds.clear();
        }
        self.draw(Shown::default())
    }
    /// Of this section these blocks are not shown, with all that is under them, and all others are.
    pub fn leave_out(&mut self, section: u32, blocks: &[BlockId]) -> Shown {
        self.anew(section);
        if let Some(section) = self.sections.get_mut(&section) {
            section.look.without = blocks.iter().copied().collect();
        }
        self.draw(Shown::default())
    }
    /// Shows more of what is around a section's block: this one, which stands above it, and what is under that.
    pub fn widen(&mut self, section: u32, root: BlockId) -> Shown {
        self.anew(section);
        if let Some(section) = self.sections.get_mut(&section)
            && let Some(page) = self.held.shown.get(section.page)
        {
            section.look.widen(root, page);
        }
        self.draw(Shown::default())
    }

    /// Folds and opens rows here only: no file changes, and no other section (W11).
    pub fn fold_here(&mut self, section: u32, shut: &[BlockId], open: &[BlockId], now: Moment) -> Done {
        let hiding = self.folds_over_cursor(section, shut);
        self.anew(section);
        if let Some(section) = self.sections.get_mut(&section) {
            section.look.folds.extend(shut.iter().map(|b| (*b, true)).chain(open.iter().map(|b| (*b, false))));
            let page = section.page;
            shut.iter().for_each(|block| self.folded_by_hand(page, *block));
        }
        let mut submit = vec![];
        match hiding {
            Some((block, Some(end))) => submit = self.moved(Some((section, end, block)), now),
            Some((block, None)) => self.comes_out(section, block),
            None => {}
        }
        Done { submit, shown: self.draw(Shown::default()) }
    }
    /// The uppermost of these blocks under which the cursor is, and the end of its text; no end: the cursor is in what a row
    /// embeds. As after a fold that is a wish it goes to that row, which would else stay open around it.
    fn folds_over_cursor(&self, section: u32, shut: &[BlockId]) -> Option<(BlockId, Option<Spot>)> {
        let cursor = self.cursor.filter(|_| self.composing.is_none())?;
        let embeds = self.way_out(cursor.section).find(|(n, _)| *n == section)?.1;
        let page = self.held.shown.get(self.sections.get(&section)?.page)?;
        let at = page.position(embeds.unwrap_or(cursor.row))?;
        let hides = |p: &usize| (*p < at && at < page.end_of(*p)) || (*p == at && embeds.is_some());
        let block = page.row()[shut.iter().filter_map(|b| page.position(*b)).filter(hides).min()?].id;
        if embeds.is_some() {
            return Some((block, None));
        }
        let (page, said) = self.drawn(section, block)?;
        Some((block, Some(Spot { page, block, behind: said.gap(OnScreen::behind(&said.text)).behind })))
    }

    /// From now on nothing from elsewhere is drawn in this row: the keyboard is composing in it (W4). To be told before
    /// the first letter of the composition. Until `release`, positions in this row, also those of `Shown::caret` and
    /// `marks`, are those of its text as drawn.
    pub fn hold(&mut self, section: u32, block: BlockId) {
        self.composing = self.drawn(section, block).map(|(_, said)| Composing { section, said });
    }
    /// The composition is over, and `reads` has told its last text: what waited for the row is to be drawn. Never happens
    /// by itself.
    pub fn release(&mut self) -> Shown {
        self.composing = None;
        self.draw(Shown::default())
    }

    pub fn rows(&self, section: u32) -> Vec<Row> {
        self.sections.get(&section).map(|s| s.lines.iter().map(Line::row).collect()).unwrap_or_default()
    }
    /// What to draw how in a row; asked for the rows on the screen only. Positions are those of the row's text.
    /// Without a section: as the outline shows the block.
    pub fn marks(&self, section: u32, block: BlockId) -> Vec<Mark> {
        let Some(said) = self.said(section, block) else { return vec![] };
        let mut marks = said.marks(&self.held.settings);
        // Keep a missing source readable. A page embed still has its name as a link.
        if !said.embeds.is_empty() {
            for shown in &self.embeds {
                if shown.holder.section == section
                    && shown.holder.block == block
                    && let Some(nth) = shown.nth
                    && let Some(page::Embed { part, source: Source::Block(_) }) = said.embeds.get(nth)
                {
                    let from = said.on_screen(part.start).units();
                    let to = said.on_screen(part.end).units();
                    marks.push(Mark { from, to, kind: page::MarkKind::Sign });
                }
            }
        }
        marks
    }
    /// Which way a row is read; asked for the same rows. `None`: no word of it says that yet.
    pub fn direction(&self, section: u32, block: BlockId) -> Option<Direction> {
        self.said(section, block).and_then(|s| page::direction(&s.block, s.kind))
    }
    /// In whose place something else may be drawn in a row; asked for the same rows, places as in `marks`.
    pub fn slots(&self, section: u32, block: BlockId) -> Vec<Slot> {
        self.said(section, block).map(|s| s.slots()).unwrap_or_default()
    }
    fn said(&self, section: u32, block: BlockId) -> Option<&Arc<Said>> {
        let is_words = self.is_words(section);
        let composing = self.composing.as_ref().map(|c| &c.said);
        let composing = composing.filter(|s| (s.block.id, s.is_words) == (block, is_words));
        composing.or_else(|| self.sayings.shown(block, is_words))
    }
    /// Does it show only the words of its block?
    pub(crate) fn is_words(&self, section: u32) -> bool {
        self.sections.get(&section).is_some_and(|s| s.look.is_words)
    }
    /// What a section shows; `None` for one that is hidden.
    pub fn page(&self, section: u32) -> Option<SectionPage> {
        let Section { page, look, made, .. } = self.sections.get(&section)?;
        let page = *page;
        let about = self.held.about.get(&page);
        let name = self.held.shown.get(page).map(|p| p.name.clone()).unwrap_or_default();
        let day = self.day_named(&name);
        let shown = self.held.shown.get(page);
        Some(SectionPage {
            page,
            kind: shown.map_or(page::Kind::Markdown, |p| p.kind()),
            day,
            has_open_tasks: day.is_some()
                && shown.is_some_and(|p| {
                    let ask = || {
                        rules::counts(|cost| cost.blocks += p.row().len());
                        page::has_open_tasks(p)
                    };
                    let current = made.as_ref().filter(|m| {
                        m.pages.iter().any(|(id, old)| *id == page && old.as_ref().is_some_and(|o| Arc::ptr_eq(o, p)))
                    });
                    current.map_or_else(ask, |m| *m.open_tasks.get_or_init(ask))
                }),
            name,
            file: shown.and_then(|p| p.file.clone()),
            read_only: about.and_then(|a| a.read_only.clone()),
            waiting: about.is_none_or(|a| a.unread),
            root_is_gone: shown.is_some_and(|p| look.part(p).is_none()),
        })
    }
    /// This search, after a page was renamed.
    pub fn search_renamed(&self, search: &page::Search, old: &str, new: &str) -> page::Search {
        let rename = acts::Rename::new(old, new, &self.held.settings.properties);
        page::Search { asks: rename.search(&search.asks), ..search.clone() }
    }
    /// The day that a page of this name is; `None`: it is none.
    pub fn day_named(&self, name: &str) -> Option<page::Day> {
        page::Day::named(name, &self.held.settings.day_title)
    }
    /// What the page says in this window: for `DeletePage`.
    pub fn print(&self, section: u32) -> Option<Print> {
        let page = self.sections.get(&section)?.page;
        self.held.shown.get(page).map(|p| print_of_page(p))
    }
    /// The blocks with everything that goes along, also in folds, and the words they have in this window: for `Delete` (C6).
    pub fn seen(&self, section: u32, blocks: &[BlockId]) -> Vec<Seen> {
        let Some(page) = self.sections.get(&section).and_then(|s| self.held.shown.get(s.page)) else { return vec![] };
        let kind = page.kind();
        let mut seen: Vec<Seen> = Vec::new();
        let mut known = HashSet::new();
        for (block, position) in blocks.iter().zip(page.remembered_positions(blocks)) {
            let Some(position) = position.filter(|_| !known.contains(block)) else { continue };
            let along = page.row()[position..page.end_of(position)].iter().filter(|b| b.is_here());
            for block in along {
                if known.insert(block.id) {
                    let drawn = self.composing.as_ref().map(|c| &c.said.block).filter(|b| b.id == block.id);
                    seen.push(Seen { block: block.id, print: print_of(drawn.unwrap_or(block), kind) });
                }
            }
        }
        seen
    }
    /// Of the blocks with everything that goes along, those with somebody else's words: for `Unsign`.
    pub fn signed(&self, section: u32, blocks: &[BlockId]) -> Vec<BlockId> {
        let Some(page) = self.sections.get(&section).and_then(|s| self.held.shown.get(s.page)) else { return vec![] };
        let is_signed = |b: &Block| meaning(b, page.kind()).author().is_some();
        let all = self.seen(section, blocks).into_iter().map(|s| s.block);
        all.filter(|b| page.block(*b).is_some_and(|b| is_signed(b))).collect()
    }
    /// What stands directly under these blocks, also in folds, and its names: for `Sort`. Under the block that holds an embed one
    /// sees what is under its source (W14), so that is meant.
    pub fn children(&self, section: u32, blocks: &[BlockId]) -> Vec<Children> {
        let of = |block: &BlockId| {
            let source = self.first_row(section, *block, false).map(|(_, spot)| (spot.page, spot.block));
            let (page, under) = source.or_else(|| Some((self.sections.get(&section)?.page, *block)))?;
            let page = self.held.shown.get(page)?;
            let position = page.position(under).filter(|at| *at > 0)?;
            let (kind, depth) = (page.kind(), page.row()[position].depth + 1);
            let below = page.row()[position + 1..page.end_of(position)].iter();
            let child = |b: &Arc<Block>| {
                let drawn = self.composing.as_ref().map(|c| &c.said.block).filter(|c| c.id == b.id);
                Child { block: b.id, name: page::name_in_list(drawn.unwrap_or(b), kind) }
            };
            let children = below.filter(|b| b.is_here() && b.depth == depth).map(child).collect();
            Some(Children { page: page.id, under, children })
        };
        let mut all: Vec<Children> = blocks.iter().filter_map(of).collect();
        let mut known = HashSet::new();
        all.retain(|c| known.insert(c.under)); // two may hold one source
        all
    }
    /// From the top of its page down to this block, or to the root of the section, and that itself. Nothing if it is gone.
    pub fn way(&self, section: u32, block: Option<BlockId>) -> Vec<Waypoint> {
        let Some(section) = self.sections.get(&section) else { return vec![] };
        let Some(page) = self.held.shown.get(section.page) else { return vec![] };
        let at = block.or(section.look.root).and_then(|b| page.position(b));
        let Some(at) = at else { return vec![] };
        let over = above(page, at);
        let kind = page.kind();
        let step = |(nth, b): (usize, &Arc<Block>)| Waypoint {
            block: b.id,
            words: page::beginning(b, kind),
            nth,
            print: print_of(b, kind),
            id: meaning(b, kind).id(),
        };
        let blocks = page.blocks().enumerate();
        blocks.filter(|(_, b)| over.contains(&b.id) || b.id == page.row()[at].id).map(step).collect()
    }
    /// The spot in a row, for a wish.
    pub fn spot(&self, at: Caret) -> Option<Spot> {
        let (page, said) = self.drawn(at.section, at.block)?;
        Some(self.held.known_as(Spot { page, block: at.block, behind: self.behind(at, &said) }))
    }
    /// The letters from `at` to `to` of a row, for a wish; `None`: there are none.
    pub fn part(&self, at: Caret, to: usize) -> Option<Part> {
        let (page, said) = self.drawn(at.section, at.block)?;
        let runs = self.meant(at, &said, at.place()..OnScreen::of(to));
        let last = Spot { page, block: at.block, behind: Some(runs.last()?.last()) };
        let Spot { page, block, .. } = self.held.known_as(last);
        Some(Part { at: self.spot(at)?, letters: Letters { page, block, runs } })
    }
    /// The code block at this place, if one is there.
    pub fn code_at(&self, at: Caret) -> Option<CodeHere> {
        let (_, said) = self.drawn(at.section, at.block)?;
        let place = said.in_block_at(at.place());
        let code = page::code_at(&said.block, said.kind, place)?;
        let [from, to] = [code.first.start, code.first.end].map(|at| said.on_screen(at));
        Some(CodeHere {
            first: self.part(at.moved(from), to.units())?,
            language: said.block.text()[code.language].to_owned(),
            takes_language: code.takes_language,
            is_within: code.body.is_some_and(|b| b.start <= place && place <= b.end),
        })
    }
    /// What stands in the code that begins with this line, letter for letter, without its fences.
    pub fn code_in(&self, section: u32, first: &Letters) -> Option<String> {
        let (at, _) = self.stands(section, first)?;
        let (_, said) = self.drawn(at.section, at.block)?;
        let code = page::code_at(&said.block, said.kind, said.in_block_at(at.place()))?;
        Some(code.code(said.block.text()))
    }
    /// This text in the place of these letters of a row would end the code in which they stand (`page::ends_code`).
    pub fn ends_code(&self, at: Caret, to: usize, text: &str) -> bool {
        let Some((_, said)) = self.drawn(at.section, at.block) else { return false };
        let part = said.in_block_at(at.place())..said.in_block_at(OnScreen::of(to));
        page::ends_code(&said.block, said.kind, part, text)
    }
    /// Where these letters stand now, if this section shows them: from here to there.
    pub fn stands(&self, section: u32, letters: &Letters) -> Option<(Caret, usize)> {
        self.held.shown.letters(letters).into_iter().find_map(|there| {
            let (_, said) = self.drawn(section, there.block)?;
            let part = said.place_of(&there.runs)?;
            Some((Caret { section, block: there.block, at: part.start.units() }, part.end.units()))
        })
    }
    /// What is begun before the cursor, also in a word that is being composed (W12). To be asked after each letter: it says
    /// only what stands there, not whether somebody is writing it. `by_command`: he has asked for it outright.
    pub fn begun(&self, by_command: bool) -> Option<Begun> {
        let caret = self.caret(self.cursor?)?;
        let (_, said) = self.drawn(caret.section, caret.block)?;
        let by = if by_command { By::Command } else { By::Letters };
        said.begun(caret, by, &self.held.settings)
    }
    /// What it is as a template, for the small window that makes it one. `None`: it is not here.
    pub fn own_template(&self, section: u32, block: BlockId) -> Option<page::OwnTemplate> {
        let page = self.held.shown.get(self.sections.get(&section)?.page)?;
        Some(page::own_template(page, page.position(block)?))
    }
    /// Its priority and its dates, whether it is drawn or not, and as what. `None`: it is not here.
    pub fn planned(&self, section: u32, block: BlockId) -> Option<Planned> {
        let (_, Said { block, kind, .. }) = self.of_section(section, block)?;
        let said = meaning(&block, kind);
        let date = |which| said.dates.iter().filter_map(|d| d.as_date()).find(|d| d.0 == which).map(|d| d.1);
        let priority = said.priority.clone().and_then(|at| page::Priority::of(&block.text()[at]));
        Some(Planned { priority, scheduled: date(DateKind::Scheduled), deadline: date(DateKind::Deadline) })
    }
    /// Is it a point of a numbered list?
    pub fn is_numbered(&self, block: BlockId) -> bool {
        self.sayings.last(block).is_some_and(|said| said.is_numbered)
    }
    /// How what is under it is shown.
    pub fn shape(&self, block: BlockId) -> Option<Shape> {
        self.sayings.last(block).map(|said| said.shape())
    }
    /// What is under it stands in one box, and not as rows of the outline.
    pub(crate) fn is_box(&self, block: BlockId) -> bool {
        self.sayings.last(block).is_some_and(|said| said.is_in_box())
    }
    /// Signs of a list before the cursor that go at once: with Backspace those with which a line begins; `new`: `1. ` alone in
    /// its block, which makes this a numbered one.
    pub fn list_signs(&self, new: bool) -> Option<Part> {
        let caret = self.caret(self.cursor?)?;
        let (_, said) = self.drawn(caret.section, caret.block)?;
        let part = said.signs_before(caret.place())?;
        let is_new = &*said.text == "1. " && !said.is_numbered;
        (!new || is_new).then(|| self.part(caret.moved(part.start), part.end.units()))?
    }
    /// The arrow or dash before the letter that was typed last, if it stands in running text.
    pub fn arrow(&self) -> Option<Arrow> {
        let caret = self.caret(self.cursor?)?;
        let (part, sign) = self.drawn(caret.section, caret.block)?.1.sign_typed(caret.place())?;
        let from = caret.moved(part.start);
        Some(Arrow { part: self.part(from, part.end.units())?, from, sign })
    }
    /// If the letter behind which the cursor stands has left the row, for a block on another page, it still counts (W2).
    fn behind(&self, at: Caret, said: &Said) -> Option<Stamp> {
        let is_at = |c: &Cursor| (c.section, c.row) == (at.section, at.block) && self.caret(*c) == Some(at);
        let letter = self.cursor.filter(is_at).and_then(|c| c.spot.behind);
        letter.filter(|l| said.block.place_of(*l).is_none()).or(said.gap(at.place()).behind)
    }

    /// What has no answer yet, to be sent again when the connection is new or nothing has come for two seconds (T2).
    pub fn unanswered(&self) -> Vec<Submission> {
        self.held.unanswered().cloned().collect()
    }
    /// What the core holds back of this window's acts, the oldest first.
    pub fn waiting(&self) -> Vec<Waiting> {
        self.held.waiting()
    }
    /// The number of the last wish, for `News::YourLast` (T12, N13).
    pub fn last_number(&self) -> u64 {
        self.last_number
    }

    // --- drawing

    fn nothing(&mut self) -> Done {
        Done { submit: vec![], shown: self.draw(Shown::default()) }
    }

    /// A row as the screen has it, and the page on which it was seen.
    pub(crate) fn drawn(&self, section: u32, block: BlockId) -> Option<(PageId, Arc<Said>)> {
        let shown = self.sections.get(&section)?;
        let line = shown.lines.iter().find(|l| (l.section, l.block) == (section, block))?;
        let composing = self.composing.as_ref().filter(|c| (c.section, c.said.block.id) == (section, block));
        let said = composing.map(|c| &c.said).or_else(|| self.sayings.shown(block, shown.look.is_words)).cloned();
        let empty = || {
            let page = self.held.shown.get(shown.page).map_or(page::Kind::Markdown, |p| p.kind());
            Arc::new(Said::of(&Arc::new(Block::new(block, line.depth, String::new(), block.0)), page))
        };
        Some((shown.page, said.unwrap_or_else(empty)))
    }

    pub(crate) fn draw(&mut self, mut shown: Shown) -> Shown {
        self.sayings.1 = self.held.settings.title_collapse;
        if let Some(cursor) = self.cursor.as_mut().filter(|c| self.held.read_only(c.spot.page).is_none()) {
            let is_composing =
                self.composing.as_ref().is_some_and(|c| (c.section, c.said.block.id) == (cursor.section, cursor.row));
            let (section, spot) = (cursor.section, cursor.spot);
            if let Some(row) = self.row_of(section, spot).filter(|_| !is_composing) {
                self.cursor = self.cursor.map(|c| Cursor { row, ..c });
            }
        } else {
            self.cursor = None;
        }
        shown.rows = self.redraw();
        // an act has left it in what is left of an embed
        if let Some(cursor) = self.cursor.filter(|c| !self.shows_cursor(c.section, c.row)) {
            match self.section_for(cursor.spot) {
                Some(section) => self.set_cursor(section, cursor.row, cursor.spot),
                None => self.cursor = None,
            }
            shown.rows.extend(self.redraw());
        }
        // or in the text of one
        if let Some(cursor) = self.cursor.filter(|c| !c.is_chosen)
            && let Some((section, spot)) = self.seen_inside(cursor)
        {
            self.comes_back = None;
            self.set_cursor(section, spot.block, spot);
            shown.rows.extend(self.redraw());
        }
        shown.embeds |= self.embeds_anew();
        if let (Some(cursor), Some(mut picked)) = (self.cursor, self.picked.take()) {
            if let Some((_, said)) = self.drawn(cursor.section, cursor.row) {
                picked.takes_his_own(&said, self.stamps.rest().first.writer());
            }
            self.picked = Some(picked);
        }
        shown.caret = self.cursor.and_then(|c| self.caret(c));
        shown.anchor = shown.caret.and_then(|at| {
            let part = self.drawn(at.section, at.block)?.1.place_of(&self.picked.as_ref()?.runs)?;
            Some(if part.start == at.place() { part.end } else { part.start }.units())
        });
        self.picked.take_if(|_| shown.anchor.is_none());
        shown.place = self.cursor.filter(|_| shown.caret.is_some()).map(|c| self.stands_at(c));
        shown.waits = self.waits();
        shown
    }

    /// For a page that is loaded anew when the core has all that was sent: nothing of a wish still on its way is to be known by then.
    fn stands_at(&self, Cursor { section, row, spot, .. }: Cursor) -> Stamped {
        let picked = self.picked.as_ref();
        let letters = picked.map(|picked| Letters { page: spot.page, block: spot.block, runs: picked.runs.clone() });
        let is_before = picked.is_some_and(|picked| picked.is_before);
        Stamped { section, block: row, spot, letters, is_before, waited: None }
    }

    fn caret(&self, cursor: Cursor) -> Option<Caret> {
        let (_, said) = self.drawn(cursor.section, cursor.row)?;
        if let Some(picked) = &self.picked
            && let Some(part) = said.place_of(&picked.runs)
        {
            let at = if picked.is_before { part.start } else { part.end };
            return Some(Caret { section: cursor.section, block: cursor.row, at: at.units() });
        }
        self.caret_at(cursor.section, cursor.row, cursor.spot)
    }
    fn caret_at(&self, section: u32, block: BlockId, spot: Spot) -> Option<Caret> {
        let (_, said) = self.drawn(section, block)?;
        let in_row = || spot.behind.map_or(0, |b| said.block.place_of(b).unwrap_or(said.block.text().len()));
        let at = match self.held.shown.stand(spot) {
            Stand::At { page, position, at } => {
                let there = &self.held.shown.get(page)?.row()[position];
                if Arc::ptr_eq(there, &said.block) { at } else { in_row() }
            }
            _ => in_row(),
        };
        Some(Caret { section, block, at: said.on_screen(at).units() })
    }

    /// Pages of which nothing is shown or unanswered (W7).
    fn let_go(&mut self, wanted: &[PageId]) {
        let wanted: HashSet<PageId> = wanted.iter().copied().collect();
        let gone: Vec<PageId> = self.held.shown.iter().map(|p| p.id).filter(|p| !wanted.contains(p)).collect();
        if gone.is_empty() {
            return;
        }
        gone.into_iter().for_each(|p| self.held.let_go(p));
        let blocks: HashSet<BlockId> = self.sections.values().flat_map(|s| s.lines.iter().map(|l| l.block)).collect();
        self.sayings.keep(|b| blocks.contains(&b));
    }
}
