use crate::utf16::Said;
use crate::{Author, Ends, Holding, Row, RowState, Rows};
use page::{BlockLook, GivenId, Print, Worked, meaning, print_of};
use rules::{Block, BlockId, Page, Run, Standing};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// A row as it was last drawn.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Line {
    pub(crate) section: u32,
    pub(crate) block: BlockId,
    pub(crate) depth: u16,
    pub(crate) text: Arc<str>,
    pub(crate) look: BlockLook,
    pub(crate) folded: bool,
    pub(crate) has_children: bool,
    pub(crate) hidden: u32,
    pub(crate) state: RowState,
    pub(crate) author: Option<Author>,
    pub(crate) holder: Option<Holding>,
    pub(crate) ends: Option<Ends>,
    pub(crate) worked: Arc<[Worked]>,
    pub(crate) id: Option<GivenId>,
    pub(crate) number: Option<Number>,
}

/// Its place in a numbered list, and in how many others that list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Number {
    count: u32,
    level: usize,
}

impl Number {
    /// As Logseq has them: 1, a, i, and from the start again.
    fn said(self) -> String {
        match self.level % 3 {
            0 => format!("{}.", self.count),
            1 => format!("{}.", letters(self.count)),
            _ => format!("{}.", roman(self.count)),
        }
    }
}

/// a to z, then aa.
fn letters(mut n: u32) -> String {
    let mut said = String::new();
    while n > 0 {
        said.insert(0, char::from(b'a' + ((n - 1) % 26) as u8));
        n = (n - 1) / 26;
    }
    said
}

fn roman(mut n: u32) -> String {
    const SIGNS: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut said = String::new();
    for (worth, sign) in SIGNS {
        while n >= worth {
            said.push_str(sign);
            n -= worth;
        }
    }
    said
}

/// Counts the points of numbered lists while the blocks go by, from above to below.
#[derive(Default)]
struct Counting {
    /// Of the last block on each depth, if it is such a point.
    counts: Vec<Option<u32>>,
}

impl Counting {
    fn next(&mut self, depth: u16, is_numbered: bool) -> Option<Number> {
        let depth = usize::from(depth);
        self.counts.truncate(depth + 1);
        self.counts.resize(depth + 1, None);
        let count = is_numbered.then(|| self.counts[depth].map_or(1, |n| n + 1));
        self.counts[depth] = count;
        let level = self.counts[..depth].iter().rev().take_while(|c| c.is_some()).count();
        count.map(|count| Number { count, level })
    }
}

impl Line {
    pub(crate) fn row(&self) -> Row {
        Row {
            section: self.section,
            block: self.block,
            depth: self.depth,
            text: self.text.to_string(),
            look: self.look.clone(),
            folded: self.folded,
            has_children: self.has_children,
            hidden: self.hidden,
            state: self.state,
            author: self.author.clone(),
            holder: self.holder,
            ends: self.ends,
            worked: self.worked.to_vec(),
            id: self.id.clone(),
            number: self.number.map(Number::said),
        }
    }
}

/// What the blocks say; computed again only for blocks that have changed.
#[derive(Default)]
pub(crate) struct Sayings(
    /// Each as a whole and, where a cell shows them, only its words (`Said::is_words`).
    HashMap<(BlockId, bool), Arc<Said>>,
    /// Of a folded block only the first line is shown (the graph's setting).
    pub(crate) bool,
    /// What was typed among the words of a block while a cell shows them: it stays there, also if it reads as a state or as
    /// a property (09).
    HashMap<BlockId, Vec<Run>>,
);

