use crate::looked::counts;
use crate::{Block, BlockId, PageId, Place, Run, Seat, Spot, Stamp, Standing};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum Kind {
    Markdown,
    Org,
}

impl Kind {
    /// By the end of the file's name; `None` if a file of this name is no page.
    pub fn of(path: &str) -> Option<Kind> {
        let (_, end) = path.rsplit_once('.')?;
        match end.to_ascii_lowercase().as_str() {
            "md" | "markdown" => Some(Kind::Markdown),
            "org" => Some(Kind::Org),
            _ => None,
        }
    }
    /// As lsdoc calls it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Markdown => "md",
            Kind::Org => "org",
        }
    }
}

/// A page is made with its file, or with what that will be.
pub struct FileOf(Option<String>, Kind);

impl From<&str> for FileOf {
    fn from(path: &str) -> Self {
        FileOf(Some(path.to_owned()), Kind::of(path).unwrap_or(Kind::Markdown))
    }
}
impl From<Kind> for FileOf {
    fn from(will_be: Kind) -> Self {
        FileOf(None, will_be)
    }
}

/// A page as a row of blocks, each with a depth. The first of the row is the head: everything before the first bullet.
/// It is always there, perhaps empty; nothing stands above or under it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Page {
    pub id: PageId,
    /// The name it was first mentioned by, or that of its file; a title in the head goes before it (P6).
    pub name: String,
    /// Path in the graph; `None` as long as the page has no file.
    pub file: Option<String>,
    /// What its file will be as long as it has none.
    pub will_be: Kind,
    /// Each change of the page copies this list, not what is in it: 19 of the 22 µs that a letter takes on 4,000 blocks. It would
    /// matter at some 40,000 (0.2 ms); then a list in parts of 64, with an index by id, ends it.
    row: Vec<Arc<Block>>,
    /// Stamps that were given and not used, and where they lead (C4).
    leads: Vec<(Run, Spot)>,
    /// Only these are held, with all under them and what they stand under, and the head; `None`: all is.
    pieces: Option<Vec<BlockId>>,
}

impl Page {
    /// An empty page: it has a head and no block (R5).
    pub fn new(id: PageId, name: String, file: impl Into<FileOf>, head: BlockId) -> Self {
        Page::of(id, name, file, vec![Arc::new(Block::new(head, 0, String::new(), head.0))])
    }

    /// The first of the row is the head.
    pub fn of(id: PageId, name: String, file: impl Into<FileOf>, row: Vec<Arc<Block>>) -> Self {
        let FileOf(file, will_be) = file.into();
        Page { id, name, file, will_be, row: vec![], leads: vec![], pieces: None }.with_row(row)
    }

    /// The same page, with this on it.
    pub fn with_row(&self, mut row: Vec<Arc<Block>>) -> Self {
        assert!(!row.is_empty(), "a page has a head");
        if !row[0].is_head() {
            row[0] = Arc::new(Block::clone(&row[0]).as_head());
        }
        let (name, file) = (self.name.clone(), self.file.clone());
        let mut page = Page { row, leads: vec![], pieces: None, name, file, ..*self };
        page.settle();
        page
    }

    /// What stays under the old name and in the old file when the page gets another: nothing to be seen, but it knows where
    /// each block and letter has gone. What another program still has of them in that file is not taken for new.
    pub fn left_behind(&self, id: PageId, name: String) -> Self {
        let mut head = self.head().showing();
        let runs: Vec<Run> = head.stretches().iter().map(|s| s.run).collect();
        head.take(&runs, Seat { page: self.id, block: head.id });
        let mark = |b: &Arc<Block>| if is_mark(b) { b.clone() } else { Arc::new(b.moved(self.id)) };
        let row = std::iter::once(Arc::new(head)).chain(self.row[1..].iter().map(mark)).collect();
        Page { id, name, file: None, will_be: self.kind(), ..self.with_row(row) }
    }

    /// What its file is, or will be.
    pub fn kind(&self) -> Kind {
        self.file.as_deref().and_then(Kind::of).unwrap_or(self.will_be)
    }

    /// This page gets the file that the other one had, and with it what that knows of the blocks that stood there: where each
    /// is now. What another program still has of them is not taken for a block of this page then. `None`: nothing new to it.
    pub fn with_marks_of(&self, had: &Page) -> Option<Page> {
        let known: HashSet<BlockId> = self.row.iter().map(|b| b.id).collect();
        let is_news = |b: &&Arc<Block>| !known.contains(&b.id) && b.standing != Standing::Moved(self.id);
        let mark = |b: &Arc<Block>| if is_mark(b) { b.clone() } else { Arc::new(b.moved(had.id)) };
        let marks: Vec<Arc<Block>> = had.row[1..].iter().filter(is_news).map(mark).collect();
        (!marks.is_empty()).then(|| Page { row: [&self.row[..], &marks].concat(), ..self.clone() })
    }

