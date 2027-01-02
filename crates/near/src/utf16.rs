use crate::{Begun, Caret, Shape};
use page::{
    BlockLook, By, Clock, Embed, GivenId, Kind, Language, Mark, Opening, PropertyName, QueryText, Settings, Slot,
    Source, Worked, begins_with_many, beside_words, embeds, is_grid, links_in_values, meaning, opening, paint_with,
    place_of, queries, sign_typed, signs_before, slots, table_of_children,
};
use rules::{Block, BlockId, Change, Edit, Letters, Page, PageId, Pages, Run, Spot, Stamp, apply};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

/// A place in a row's text as the screen counts it, in UTF-16. A plain number is a place in bytes; only `Said` leads from
/// one to the other, so neither is taken for the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OnScreen(usize);

impl OnScreen {
    /// As the window says it.
    pub(crate) fn of(units: usize) -> Self {
        OnScreen(units)
    }
    pub(crate) fn units(self) -> usize {
        self.0
    }
    /// Behind all of this text.
    pub(crate) fn behind(text: &str) -> Self {
        OnScreen(text.encode_utf16().count())
    }
}

/// A block as a row shows it, or a cell only its words; and the way between its text and them.
#[derive(Debug)]
pub(crate) struct Said {
    pub(crate) block: Arc<Block>,
    pub(crate) kind: Kind,
    /// Without its state, dates and properties: its words, as a cell of a table shows them.
    pub(crate) is_words: bool,
    pub(crate) text: Arc<str>,
    pub(crate) look: BlockLook,
    pub(crate) folded: bool,
    /// A point of a numbered list.
    pub(crate) is_numbered: bool,
    /// What is under it is shown as a grid (09), and a query in it is not asked.
    is_grid: bool,
    /// A comment on the block above it (11).
    pub(crate) is_comment: bool,
    /// When it was worked on, as its time record says.
    pub(crate) worked: Arc<[Worked]>,
    pub(crate) id: Option<GivenId>,
    /// What is embedded in it.
    pub(crate) embeds: Vec<Source>,
    is_embed: bool,
    pub(crate) author: Option<Arc<str>>,
    query: Option<QueryText>,
    /// What a cell leaves out, in order; they don't touch.
    hidden: Vec<Range<usize>>,
    first: OnceLock<Option<usize>>,
    /// Where on the screen each `STEP` bytes of the text begin, or the next letter after that: no place is counted from the beginning.
    steps: OnceLock<Vec<(usize, OnScreen)>>,
}
/// So many bytes are counted at most for one place.
const STEP: usize = 256;

fn on_screen(marks: Vec<Mark>, place: &dyn Fn(usize) -> OnScreen) -> Vec<Mark> {
    marks.into_iter().map(|m| m.placed(&|at| place(at).units())).filter(|m| m.from < m.to).collect()
}

/// Where letters go in that are typed at a place of a row.
pub(crate) struct Gap {
    pub(crate) behind: Option<Stamp>,
    /// A blank has to stand before them, or they would be a part of the state.
    pub(crate) behind_sign: bool,
    /// A line end has to follow them, or they would stand in the first of the lines that a cell does not show.
    pub(crate) before_own: bool,
}

impl Said {
    pub(crate) fn of(block: &Arc<Block>, kind: Kind) -> Self {
        Said::shown(block, kind, None)
    }
    pub(crate) fn shown(block: &Arc<Block>, kind: Kind, words: Option<&[Run]>) -> Self {
        let is_words = words.is_some();
        let said = meaning(block, kind);
        let (is_numbered, author) = (said.is_numbered(), said.author().map(Arc::from));
        let (worked, id) = (said.clocks.iter().map(Clock::worked).collect(), said.id());
        let hidden = match words {
            Some(typed) => beside_words(&said, block.text(), |part| is_typed(block, part, typed)),
            None => vec![], // what nobody is to see is not in the text, but for a line that is being written
        };
        let hidden = Said::hiding(block.clone(), kind, hidden, said.folded(), said.look());
        let is_comment = said.property(&PropertyName::QUOTE).is_some();
        Said { worked, id, is_numbered, is_comment, author, is_words, ..hidden }
    }

