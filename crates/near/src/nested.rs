//! Sections, and those that stand in others: what a block embeds, another block or a page, shown there (W14).
use crate::made::Made;
use crate::near::Near;
use crate::rows::{Line, Look, changes, lines};
use crate::{Embed, Ends, Grid, Holding, QueryRow, RowState, Rows, Shape, Shown};
use page::{Source, grid_rows};
use rules::{BlockId, PageId, Spot, Stand};
use std::collections::HashSet;

/// So many embeds stand one in the other, and so many in all under one section that a column was given.
const DEEPEST: usize = 5;
const MOST: usize = 200;

pub(crate) struct Section {
    /// Where its root stands now, if it has one.
    pub(crate) page: PageId,
    /// Those its root was on before. They are held, for only by them it is found again if it goes back (W5).
    pub(crate) left: Vec<PageId>,
    pub(crate) look: Look,
    /// As the screen has them, with those of the sections in it.
    pub(crate) lines: Vec<Line>,
    /// It stands in another section.
    pub(crate) holder: Option<Holder>,
    /// `false`: the embed is gone, and only the cursor's row is left of it.
    pub(crate) stands: bool,
    /// Of what its rows were made. `None`: they are to be made again, or it stands in another.
    pub(crate) made: Option<Made>,
}

impl Section {
    /// The rows that have, or may have, something else under them than an outline.
    fn those_with_boxes(&self) -> Box<dyn Iterator<Item = &Line> + '_> {
        match &self.made {
            Some(made) if !made.is_kept => Box::new(made.boxes.iter().map(|&at| &self.lines[at])),
            _ => Box::new(self.lines.iter()),
        }
    }
}

/// The row under which a section stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Holder {
    pub(crate) section: u32,
    pub(crate) block: BlockId,
    by: By,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum By {
    /// The `nth` of those that the block's text embeds.
    Text { nth: usize, source: Source },
    /// `put_under`; in this order.
    Told(usize),
}
impl Holder {
    fn source(&self) -> Option<&Source> {
        match &self.by {
            By::Text { source, .. } => Some(source),
            By::Told(_) => None,
        }
    }
    fn place(&self) -> Option<usize> {
        match self.by {
            By::Text { .. } => None,
            By::Told(place) => Some(place),
        }
    }
}

/// What an embed showed, with those in it on the way to the cursor.
pub(crate) struct JustGone {
    sources: Vec<Source>,
    pub(crate) pages: Vec<PageId>,
}

/// What is gathered while the rows of one column's section are made.
struct Making {
    /// What the sections around show, the outermost first.
    around: Vec<Shows>,
    used: HashSet<u32>,
    left: usize,
    sought: HashSet<Source>,
    pages: HashSet<PageId>,
    /// The cursor's row is there although its block is not: what it says can change without any of these.
    is_kept: bool,
}

#[derive(PartialEq, Eq)]
enum Shows {
    Block(BlockId),
    All(PageId),
}
impl Shows {
    fn of(page: PageId, root: Option<BlockId>) -> Self {
        root.map_or(Shows::All(page), Shows::Block)
    }
}