    /// What somebody has of it who holds only these blocks, each with all under it and what it stands under. Of a page that is
    /// cut already, the same again after a change.
    pub fn cut(&self, pieces: &[BlockId]) -> Page {
        let len = self.row.len();
        // of what is held: how deep a block could be at most that stands behind it and isn't
        let mut next: Vec<Option<u16>> = vec![None; len];
        next[0] = Some(0);
        for at in self.remembered_positions(pieces).into_iter().flatten().filter(|at| *at > 0) {
            if !self.row[at].stands() {
                next[at] = next[at].or(Some(NO_MATTER)); // that it has gone, and about where
                continue;
            }
            let depth = self.row[at].depth;
            let end = self.end_of(at);
            next[at..end].iter_mut().for_each(|n| *n = Some(n.map_or(depth, |n| n.min(depth))));
            for over in std::iter::successors(self.parent(at), |i| self.parent(*i)) {
                next[over] = next[over].or(Some(self.row[over].depth + 1));
            }
        }
        let mut row: Vec<Arc<Block>> = Vec::new();
        let (mut first, mut is_gap_told) = (0, false);
        let mut left_out: HashSet<BlockId> = HashSet::new();
        for (block, next) in self.row.iter().zip(next) {
            if let Some(next) = next {
                row.push(block.clone());
                if block.stands() || next != NO_MATTER {
                    (first, is_gap_told) = (next, false);
                }
                continue;
            }
            if block.stands() && self.pieces.is_some() {
                crate::beyond::misses(); // an act has put it out of sight
            }
            if !self.leads.is_empty() {
                left_out.insert(block.id);
            }
            if !is_gap_told {
                let is_same = block.is_gap() && block.depth == first;
                row.push(if is_same { block.clone() } else { Arc::new(Block::beyond(first)) });
                is_gap_told = true; // one between two that stand, however many marks are there
            }
        }
        // A block that began on another page and stands here now, out of sight: the lead would send one back and forth.
        let is_held = |to: &Spot| !left_out.contains(&to.block);
        let leads = self.leads.iter().filter(|(_, to)| is_held(to)).copied().collect();
        let (name, file) = (self.name.clone(), self.file.clone());
        Page { row, leads, pieces: Some(pieces.to_vec()), name, file, ..*self }
    }
    /// The same pieces of another state of the page.
    pub fn as_cut(&self, whole: &Page) -> Page {
        self.pieces.as_ref().map_or_else(|| whole.clone(), |p| whole.cut(p))
    }
    /// Is the block held, or remembered, as part of one of these, which were asked for?
    pub fn holds(&self, block: BlockId, asked: impl Fn(BlockId) -> bool) -> bool {
        let Some(at) = self.remembered_position(block) else { return false };
        let is_under = |i: usize| self.row[i].stands() && asked(self.row[i].id) && at < self.end_of(i);
        crate::watched(|| (1..=at).rev().any(is_under)).0
    }
    pub fn pieces(&self) -> Option<&[BlockId]> {
        self.pieces.as_deref()
    }
    /// What stands first on the page is not held.
    pub fn begins_beyond(&self) -> bool {
        self.row[1..].iter().find(|b| b.stands() || b.is_gap()).is_some_and(|b| b.is_gap())
    }