    fn hiding(block: Arc<Block>, kind: Kind, hidden: Vec<Range<usize>>, folded: bool, look: BlockLook) -> Self {
        let mut text = String::with_capacity(block.text().len());
        let mut from = 0;
        for part in &hidden {
            text.push_str(&block.text()[from..part.start]);
            from = part.end;
        }
        text.push_str(&block.text()[from..]);
        let embeds = embeds(&block, kind);
        let is_all = |e: &Embed| matches!(e.source, Source::Block(_)) && text.trim() == &block.text()[e.part.clone()];
        let is_embed = embeds.first().is_some_and(is_all);
        let embeds = embeds.into_iter().map(|e| e.source).collect();
        let is_grid = is_grid(&block, kind);
        let query = || queries(&block, kind).into_iter().next().or_else(|| table_of_children(&block, kind));
        let query = if is_grid { None } else { query() };
        Said {
            is_grid,
            query,
            block,
            kind,
            is_words: false,
            text: text.into(),
            look,
            folded,
            is_numbered: false,
            is_comment: false,
            worked: [].into(),
            id: None,
            author: None,
            embeds,
            is_embed,
            hidden,
            first: OnceLock::new(),
            steps: OnceLock::new(),
        }
    }

    /// The end of its first line, if that can stand for the block: a table or code is shown whole or not at all.
    pub(crate) fn first_line(&self) -> Option<usize> {
        let end = || self.text.find('\n').filter(|_| !begins_with_many(&self.block, self.kind));
        *self.first.get_or_init(end)
    }

    /// It says nothing else than which block is embedded. (A page has no block that could stand in its place.)
    pub(crate) fn is_embed(&self) -> bool {
        self.is_embed
    }

    pub(crate) fn shape(&self) -> Shape {
        match &self.query {
            _ if self.is_grid => Shape::Grid,
            None => Shape::Outline,
            Some(query) if query.language == Language::Under => Shape::Table,
            Some(_) => Shape::Answer,
        }
    }
    /// What is under it stands in one box, and not as rows of the outline.
    pub(crate) fn is_in_box(&self) -> bool {
        matches!(self.shape(), Shape::Table | Shape::Grid)
    }

    /// The first query in it, and whether it says nothing else.
    pub(crate) fn query(&self) -> Option<(QueryText, bool)> {
        let query = self.query.as_ref()?;
        let is_all = self.shape() == Shape::Answer && self.text.trim() == &self.block.text()[query.part.clone()];
        let part = self.on_screen(query.part.start).units()..self.on_screen(query.part.end).units();
        Some((QueryText { part, ..query.clone() }, is_all))
    }

    /// The place in the block of one in the text. Beside hidden lines it is before them, but behind those with which the block begins.
    fn in_block(&self, shown: usize) -> usize {
        let begins = |h: &Range<usize>| h.start == 0 && !self.block.text().starts_with('\n');
        self.hidden
            .iter()
            .fold(shown, |at, h| if h.start < at || (h.start == at && begins(h)) { at + h.len() } else { at })
    }

    /// The place in the block of one on the screen.
    pub(crate) fn in_block_at(&self, at: OnScreen) -> usize {
        self.in_block(self.byte_at(at))
    }

    fn in_text(&self, at: usize) -> usize {
        let hidden_before = |h: &Range<usize>| at.clamp(h.start, h.end) - h.start;
        at - self.hidden.iter().map(hidden_before).sum::<usize>()
    }

    /// The place on the screen of a place in the block.
    pub(crate) fn on_screen(&self, at: usize) -> OnScreen {
        let at = self.in_text(at);
        let (from, OnScreen(before)) = self.steps()[at / STEP];
        OnScreen(before + OnScreen::behind(&self.text[from..at]).units())
    }

    fn steps(&self) -> &[(usize, OnScreen)] {
        self.steps.get_or_init(|| {
            let mut steps = vec![(0, OnScreen(0))];
            let mut units = 0;
            for (at, c) in self.text.char_indices() {
                if at >= steps.len() * STEP {
                    steps.push((at, OnScreen(units)));
                }
                units += c.len_utf16();
            }
            if self.text.len() >= steps.len() * STEP {
                steps.push((self.text.len(), OnScreen(units)));
            }
            steps
        })
    }

