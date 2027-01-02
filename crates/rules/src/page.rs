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
    row: Vec<Arc<Block>>,
    /// Stamps that were given and not used, and where they lead (C4).
    leads: Vec<(Run, Spot)>,
}

impl Page {
    /// An empty page: it has a head and no block (R5).
    pub fn new(id: PageId, name: String, file: impl Into<FileOf>, head: BlockId) -> Self {
        Page::of(id, name, file, vec![Arc::new(Block::new(head, 0, String::new(), head.0))])
    }

    /// The first of the row is the head.
    pub fn of(id: PageId, name: String, file: impl Into<FileOf>, row: Vec<Arc<Block>>) -> Self {
        let FileOf(file, will_be) = file.into();
        Page { id, name, file, will_be, row: vec![], leads: vec![] }.with_row(row)
    }

    /// The same page, with this on it.
    pub fn with_row(&self, mut row: Vec<Arc<Block>>) -> Self {
        assert!(!row.is_empty(), "a page has a head");
        if !row[0].is_head() {
            row[0] = Arc::new(Block::clone(&row[0]).as_head());
        }
        let mut page = Page { row, leads: vec![], name: self.name.clone(), file: self.file.clone(), ..*self };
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
            Arc::ptr_eq(a, b) || (a.id, a.depth) == (b.id, b.depth) && (a == b || a.is_here() && b.is_here())
        };
        let both = || self.row.iter().zip(before.row.iter());
        let is_same = (&self.file, &self.name, self.row.len()) == (&before.file, &before.name, before.row.len());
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
        if !self.row[position].is_here() {
            return below().find(|(_, b)| b.is_here() || b.depth <= depth).map_or(self.row.len(), |(i, _)| i);
        }
        let mut end = position + 1;
        for (i, b) in below() {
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
        (1..position).rev().find(|i| self.row[*i].is_here() && self.row[*i].depth < depth)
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
        let below = (position + 1..self.row.len()).find(|i| self.row[*i].is_here() && self.row[*i].depth <= depth)?;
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

    pub(crate) fn change(&mut self, position: usize) -> &mut Block {
        Arc::make_mut(&mut self.row[position])
    }

    /// Where in the row a place is, and the depth there. What the place names is looked for also where it is only
    /// remembered; if one of the two is not known, the other decides, and if neither is, it is the end of the page.
    pub(crate) fn find_place(&self, place: Place) -> (usize, u16) {
        let known = |b: Option<BlockId>| b.and_then(|b| self.remembered_position(b)).filter(|&i| i > 0);
        let (under, after) = (known(place.under), known(place.after));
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
        (at, depth)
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
        let mut deepest = 0;
        for block in self.row[1..].iter_mut().filter(|b| b.standing == Standing::Here) {
            if block.depth > deepest {
                Arc::make_mut(block).depth = deepest;
            }
            deepest = block.depth + 1;
        }
    }
}

/// It only says where the block has gone.
fn is_mark(block: &Block) -> bool {
    matches!(block.standing, Standing::Moved(_))
}