impl Near {
    /// The section and those around it, the innermost first; for each the block in it that holds the one before.
    pub(crate) fn way_out(&self, section: u32) -> impl Iterator<Item = (u32, Option<BlockId>)> {
        let mut next = Some((section, None));
        std::iter::from_fn(move || {
            let (number, block) = next?;
            let holder = self.sections.get(&number)?.holder.as_ref();
            next = holder.map(|h| (h.section, Some(h.block)));
            Some((number, block))
        })
    }
    /// By way of an embed.
    pub(crate) fn stands_in_row(&self, section: u32, block: BlockId) -> bool {
        self.way_out(section).any(|(_, b)| b == Some(block))
    }
    pub(crate) fn stands_in(&self, section: u32, around: u32) -> bool {
        self.way_out(section).any(|(n, _)| n == around)
    }
    /// The block in this section in which the cursor is, by way of an embed.
    pub(crate) fn holds_cursor(&self, section: u32) -> Option<BlockId> {
        self.way_out(self.cursor?.section).find(|(n, _)| *n == section)?.1
    }
    /// These sections stand under that row from now on, in this order, and no others that were put there: those have a row of
    /// the column around them no more, and are to be hidden. They go when the row's section does. As long as the row isn't
    /// there they aren't seen; the row's own fold leaves them. It has an arrow, whatever is under it. `None`: nothing is put
    /// there any more.
    pub fn put_under(&mut self, section: u32, block: BlockId, parts: Option<&[u32]>) -> Shown {
        let is_known =
            if parts.is_some() { !self.put.insert((section, block)) } else { !self.put.remove(&(section, block)) };
        let there = self.told_under(section, block);
        if is_known && there == parts.unwrap_or_default() {
            return self.draw(Shown::default());
        }
        self.anew(section);
        for number in there {
            self.sections.entry(number).and_modify(|s| s.holder = None);
        }
        for (place, number) in parts.unwrap_or_default().iter().enumerate() {
            let holder = Holder { section, block, by: By::Told(place) };
            self.sections.entry(*number).and_modify(|s| s.holder = Some(holder));
        }
        self.draw(Shown::default())
    }
    fn told_under(&self, section: u32, block: BlockId) -> Vec<u32> {
        let place = |(number, s): (&u32, &Section)| {
            let holder = s.holder.as_ref().filter(|h| (h.section, h.block) == (section, block))?;
            Some((holder.place()?, *number))
        };
        let mut all: Vec<_> = self.sections.iter().filter_map(place).collect();
        all.sort_unstable();
        all.into_iter().map(|(_, number)| number).collect()
    }
    /// The queries of this section and of all that stands in it, in order. Those in what was put under a row must not be
    /// asked: two that find each other would never end.
    pub fn queries(&self, section: u32) -> Vec<QueryRow> {
        let Some(section) = self.sections.get(&section) else { return vec![] };
        let query = |line: &Line| {
            rules::counts(|cost| cost.blocks += 1);
            let said = self.sayings.last(line.block).filter(|_| !section.look.is_words)?;
            let (query, is_all) = said.query()?;
            if said.shape() == Shape::Table && self.told_around(line.section).is_some() {
                return None; // there it stays an outline
            }
            Some(QueryRow { section: line.section, block: line.block, query, is_all, folded: line.folded })
        };
        section.those_with_boxes().filter_map(query).collect()
    }
    /// The grids in this section and in all that stands in it, in order; where a query is not asked, a grid stays an outline, too.
    pub fn grids(&self, section: u32) -> Vec<Grid> {
        let Some(section) = self.sections.get(&section) else { return vec![] };
        let grid = |line: &Line| {
            let said =
                self.sayings.last(line.block).filter(|said| said.shape() == Shape::Grid && !section.look.is_words)?;
            if self.told_around(line.section).is_some() {
                return None;
            }
            let page = self.held.shown.get(self.sections.get(&line.section)?.page)?;
            let rows = grid_rows(page, page.position(line.block)?, said.kind);
            Some(Grid { section: line.section, block: line.block, folded: line.folded, rows })
        };
        section.those_with_boxes().filter_map(grid).collect()
    }
    /// The section that was put under a row, in which this one stands.
    fn told_around(&self, section: u32) -> Option<u32> {
        let is_told = |n: &u32| self.sections[n].holder.as_ref().is_some_and(|h| h.place().is_some());
        self.way_out(section).map(|(n, _)| n).find(is_told)
    }

    fn is_alone(&self, block: BlockId) -> bool {
        self.sayings.last(block).is_some_and(|s| s.is_embed())
    }
    /// The same if folding that block would hide the cursor's row.
    fn hides_cursor(&self, section: u32) -> Option<BlockId> {
        self.cursor.and_then(|c| self.hides(section, c.section, c.row))
    }
    /// The block in this section that would hide a row of a section in it if it were folded.
    pub(crate) fn hides(&self, section: u32, within: u32, row: BlockId) -> Option<BlockId> {
        let (mut number, mut row, mut is_first) = (within, row, true);
        while number != section {
            let Section { look, holder, .. } = self.sections.get(&number)?;
            let holder = holder.as_ref()?;
            is_first &= holder.place().is_some() || look.root == Some(row) && self.is_alone(holder.block);
            (number, row) = (holder.section, holder.block);
        }
        (number != within && !is_first).then_some(row)
    }
    /// The row, and those in the sections around it that hold the one before.
    pub(crate) fn way_of(&self, section: u32, row: BlockId) -> Vec<(u32, BlockId)> {
        self.way_out(section).map(|(number, block)| (number, block.unwrap_or(row))).collect()
    }
    /// Each section that stands in another, in the order of their rows under one, and the row.
    pub(crate) fn holders(&self) -> Vec<(u32, (u32, BlockId))> {
        let place = |h: &Holder| match h.by {
            By::Text { nth, .. } => nth,
            By::Told(place) => place,
        };
        let held = self.sections.iter().filter(|(_, s)| s.stands);
        let mut all: Vec<_> = held.filter_map(|(n, s)| s.holder.as_ref().map(|h| (*n, h))).collect();
        all.sort_by_key(|(_, h)| place(h));
        all.into_iter().map(|(n, h)| (n, (h.section, h.block))).collect()
    }
    pub(crate) fn is_put_there(&self, section: u32) -> bool {
        self.sections.get(&section).and_then(|s| s.holder.as_ref()).is_some_and(|h| h.place().is_some())
    }
    /// What this row embeds will not come.
    pub(crate) fn has_ended(&self, section: u32, block: BlockId) -> bool {
        let around = self.way_out(section).last().and_then(|(n, _)| self.sections.get(&n));
        let row = around.and_then(|s| s.lines.iter().find(|l| (l.section, l.block) == (section, block)));
        row.is_some_and(|l| l.ends.is_some_and(|e| e != Ends::Waiting))
    }