    pub(crate) fn end(&self) -> OnScreen {
        OnScreen::behind(&self.text)
    }

    fn byte_at(&self, OnScreen(at): OnScreen) -> usize {
        let mut count = 0;
        for (i, c) in self.text.char_indices() {
            if count >= at {
                return i;
            }
            count += c.len_utf16();
        }
        self.text.len()
    }

    /// What stands on the screen from here to there.
    pub(crate) fn words(&self, part: Range<OnScreen>) -> &str {
        &self.text[self.byte_at(part.start)..self.byte_at(part.end)]
    }

    pub(crate) fn gap(&self, at: OnScreen) -> Gap {
        let whole = self.block.text();
        let is_all_hidden = self.hidden.first().is_some_and(|h| h.len() == whole.len() && !whole.starts_with('\n'));
        if is_all_hidden && !whole.ends_with('\n') {
            let from = if self.is_words { meaning(&self.block, self.kind).words_from(whole) } else { 0 };
            return Gap {
                behind: self.block.behind(from),
                behind_sign: from > 0 && !whole[..from].ends_with([' ', '\n']),
                before_own: !whole[from..].is_empty() && !whole[from..].starts_with('\n'),
            };
        }
        let behind = self.block.behind(self.in_block(self.byte_at(at)));
        Gap { behind, behind_sign: false, before_own: false }
    }

    /// The signs of a list that end at this place of the row.
    pub(crate) fn signs_before(&self, at: OnScreen) -> Option<Range<OnScreen>> {
        let part = signs_before(&self.block, self.kind, self.in_block(self.byte_at(at)))?;
        Some(self.on_screen(part.start)..at)
    }

    /// The arrow or dash before the letter that ends at this place of the row, and the real sign.
    pub(crate) fn sign_typed(&self, at: OnScreen) -> Option<(Range<OnScreen>, char)> {
        let letter = self.text[..self.byte_at(at)].char_indices().next_back()?.0;
        let (part, sign) = sign_typed(&self.block, self.kind, self.in_block(letter))?;
        Some((self.on_screen(part.start)..self.on_screen(part.end), sign))
    }

    /// What is begun before this place (W12): its places are those of the row.
    pub(crate) fn begun(&self, caret: Caret, by: By, settings: &Settings) -> Option<Begun> {
        let here = self.in_block_at(caret.place());
        let Opening { what, whole, words, of } = opening(&self.block, self.kind, here, by, &settings.properties)?;
        let text = self.block.text();
        Some(Begun {
            what,
            sign: self.block.behind(whole.start + 1)?,
            from: caret.moved(self.on_screen(whole.start)),
            to: self.on_screen(whole.end).units(),
            typed: text[words.start..here.min(words.end)].to_owned(),
            words: text[words].to_owned(),
            of: of.map(|of| text[of].to_owned()),
        })
    }

    /// Where these letters stand in the row, from the first to the last.
    pub(crate) fn place_of(&self, runs: &[Run]) -> Option<Range<OnScreen>> {
        let part = place_of(&self.block, runs)?;
        Some(self.on_screen(part.start)..self.on_screen(part.end))
    }

    /// The letters of a part of the row, without those of hidden lines between.
    pub(crate) fn letters(&self, part: Range<OnScreen>) -> Vec<Run> {
        let (mut from, to) = (self.in_block(self.byte_at(part.start)), self.in_block(self.byte_at(part.end)));
        let mut runs = Vec::new();
        for hidden in &self.hidden {
            if hidden.start >= from && hidden.start < to {
                runs.extend(self.block.letters(from..hidden.start));
                from = hidden.end;
            }
        }
        runs.extend(self.block.letters(from..to.max(from)));
        runs.retain(|r| r.len > 0);
        runs
    }