impl Sayings {
    pub(crate) fn begins_words(&mut self, block: BlockId) {
        self.0.remove(&(block, true));
        self.2.remove(&block);
    }
    pub(crate) fn types_words(&mut self, block: BlockId, typed: Run) {
        self.2.entry(block).or_default().push(typed);
    }
    pub(crate) fn last(&self, block: BlockId) -> Option<&Arc<Said>> {
        self.shown(block, false).or_else(|| self.shown(block, true))
    }
    pub(crate) fn shown(&self, block: BlockId, is_words: bool) -> Option<&Arc<Said>> {
        self.0.get(&(block, is_words))
    }
    pub(crate) fn set(&mut self, said: Arc<Said>) {
        self.0.insert((said.block.id, said.is_words), said);
    }
    pub(crate) fn of(&mut self, block: &Arc<Block>, page: &Page, is_words: bool) -> Arc<Said> {
        match self.shown(block.id, is_words) {
            Some(said) if Arc::ptr_eq(&said.block, block) => said.clone(),
            _ => {
                let words = is_words.then(|| self.2.get(&block.id).map_or(&[][..], |typed| typed));
                let said = Arc::new(Said::shown(block, page.kind(), words));
                self.set(said.clone());
                said
            }
        }
    }
    pub(crate) fn keep(&mut self, wanted: impl Fn(BlockId) -> bool) {
        self.0.retain(|(block, _), _| wanted(*block));
    }
}

/// What a section shows of its page.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    /// One block with what is under it; depths count from there, and it is open unless `folds` says otherwise (W3, W11).
    pub(crate) root: Option<BlockId>,
    /// Of the root its words alone, and nothing under it: a cell of a table.
    pub(crate) is_words: bool,
    /// The root is folded if its page has it so: a result is shown as it is there.
    pub(crate) keeps_fold: bool,
    /// The root by its place, its words and the id that it has in the file, until the page is there; nothing is shown before (17, H5).
    pub(crate) sought: Option<(usize, Print, Option<GivenId>)>,
    /// Folded or open here only, against what the blocks say (W11).
    pub(crate) folds: HashMap<BlockId, bool>,
    /// Not done yet, for its page is on its way: to open so many levels, and to fold what is deeper.
    pub(crate) levels: Option<u16>,
    /// These are not shown, with all under them, but for the row of the cursor.
    pub(crate) without: HashSet<BlockId>,
}

impl Look {
    /// The part of the page's row in which its blocks stand; `None`: the root doesn't stand there.
    pub(crate) fn part(&self, page: &Page) -> Option<Range<usize>> {
        if self.sought.is_some() {
            return None;
        }
        let Some(root) = self.root else { return Some(0..page.row().len()) };
        let at = page.position(root)?;
        Some(at..if self.is_words { at + 1 } else { page.end_of(at) })
    }
    /// The block with this id; else that with these words that stands where it stood, or the only one that has them. Never
    /// another one, so none that has another id: then it stays sought.
    pub(crate) fn find_root(&mut self, page: &Page) {
        let Some((nth, print, id)) = &self.sought else { return };
        let kind = page.kind();
        let id_of = |b: &Arc<Block>| meaning(b, kind).id();
        let only = |fits: &dyn Fn(&Arc<Block>) -> bool| {
            let mut all = page.blocks().filter(|b| fits(b));
            all.next().filter(|_| all.next().is_none())
        };
        let named = id.as_ref().and_then(|_| only(&|b| id_of(b) == *id));
        let is_other = |b: &Arc<Block>| id.is_some() && id_of(b).is_some_and(|other| Some(other) != *id);
        let fits = |b: &Arc<Block>| print_of(b, kind) == *print && !is_other(b);
        let there = || page.blocks().nth(*nth).filter(|b| fits(b));
        if let Some(root) = named.or_else(there).or_else(|| only(&fits)) {
            (self.root, self.sought) = (Some(root.id), None);
        }
    }
    /// Every block that has some under it is open or folded from now on as the levels say, whatever was before. One that has
    /// none is not named: what the user writes under it is not to vanish.
    pub(crate) fn open_levels(&mut self, page: &Page) {
        let Some(part) = self.part(page) else { return };
        let Some(levels) = self.levels.take() else { return };
        let here: Vec<_> = page.row()[part].iter().filter(|b| b.is_here()).collect();
        let up = here.first().map_or(0, |b| b.depth);
        let parents = here.windows(2).filter(|w| w[1].depth > w[0].depth).map(|w| w[0]);
        self.folds = parents.map(|b| (b.id, b.depth - up >= levels)).collect();
    }
    /// Shows this block with what is under it; the way down to the one shown before is open.
    pub(crate) fn widen(&mut self, root: BlockId, page: &Page) {
        if let Some(at) = self.root.and_then(|old| page.position(old)) {
            self.folds.extend(above(page, at).into_iter().map(|b| (b, false)));
        }
        self.root = Some(root);
    }
}