    /// Is the cursor's row on the screen?
    pub(crate) fn shows_cursor(&self, section: u32, block: BlockId) -> bool {
        let around = self.way_out(section).last().and_then(|(n, _)| self.sections.get(&n));
        around.is_some_and(|s| s.lines.iter().any(|l| (l.section, l.block) == (section, block)))
    }

    /// Where the cursor goes instead of the text of an embed: into its first row.
    pub(crate) fn first_row(&self, section: u32, block: BlockId, at_end: bool) -> Option<(u32, Spot)> {
        if !self.is_alone(block) {
            return None;
        }
        let is_held = |h: &Holder| (h.section, h.block) == (section, block);
        let mut all = self.sections.iter();
        let (number, inner) = all.find(|(_, s)| s.holder.as_ref().is_some_and(is_held) && !s.lines.is_empty())?;
        let root = inner.look.root?;
        let said = self.sayings.last(root).filter(|_| at_end);
        let behind = said.and_then(|s| s.gap(s.end()).behind);
        let spot = Spot { page: inner.page, block: root, behind };
        self.first_row(*number, root, at_end).or(Some((*number, spot)))
    }

    /// What is embedded and this window has to ask for (`News::BlockIs`, `News::Named`). Each is told once.
    pub fn sought(&mut self) -> Vec<Source> {
        let mut new: Vec<Source> = self.sought.iter().filter(|s| !self.asked.contains(*s)).cloned().collect();
        new.sort();
        self.asked.extend(new.iter().cloned());
        new
    }

    /// If a root has gone to another page, its section goes along; its rows stay until that page is here (W5).
    pub(crate) fn follow_roots(&mut self) {
        let numbers: Vec<u32> = self.sections.keys().copied().collect();
        numbers.into_iter().for_each(|n| self.follow_root(n));
    }
    fn follow_root(&mut self, number: u32) {
        let Some(section) = self.sections.get_mut(&number) else { return };
        let Some(root) = section.look.root else { return };
        let first = section.left.first().copied().unwrap_or(section.page);
        let now = match self.held.shown.find(first, root) {
            Stand::At { page, .. } | Stand::NotHeld(page) => page,
            Stand::Never => return,
        };
        if now != section.page {
            section.made = None;
            let left = std::mem::replace(&mut section.page, now);
            if !section.left.contains(&left) {
                section.left.push(left);
            }
        }
    }

    /// What the blocks say now that hold the cursor's row: whether they could hide it depends on that.
    fn reads_around_cursor(&mut self) {
        let Some(cursor) = self.cursor else { return };
        for (section, block) in self.way_of(cursor.section, cursor.row) {
            let page = self.sections.get(&section).and_then(|s| self.held.shown.get(s.page));
            if let Some((page, block)) = page.and_then(|p| Some((p, p.block(block)?))) {
                self.sayings.of(block, page, false);
            }
        }
    }