    /// The row as the screen has it after letters of this window, whatever else has happened to the block.
    pub(crate) fn typed(&self, gap: &Gap, typed: Run, text: &str, erased: Vec<Run>) -> Self {
        let (page, id) = (PageId(self.block.id.0), self.block.id);
        let head = Arc::new(Block::new(BlockId(Stamp::new(0, 0)), 0, String::new(), Stamp::new(0, 0)));
        let mut pages = Pages::default();
        pages.put(Arc::new(Page::of(page, String::new(), page::Kind::Markdown, vec![head, self.block.clone()])));
        let spot = Spot { page, block: id, behind: gap.behind };
        let letters = Letters { page, block: id, runs: erased };
        let edit = vec![Change::Type { spot, first: typed.first, text: text.to_owned() }, Change::Erase { letters }];
        let pages = apply(&pages, &Edit(edit));
        let block = pages.get(page).and_then(|p| p.remembered_block(id)).unwrap_or(&self.block).clone();
        // what is typed inside of a hidden part has it on both sides
        let into = gap.behind.map_or(0, |b| self.block.place_of(b).unwrap_or(0));
        let parts = self.hidden.iter().flat_map(|h| {
            let at = into.clamp(h.start, h.end);
            [h.start..at, at..h.end].into_iter().filter(|part| !part.is_empty())
        });
        let mut runs: Vec<Run> = parts.flat_map(|part| self.block.letters(part)).collect();
        if gap.before_own && !text.is_empty() {
            runs.push(Run::new(typed.last(), 1));
        }
        if gap.behind_sign && !text.is_empty() {
            runs.push(Run::new(typed.first, 1));
        }
        let place = |r: &Run| block.place_of(r.last()).map(|end| end - r.len as usize..end);
        let mut hidden: Vec<Range<usize>> = runs.iter().filter_map(place).collect();
        hidden.sort_by_key(|h| h.start);
        hidden.dedup_by(|b, a| {
            let touch = a.end == b.start;
            a.end = if touch { b.end } else { a.end };
            touch
        });
        let (is_numbered, author, id) = (self.is_numbered, self.author.clone(), self.id.clone());
        Said {
            is_numbered,
            author,
            id,
            is_words: self.is_words,
            worked: self.worked.clone(),
            ..Said::hiding(block, self.kind, hidden, self.folded, self.look.clone())
        }
    }

    /// Where the row reads otherwise in this text: the part of the row, and what stands there instead.
    pub(crate) fn difference<'t>(&self, text: &'t str) -> Option<(Range<OnScreen>, &'t str)> {
        if *self.text == *text {
            return None;
        }
        let same = |a: (char, char)| a.0 == a.1;
        let start: usize = self.text.chars().zip(text.chars()).take_while(|p| same(*p)).map(|p| p.0.len_utf8()).sum();
        let (old, new) = (&self.text[start..], &text[start..]);
        let end: usize =
            old.chars().rev().zip(new.chars().rev()).take_while(|p| same(*p)).map(|p| p.0.len_utf8()).sum();
        let part = OnScreen::behind(&self.text[..start])..OnScreen::behind(&self.text[..self.text.len() - end]);
        Some((part, &new[..new.len() - end]))
    }

    pub(crate) fn marks(&self, settings: &Settings) -> Vec<Mark> {
        let mut marks = paint_with(&self.block, self.kind, &settings.macros);
        marks.extend(links_in_values(&self.block, self.kind, &settings.properties));
        marks.sort_by_key(|m| (m.from, std::cmp::Reverse(m.to))); // what lies in others stands behind them
        on_screen(marks, &|at| self.on_screen(at))
    }

    pub(crate) fn slots(&self) -> Vec<Slot> {
        let at = |at: usize| self.on_screen(at).units();
        let place = |slot: Slot| Slot { from: at(slot.from), to: at(slot.to), ..slot };
        slots(&self.block, self.kind).into_iter().map(place).filter(|s| s.is_in(s.from < s.to)).collect()
    }
}

/// Is a letter of this part of the text, other than a blank, among these?
fn is_typed(block: &Block, part: Range<usize>, typed: &[Run]) -> bool {
    let is_among = |letter: &Run| typed.iter().any(|run| run.holds(letter.first));
    let is_blank = |at: usize| block.text().as_bytes()[at].is_ascii_whitespace();
    !typed.is_empty() && part.filter(|at| !is_blank(*at)).flat_map(|at| block.letters(at..at + 1)).any(|l| is_among(&l))
}