    pub fn head(&self) -> &Arc<Block> {
        &self.row[0]
    }
    /// Its file would be empty: it has no block, and its head says nothing.
    pub fn says_nothing(&self) -> bool {
        self.head().says_nothing() && self.blocks().next().is_none()
    }
    /// The whole row: the head, the blocks, and those that are remembered in their place (R3).
    pub fn row(&self) -> &[Arc<Block>] {
        &self.row
    }
    /// All that stands on the page, the head first, which may be empty: for whoever looks through a whole page.
    pub fn with_head(&self) -> impl Iterator<Item = &Arc<Block>> {
        std::iter::once(self.head()).chain(self.blocks())
    }
    /// The blocks that stand on the page, without the head.
    pub fn blocks(&self) -> impl DoubleEndedIterator<Item = &Arc<Block>> {
        self.row[1..].iter().filter(|b| b.is_here())
    }
    /// The numbers of the blocks that are otherwise than before. `None`: the row itself is, or what the page is called.
    pub fn differing(&self, before: &Page) -> Option<Vec<usize>> {
        let stands = |(a, b): (&Arc<Block>, &Arc<Block>)| {
            Arc::ptr_eq(a, b) || (a.id, a.depth) == (b.id, b.depth) && (a == b || a.stands() && b.stands())
        };
        let both = || self.row.iter().zip(before.row.iter());
        let is_called = (&self.file, &self.name) == (&before.file, &before.name);
        let is_same = is_called && (self.row.len(), &self.pieces) == (before.row.len(), &before.pieces);
        (is_same && both().all(stands))
            .then(|| both().enumerate().filter(|(_, (a, b))| !Arc::ptr_eq(a, b)).map(|(i, _)| i).collect())
    }
    /// The number in the row of a block that stands on the page.
    pub fn position(&self, block: BlockId) -> Option<usize> {
        self.remembered_position(block).filter(|&i| self.row[i].is_here())
    }
    /// The same of many, found in one go.
    pub fn positions(&self, blocks: &[BlockId]) -> Vec<Option<usize>> {
        let found = self.remembered_positions(blocks).into_iter();
        found.map(|i| i.filter(|&i| self.row[i].is_here())).collect()
    }
    pub fn block(&self, block: BlockId) -> Option<&Arc<Block>> {
        self.position(block).map(|i| &self.row[i])
    }
    /// Also of one that only was on the page: removed, or gone to another one, where it has its words (R3).
    pub fn remembered_position(&self, block: BlockId) -> Option<usize> {
        counts(|l| l.searches += 1);
        self.row.iter().position(|b| b.id == block)
    }
    pub fn remembered_positions(&self, blocks: &[BlockId]) -> Vec<Option<usize>> {
        if let [block] = blocks {
            return vec![self.remembered_position(*block)];
        }
        counts(|l| l.searches += 1);
        let mut numbers: HashMap<BlockId, Option<usize>> = blocks.iter().map(|b| (*b, None)).collect();
        for (i, block) in self.row.iter().enumerate() {
            numbers.entry(block.id).and_modify(|n| *n = n.or(Some(i)));
        }
        blocks.iter().map(|b| numbers[b]).collect()
    }
    pub fn remembered_block(&self, block: BlockId) -> Option<&Arc<Block>> {
        self.remembered_position(block).map(|i| &self.row[i])
    }

    /// The end, in the row, of what stands under the block with this number; what is remembered between belongs to it.
    pub fn end_of(&self, position: usize) -> usize {
        self.end_at(position, self.row[position].depth)
    }

    /// As if the block had this depth.
    fn end_at(&self, position: usize, depth: u16) -> usize {
        let below = || self.row.iter().enumerate().skip(position + 1);
        if !self.row[position].stands() {
            let is_other = |b: &Block| b.is_gap() || b.is_here() || b.depth <= depth;
            return below().find(|(_, b)| is_other(b)).map_or(self.row.len(), |(i, _)| i);
        }
        let mut end = position + 1;
        for (i, b) in below() {
            if b.is_gap() {
                if b.depth > depth {
                    crate::beyond::reaches();
                }
                break;
            }
            match (b.is_here(), b.depth > depth) {
                (true, false) => break,
                (true, true) => end = i + 1,
                // what was removed right under it is its own; behind a sister that was removed it is hers, unless more follows
                (false, is_deeper) if is_deeper && end == i => end = i + 1,
                (false, _) => {}
            }
        }
        end
    }

    /// The block above with a smaller depth. Like the next two it says its number in the row, so that nobody has to look
    /// for it again.
    pub fn parent(&self, position: usize) -> Option<usize> {
        let depth = self.row[position].depth;
        if depth == 0 {
            return None;
        }
        let is_over = |b: &Block| {
            counts(|l| l.blocks += 1);
            b.stands() && b.depth < depth
        };
        (1..position).rev().find(|i| is_over(&self.row[*i])) // past gaps: it is held
    }

    /// The nearest block above under the same parent.
    pub fn sister_above(&self, position: usize) -> Option<usize> {
        let depth = self.row[position].depth;
        let above = (1..position).rev().find(|i| self.row[*i].is_here() && self.row[*i].depth <= depth)?;
        (self.row[above].depth == depth).then_some(above)
    }

    /// The nearest block below under the same parent.
    pub fn sister_below(&self, position: usize) -> Option<usize> {
        let depth = self.row[position].depth;
        let is_last = |b: &Block| b.is_gap() && b.depth < depth;
        let is_next = |b: &Block| is_last(b) || b.is_here() && b.depth <= depth;
        let below = (position + 1..self.row.len()).find(|i| is_next(&self.row[*i]))?;
        (position > 0 && self.row[below].depth == depth).then_some(below)
    }

    pub fn place_of(&self, position: usize) -> Place {
        let (under, after) = (self.parent(position), self.sister_above(position));
        Place { page: self.id, under: under.map(|i| self.row[i].id), after: after.map(|i| self.row[i].id) }
    }