    /// Makes the rows of all sections, and the changes that lead to them.
    pub(crate) fn redraw(&mut self) -> Vec<Rows> {
        self.follow_roots();
        self.reads_around_cursor();
        let mut changed = Vec::new();
        let (mut used, mut sought) = (HashSet::new(), HashSet::new());
        let given: Vec<u32> = self.sections.iter().filter(|(_, s)| s.holder.is_none()).map(|(n, _)| *n).collect();
        for number in given {
            match self.changed_since(number) {
                Some(blocks) => changed.extend(self.rewrite(number, &blocks)),
                None => changed.extend(self.make_all(number)),
            }
            if let Some(made) = &self.sections[&number].made {
                used.extend(made.used.iter().copied());
                sought.extend(made.sources.iter().map(|(source, _)| source.clone()));
            }
        }
        self.touched.clear();
        self.sections.iter_mut().for_each(|(n, s)| s.stands = used.contains(n));
        // whoever put these there hides them
        used.extend(self.sections.keys().filter(|n| self.told_around(**n).is_some()));
        // the row of the cursor stays whatever becomes of the embed around it (W5)
        used.extend(self.cursor.iter().flat_map(|c| self.way_out(c.section).map(|(n, _)| n)));
        // and an embed to which an Undo may bring it back at once, as long as its block is there
        let mut inside = std::mem::take(&mut self.inside);
        for (block, (number, _)) in &mut inside {
            let gone = number.take_if(|number| {
                let holding = self.way_out(*number).find(|(_, b)| *b == Some(*block));
                let page = holding.and_then(|(n, _)| Some(self.sections.get(&n)?.page));
                page.and_then(|page| self.held.shown.block(page, *block)).is_none()
            });
            if let Some(number) = gone {
                let way = self.way_out(number).take_while(|(_, b)| *b != Some(*block));
                let way: Vec<&Section> = way.filter_map(|(n, _)| self.sections.get(&n)).collect();
                let sources = way.iter().filter_map(|s| s.holder.as_ref()?.source().cloned()).collect();
                self.just_gone = Some(JustGone { sources, pages: way.iter().map(|s| s.page).collect() });
            }
        }
        self.inside = inside;
        sought.extend(self.just_gone.iter().flat_map(|gone| gone.sources.iter().cloned()));
        for number in self.inside.values().filter_map(|(number, _)| *number) {
            let around = self.way_out(number).filter_map(|(n, _)| Some((n, self.sections.get(&n)?)));
            for (number, section) in around {
                used.insert(number);
                sought.extend(section.holder.as_ref().and_then(|h| h.source().cloned()));
            }
        }
        self.sections.retain(|n, _| used.contains(n));
        self.sources.retain(|source, _| sought.contains(source));
        self.asked.retain(|source| sought.contains(source));
        self.sought = sought.into_iter().filter(|source| !self.sources.contains_key(source)).collect();
        changed
    }

    /// Makes the rows of a column's section from nothing.
    fn make_all(&mut self, number: u32) -> Vec<Rows> {
        let Section { page, look, .. } = &self.sections[&number];
        let around = vec![Shows::of(*page, look.root)];
        let (used, sought, pages) = (HashSet::new(), HashSet::new(), HashSet::new());
        let mut making = Making { around, used, left: MOST, sought, pages, is_kept: false };
        let old = self.make(number, &mut making);
        let source = |s: Source| (self.sources.get(&s).copied(), s);
        let made = Made {
            pages: making.pages.into_iter().map(|id| (id, self.held.there(id).cloned())).collect(),
            sources: making.sought.into_iter().map(source).map(|(at, source)| (source, at)).collect(),
            used: making.used.into_iter().collect(),
            open_tasks: Default::default(),
            boxes: self.sections[&number]
                .lines
                .iter()
                .enumerate()
                .filter_map(|(at, line)| (self.shape(line.block) != Some(Shape::Outline)).then_some(at))
                .collect(),
            by: self.made_by(number),
            is_kept: making.is_kept,
        };
        let section = self.sections.get_mut(&number).expect("it was just made");
        section.made = Some(made);
        old.map_or(vec![], |old| changes(number, &old, &section.lines))
    }