/// A row whose text names embedded blocks, or under which others were put. `folded`: it is to hide them.
pub(crate) struct Holds {
    pub(crate) at: usize,
    pub(crate) folded: bool,
}

/// The rows of a section without those of the embeds in it, and which of them hold some. `own`: the block of the cursor, if
/// it is in this section; its row is there whatever has become of the block (W5). `held`: the one in whose embed it is;
/// `open`: what is open whatever it says, as that one is if folding it would hide the cursor. `told`: under
/// which others were put. `is_asked`: tables are drawn here (`queries`), so their rows are none of the outline.
pub(crate) fn lines(
    page: &Page,
    look: &Look,
    section: u32,
    empty: BlockId,
    (own, held, open): (Option<BlockId>, Option<BlockId>, HashSet<BlockId>),
    (told, is_asked): (&HashSet<BlockId>, bool),
    sayings: &mut Sayings,
) -> (Vec<Line>, Vec<Holds>) {
    let Some(part) = look.part(page) else { return (vec![], vec![]) };
    let row = &page.row()[..part.end];
    let up = look.root.map_or(0, |_| row[part.start].depth);
    let position = own.or(held).and_then(|b| page.remembered_position(b));
    let mut is_open = open;
    is_open.extend(position.map(|at| above(page, at)).unwrap_or_default());
    let mut holders = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    // how deep the folded block is under which we are, and its line
    let mut folded: Option<(u16, usize)> = None;
    // under a block that is a table: how deep its rows are, and whether this is a comment on it, which is none of them
    let mut table: Option<(u16, bool)> = None;
    let mut left_out: Option<u16> = None;
    let mut counting = Counting::default();
    for (position, block) in row.iter().enumerate().skip(part.start) {
        let is_own = own == Some(block.id) && !matches!(block.standing, Standing::Moved(_));
        let is_in_fold = folded.is_some_and(|(depth, _)| block.depth > depth);
        if block.is_here() && left_out.is_none_or(|depth| block.depth <= depth) {
            left_out = look.without.contains(&block.id).then_some(block.depth);
        }
        if let Some((_, line)) = folded.filter(|_| is_in_fold && block.is_here() && left_out.is_none()) {
            lines[line].hidden += 1;
        }
        if !is_own && (is_in_fold || left_out.is_some() || !block.is_here()) {
            continue;
        }
        let said = sayings.of(block, page, look.is_words);
        table = table.filter(|(rows, _)| block.depth >= *rows);
        if let Some((rows, is_of_comment)) = &mut table {
            if block.depth == *rows {
                *is_of_comment = said.is_comment;
            }
            if !*is_of_comment && !is_own {
                continue;
            }
        }
        if position == 0 && said.text.is_empty() && !is_own {
            continue;
        }
        let below = row[position + 1..].iter().find(|b| b.is_here());
        let has_some = below.is_some_and(|b| b.depth > block.depth) || told.contains(&block.id);
        let has_children = position > 0 && block.is_here() && has_some;
        let mut is_folded_here = false;
        if block.is_here() {
            // what is shown by itself is open, unless it is folded here or keeps its fold
            let own_fold = said.folded && (look.keeps_fold || look.root != Some(block.id));
            let folds = look.folds.get(&block.id).copied().unwrap_or(own_fold) && !is_open.contains(&block.id);
            let is_in_box = is_asked && said.is_in_box() && !is_open.contains(&block.id);
            folded = (folds && has_children).then_some((block.depth, lines.len()));
            if is_in_box && !folds && has_children && table.is_none() {
                // what has been put under it may be all that it has: then nothing of the page stands in it
                table = below.filter(|first| first.depth > block.depth).map(|first| (first.depth, false));
            }
            is_folded_here = folds;
            if position > 0 && !look.is_words && (!said.embeds.is_empty() || told.contains(&block.id)) {
                holders.push(Holds { at: lines.len(), folded: folds });
            }
        }
        let state = match position {
            0 => RowState::Head,
            _ if block.is_here() => RowState::Block,
            _ => RowState::Removed,
        };
        let depth = block.depth;
        // of a block that is shown alone nobody sees the ones it stands among
        let counts = block.is_here() && position > 0 && look.root != Some(block.id);
        let number = if counts { counting.next(depth, said.is_numbered) } else { None };
        // the first line stands where it stood, so every place in it stays; where one writes, all is there
        let cut = sayings.1 && !is_own && is_folded_here && has_children;
        let text = match cut.then(|| said.first_line()).flatten() {
            Some(end) => said.text[..end].into(),
            None => said.text.clone(),
        };
        let above =
            lines.last_mut().and_then(|l| l.author.as_mut()).filter(|a| said.author.as_deref() == Some(&*a.name));
        let begins = above.is_none();
        if let Some(above) = above {
            above.continues = true;
        }
        let author = said.author.as_deref().map(|name| Author { name: name.into(), begins, continues: false });
        let (block, look) = (block.id, said.look.clone());
        lines.push(Line {
            section,
            block,
            depth: depth.saturating_sub(up),
            text,
            look,
            folded: is_folded_here && has_children && state == RowState::Block,
            has_children,
            hidden: 0, // those that follow are counted as they go by
            state,
            author,
            holder: None,
            ends: None,
            worked: said.worked.clone(),
            id: said.id.clone().filter(|_| state == RowState::Block),
            number,
        });
    }
    if look.root.is_some() {
        return (lines, holders);
    }
    let is_empty_row = |b: BlockId| page.remembered_position(b).is_none() && b == empty;
    if page.blocks().next().is_none() && page.remembered_position(empty).is_none() || own.is_some_and(is_empty_row) {
        lines.push(Line {
            section,
            block: empty,
            depth: 0,
            text: "".into(),
            look: BlockLook::default(),
            folded: false,
            has_children: false,
            hidden: 0,
            state: RowState::Empty,
            holder: None,
            ends: None,
            worked: [].into(),
            id: None,
            number: None,
            author: None,
        });
    }
    (lines, holders)
}

/// The blocks this one is under.
pub(crate) fn above(page: &Page, position: usize) -> HashSet<BlockId> {
    let mut parents = HashSet::new();
    let mut depth = page.row()[position].depth;
    for block in page.row()[1..position.max(1)].iter().rev().filter(|b| b.is_here()) {
        if block.depth < depth {
            depth = block.depth;
            parents.insert(block.id);
        }
    }
    parents
}

/// What makes the new rows of the old ones, from the last change to the first.
pub(crate) fn changes(section: u32, old: &[Line], new: &[Line]) -> Vec<Rows> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let exchanges = page::exchanges(&old[start..old.len() - end], &new[start..new.len() - end]);
    let change = |e: &page::Exchange| Rows {
        section,
        at: start + e.old.start,
        gone: e.old.len(),
        rows: new[start + e.new.start..start + e.new.end].iter().map(Line::row).collect(),
    };
    exchanges.iter().rev().map(change).collect()
}