    pub(crate) fn lead(&self, stamp: Stamp) -> Option<Spot> {
        self.leads.iter().rev().find(|(run, _)| run.holds(stamp)).map(|(_, to)| *to)
    }
    /// The other page on which a block has begun that was wished for on this one.
    pub(crate) fn began_on(&self, block: BlockId) -> Option<PageId> {
        self.lead(block.0).filter(|to| to.block == block && to.page != self.id).map(|to| to.page)
    }
    pub(crate) fn add_lead(&mut self, stamps: Run, to: Spot) {
        self.leads.push((stamps, to));
    }

    /// A block that was taken away lay over some that stay, or comes back: does it touch what isn't held? Then how deep the others
    /// stand now, or this one, only the whole row says.
    pub(crate) fn is_at_a_gap(&self, position: usize) -> bool {
        if self.pieces.is_none() {
            return false;
        }
        let is_any = |b: &&Arc<Block>| b.stands() || b.is_gap();
        let depth = self.row[position].depth;
        let (above, below) = (self.row[1..position].iter().rfind(is_any), self.row[position + 1..].iter().find(is_any));
        let comes = self.row[position].is_here();
        above.is_some_and(|b| b.is_gap()) && (comes || depth > 0 || below.is_some_and(|b| b.depth > depth))
            || below.is_some_and(|b| b.is_gap() && (comes || b.depth > depth))
    }

    pub(crate) fn change(&mut self, position: usize) -> &mut Block {
        Arc::make_mut(&mut self.row[position])
    }

    /// Where in the row a place is, and the depth there. What the place names is looked for also where it is only
    /// remembered; if one of the two is not known, the other decides, and if neither is, it is the end of the page.
    /// `None`: that is not held.
    pub(crate) fn find_place(&self, place: Place) -> Option<(usize, u16)> {
        let known = |b: Option<BlockId>| b.and_then(|b| self.remembered_position(b)).filter(|&i| i > 0);
        let (under, after) = (known(place.under), known(place.after));
        if self.pieces.is_some() && (under.is_some(), after.is_some()) != (place.under.is_some(), place.after.is_some())
        {
            crate::beyond::misses();
            return None;
        }
        let depth = match (place.under, under, after) {
            (None, ..) => 0,
            (_, Some(u), _) => self.row[u].depth + 1,
            (_, None, Some(a)) => self.row[a].depth,
            (_, None, None) => 0,
        };
        let end = under.map_or(self.row.len(), |u| self.end_of(u));
        let at = match after {
            Some(a) if under.is_none_or(|u| u < a && a < end) => self.end_at(a, depth),
            _ if place.after.is_some() || (place.under.is_some() && under.is_none()) => end,
            _ => under.unwrap_or(0) + 1,
        };
        Some((at, depth))
    }

    pub(crate) fn insert(&mut self, at: usize, blocks: Vec<Arc<Block>>) {
        self.row.splice(at..at, blocks);
    }

    /// Takes a block out with all that belongs to it. If they go `to` another page, a mark stays where each stood, and the
    /// marks of those that went before stay as well.
    pub(crate) fn take_out(&mut self, position: usize, to: Option<PageId>) -> Vec<Arc<Block>> {
        let part = position..self.end_of(position);
        let Some(to) = to else { return self.row.drain(part).collect() };
        let marks: Vec<_> =
            self.row[part.clone()].iter().map(|b| if is_mark(b) { b.clone() } else { Arc::new(b.moved(to)) }).collect();
        self.row.splice(part, marks).filter(|b| !is_mark(b)).collect()
    }

    /// Takes this one block out.
    pub(crate) fn pick(&mut self, position: usize) -> Arc<Block> {
        self.row.remove(position)
    }

    pub(crate) fn forget_marks(&mut self, coming: &[Arc<Block>]) {
        self.row.retain(|b| !matches!(b.standing, Standing::Moved(_)) || coming.iter().all(|c| c.id != b.id));
    }

    /// No block is more than one deeper than the one before it (R6).
    pub(crate) fn settle(&mut self) {
        counts(|l| l.searches += 1);
        let (mut deepest, mut is_moved) = (0, false);
        for block in self.row[1..].iter_mut().filter(|b| b.stands() || b.is_gap()) {
            if block.is_gap() {
                if is_moved {
                    crate::beyond::misses(); // so may those be that aren't held
                }
                deepest = NO_MATTER; // behind a gap it is as deep as it was
                continue;
            }
            is_moved = block.depth > deepest;
            if is_moved {
                Arc::make_mut(block).depth = deepest;
            }
            deepest = block.depth + 1;
        }
    }
}

const NO_MATTER: u16 = u16::MAX;

/// It only says where the block has gone.
fn is_mark(block: &Block) -> bool {
    matches!(block.standing, Standing::Moved(_))
}