    /// Makes the rows of a section with all in it; returns those it had. `None`: its page is on its way, and they stay.
    fn make(&mut self, number: u32, making: &mut Making) -> Option<Vec<Line>> {
        making.used.insert(number);
        let (id, look) = self.sections.get(&number).map(|s| (s.page, s.look.clone()))?;
        making.pages.insert(id);
        let (Some(page), Some(about)) = (self.held.shown.get(id).cloned(), self.held.about.get_mut(&id)) else {
            let inside: Vec<u32> = self.sections.keys().copied().filter(|n| self.stands_in(*n, number)).collect();
            making.sought.extend(inside.iter().filter_map(|n| self.sections[n].holder.as_ref()?.source().cloned()));
            making.used.extend(inside);
            return None;
        };
        let look = match (look.levels, look.sought.is_none()) {
            (None, true) => look,
            _ => {
                let kept = &mut self.sections.get_mut(&number)?.look;
                kept.find_root(&page);
                kept.open_levels(&page);
                kept.clone()
            }
        };
        let own = self.cursor.filter(|c| c.section == number).map(|c| c.row);
        if page.remembered_position(about.empty).is_some_and(|at| !page.row()[at].is_here()) && own != Some(about.empty)
        {
            about.empty = self.stamps.block(); // that one was a block and is gone
        }
        let empty = about.empty;
        let held = self.holds_cursor(number);
        let mut open = self.opened_for_find(number, &page);
        open.extend(self.hides_cursor(number));
        let told = self.put.iter().filter(|(section, _)| *section == number).map(|(_, block)| *block).collect();
        let is_asked = self.told_around(number).is_none();
        let (mut new, holders) =
            lines(&page, &look, number, empty, (own, held, open), (&told, is_asked), &mut self.sayings);
        self.rows_made += new.len();
        if let Some(composing) = self.composing.as_ref().filter(|c| c.section == number)
            && let Some(line) = new.iter_mut().find(|l| l.block == composing.said.block.id)
        {
            line.text = composing.said.text.clone();
        }
        if !holders.is_empty() {
            let mut all = Vec::with_capacity(new.len());
            let mut holders = holders.into_iter().peekable();
            for (at, line) in new.into_iter().enumerate() {
                match holders.next_if(|h| h.at == at) {
                    Some(holder) => self.with_embeds(line, holder.folded, own, making, &mut all),
                    None => all.push(line),
                }
            }
            new = all;
        }
        let old = std::mem::take(&mut self.sections.get_mut(&number)?.lines);
        making.is_kept |= self.keep_cursors_row(number, &old, &mut new);
        let section = self.sections.get_mut(&number)?;
        section.lines = new;
        section.made = None; // a section put under a row may previously have stood by itself
        Some(old)
    }

    /// The row of a block that holds embeds, and theirs: in its place if it says nothing else and is not being written
    /// in, else under it.
    fn with_embeds(
        &mut self,
        mut row: Line,
        is_folded: bool,
        own: Option<BlockId>,
        making: &mut Making,
        all: &mut Vec<Line>,
    ) {
        let sources = self.sayings.last(row.block).map(|s| s.embeds.clone()).unwrap_or_default();
        let mut under: Vec<Line> = Vec::new();
        for (nth, page::Embed { source, .. }) in sources.into_iter().enumerate() {
            // the first row of a page is one of its rows; that of a block is what the text names
            let holder =
                matches!(source, Source::Block(_)).then_some(Holding { section: row.section, block: row.block });
            match self.embed(Holder { section: row.section, block: row.block, by: By::Text { nth, source } }, making) {
                Ok(mut lines) => {
                    lines.iter_mut().take(1).for_each(|l| l.holder = holder);
                    under.extend(lines);
                }
                Err(ends) => row.ends = Some(ends),
            }
        }
        let (section, block, depth) = (row.section, row.block, row.depth);
        let is_in_place = own != Some(row.block) && self.is_alone(row.block) && !under.is_empty();
        let deeper = if is_in_place { depth } else { depth + 1 };
        under.iter_mut().for_each(|l| l.depth += deeper);
        let embedded: u32 = under.iter().map(|l| u32::from(l.state == RowState::Block) + l.hidden).sum();
        // the one embedded block is none of those under it: also while one writes here, and it stands below
        let itself = u32::from(self.is_alone(row.block) && embedded > 0);
        let hidden = if is_folded { row.hidden + embedded - itself } else { 0 };
        let has_children = row.has_children || under.len() > usize::from(is_in_place);
        let mut under = under.into_iter();
        let first = if is_in_place { under.next().unwrap_or(row) } else { row };
        let has_children = has_children || first.has_children;
        all.push(Line { has_children, folded: has_children && is_folded, hidden, ..first });
        // The answer's heading is drawn immediately after its holder. Keep the answer
        // there too, before any embedded rows, even when the answer has no rows yet.
        for number in self.told_under(section, block) {
            let Some(Section { page, look, .. }) = self.sections.get(&number) else { continue };
            making.around.push(Shows::of(*page, look.root));
            self.make(number, making);
            making.around.pop();
            let lines = self.sections[&number].lines.iter().cloned();
            all.extend(lines.map(|l| Line { depth: l.depth + depth + 1, ..l }));
        }
        if !is_folded {
            all.extend(under);
        }
    }

