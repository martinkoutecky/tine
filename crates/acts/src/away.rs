//! The one way by which blocks are taken away that somebody has seen (C6): Delete, Cut, Undo and Redo ask it which of them go.
use crate::found::Found;
use rules::{Block, BlockId, Change, PageId, Pages, Stand};

pub(crate) struct Away {
    /// By page, in its order; none is empty.
    pub(crate) goes: Vec<(PageId, Vec<BlockId>)>,
    /// Those that were to go and stay.
    pub(crate) stays: Vec<BlockId>,
}

/// Of these blocks those go that are as they were seen, and no others. A block with something under it that stays, stays too: what
/// stays keeps those it was written under. `roots` as `roots_of` gives them; `seen` says of a block whether it is as it was
/// seen, or `None` if it is none of those that were.
pub(crate) fn away(roots: &[Found], seen: impl Fn(&Found, &Block) -> Option<bool>) -> Away {
    let (mut all, mut stays) = (Vec::<(PageId, Vec<BlockId>)>::new(), Vec::new());
    for root in roots.iter().rev() {
        let row = &root.page.row()[root.position..root.page.end_of(root.position)];
        let mut goes = Vec::new();
        let mut above: Option<u16> = None; // going up, of these depths the next one stays
        for block in row.iter().rev().filter(|b| b.is_here()) {
            let seen = seen(root, block);
            if seen == Some(true) && above.is_none_or(|depth| block.depth >= depth) {
                goes.push(block.id);
                continue;
            }
            above = Some(above.map_or(block.depth, |d| d.min(block.depth)));
            if seen.is_some() {
                stays.push(block.id);
            }
        }
        match all.last_mut() {
            Some((page, all)) if *page == root.page.id => all.extend(goes),
            _ => all.push((root.page.id, goes)),
        }
    }
    all.retain(|(_, blocks)| !blocks.is_empty());
    all.reverse();
    all.iter_mut().for_each(|(_, blocks)| blocks.reverse());
    stays.reverse();
    Away { goes: all, stays }
}

impl Away {
    pub(crate) fn changes(self) -> impl Iterator<Item = Change> {
        self.goes.into_iter().map(|(page, blocks)| Change::Remove { page, blocks })
    }
}

/// Those that are not under another of them, in the order of the pages; a page's head is none.
pub(crate) fn roots_of(mut found: Vec<Found>) -> Vec<Found> {
    found.retain(|f| !f.is_head());
    found.sort_by_key(|f| (f.page.id, f.position));
    let mut roots: Vec<Found> = Vec::new();
    for one in found {
        let is_under = |r: &Found| r.page.id == one.page.id && one.position < r.page.end_of(r.position);
        if !roots.last().is_some_and(is_under) {
            roots.push(one);
        }
    }
    roots
}

/// The blocks that were seen on this page, wherever they stand now, without those that are gone.
pub(crate) fn found_on(pages: &Pages, page: PageId, blocks: &[BlockId]) -> Vec<Found> {
    let found = |stand| {
        let Stand::At { page, position, .. } = stand else { return None };
        let page = pages.get(page)?;
        page.row()[position].is_here().then(|| Found { page: page.clone(), position })
    };
    pages.find_all(page, blocks).into_iter().filter_map(found).collect()
}