    fn embed(&mut self, holder: Holder, making: &mut Making) -> Result<Vec<Line>, Ends> {
        let source = holder.source().ok_or(Ends::Gone)?.clone();
        let found = self.sources.get(&source).copied();
        making.sought.insert(source);
        let (page, root) = found.ok_or(Ends::Waiting)?.ok_or(Ends::Gone)?;
        if making.around.contains(&Shows::of(page, root)) {
            return Err(Ends::InItself);
        }
        if making.around.len() > DEEPEST || making.left == 0 {
            return Err(Ends::TooDeep);
        }
        making.left -= 1;
        let there = self.sections.iter().find(|(_, s)| s.holder.as_ref() == Some(&holder)).map(|(n, _)| *n);
        let number = there.unwrap_or_else(|| {
            let look = Look { root, ..Look::default() };
            self.new_section(Section {
                page,
                left: vec![],
                look,
                lines: vec![],
                holder: Some(holder),
                stands: true,
                made: None,
            })
        });
        self.follow_root(number);
        making.around.push(Shows::of(page, root));
        self.make(number, making);
        making.around.pop();
        let section = &self.sections[&number];
        match self.held.shown.get(section.page) {
            None if section.lines.is_empty() => return Err(Ends::Waiting),
            // if anything is still there, it is the cursor's row
            Some(page) if section.look.part(page).is_none() => return Err(Ends::Gone),
            _ => {}
        }
        Ok(section.lines.clone())
    }
    pub(crate) fn new_section(&mut self, section: Section) -> u32 {
        self.last_section += 1;
        self.sections.insert(self.last_section, section);
        self.last_section
    }

    /// The cursor's row is there whatever has become of its block, or of the embed in which it stands (W5). What is typed
    /// there goes to the block where that is now, so the row reads as it does there.
    fn keep_cursors_row(&mut self, number: u32, old: &[Line], new: &mut Vec<Line>) -> bool {
        let Some(cursor) = self.cursor.filter(|c| self.stands_in(c.section, number)) else { return false };
        let is_it = |l: &Line| (l.section, l.block) == (cursor.section, cursor.row);
        if new.iter().any(is_it) {
            return false;
        }
        let Some(at) = old.iter().position(is_it) else { return false };
        let was = old[at].clone();
        let known =
            self.held.known_as(Spot { page: self.sections[&cursor.section].page, block: cursor.row, behind: None });
        let text = match self.held.shown.stand(known) {
            Stand::At { page, position, .. } => self.held.shown.get(page).and_then(|p| {
                let block = &p.row()[position];
                let is_words = self.sections[&cursor.section].look.is_words;
                (block.id == cursor.row && block.is_here()).then(|| self.sayings.of(block, p, is_words).text.clone())
            }),
            _ => None,
        };
        let composed = self.composing.as_ref().filter(|c| (c.section, c.said.block.id) == (cursor.section, cursor.row));
        let text = composed.map(|c| c.said.text.clone()).or(text).unwrap_or(was.text);
        let line = Line {
            text,
            state: RowState::Removed,
            folded: false,
            has_children: false,
            hidden: 0,
            holder: None,
            ends: None,
            number: None,
            ..was
        };
        new.insert(at.min(new.len()), line);
        true
    }

    /// The embeds on the screen.
    pub fn embeds(&self) -> &[Embed] {
        &self.embeds
    }
    /// Are they others than last time?
    pub(crate) fn embeds_anew(&mut self) -> bool {
        let embed = |(number, section): (&u32, &Section)| {
            let Holder { section: around, block, by } = section.holder.as_ref()?;
            let holder = Holding { section: *around, block: *block };
            let nth = match by {
                By::Text { nth, .. } => Some(*nth),
                By::Told(_) => None,
            };
            let within = self.way_out(*number).last()?.0;
            let told = self.told_around(*number);
            Some(Embed { section: *number, within, told, holder, nth, page: self.page(*number)? })
        };
        let now: Vec<Embed> = self.sections.iter().filter_map(embed).collect();
        let is_new = now != self.embeds;
        self.embeds = now;
        is_new
    }
}
