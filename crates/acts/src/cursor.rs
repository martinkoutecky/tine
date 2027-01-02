use page::{Quiet, meaning, row_above, row_shown_for};
use rules::{Block, BlockId, Page, PageId, Pages, Spot, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where the cursor of a window was when its user acted, and where an act leaves it (C14).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Cursor {
    /// Of a wish: nobody knows, as for a command. Of an act: it stays behind its letter, or on its blocks.
    #[default]
    Stays,
    At(Spot),
    /// Whole blocks are selected, seen on this page; or none, where the page has none left.
    Selects {
        page: PageId,
        blocks: Vec<BlockId>,
    },
}

impl Cursor {
    /// Where it is after an act that has nothing else to say about it. A row that was out of sight before keeps it (W5).
    pub fn after(&self, before: &Pages, after: &Pages, within: Option<BlockId>, quiet: &Quiet) -> Cursor {
        let now = self.in_sight(after, within, quiet);
        if now == *self || self.in_sight(before, within, quiet) != *self { Cursor::Stays } else { now }
    }

    /// The same if one can see it on these pages. Else it is as near as can be: a cursor in a text is still in a text, so
    /// that nothing that is typed next gets lost. `within`: the root of its section (C15), which is always open; `quiet`: what
    /// he doesn't see of a row, where he would write without knowing it.
    pub fn in_sight(&self, pages: &Pages, within: Option<BlockId>, quiet: &Quiet) -> Cursor {
        match self {
            Cursor::Stays => Cursor::Stays,
            Cursor::At(spot) => Cursor::At(spot_in_sight(pages, *spot, within, quiet)),
            Cursor::Selects { page, blocks } => {
                Cursor::Selects { page: *page, blocks: blocks_in_sight(pages, *page, blocks, within) }
            }
        }
    }
}

/// Else the end of the row above, else the start of the row below, else the empty row.
fn spot_in_sight(pages: &Pages, spot: Spot, within: Option<BlockId>, quiet: &Quiet) -> Spot {
    let Stand::At { page, position, .. } = pages.stand(spot) else { return spot };
    let Some(page) = pages.get(page) else { return spot };
    if is_in_sight(page, position, within) {
        return spot;
    }
    let at = |position: usize, behind| Spot { page: page.id, block: page.row()[position].id, behind };
    match row_above(page, position, within) {
        Some(above) => at(above, end_of_row(&page.row()[above], page, quiet)),
        None => at(row_below(page, position, within).unwrap_or(0), None),
    }
}

/// Else the next row, else the one above.
fn blocks_in_sight(pages: &Pages, page: PageId, blocks: &[BlockId], within: Option<BlockId>) -> Vec<BlockId> {
    let there = |stand: &Stand| match stand {
        Stand::At { page, position, .. } => Some((pages.get(*page)?, *position)),
        _ => None,
    };
    let found = pages.find_all(page, blocks);
    let stands = |s: &Stand| there(s).is_none_or(|(page, position)| is_in_sight(page, position, within));
    let standing: Vec<BlockId> = blocks.iter().zip(&found).filter(|(_, s)| stands(s)).map(|(b, _)| *b).collect();
    if !standing.is_empty() {
        return standing;
    }
    let Some((page, last)) = found.last().and_then(there) else { return vec![] };
    let beside = row_below(page, last, within).or_else(|| row_above(page, last, within));
    beside.map(|i| page.row()[i].id).into_iter().collect()
}

fn is_in_sight(page: &Page, position: usize, within: Option<BlockId>) -> bool {
    page.row()[position].is_here() && row_shown_for(page, position, within) == position
}

fn row_below(page: &Page, position: usize, within: Option<BlockId>) -> Option<usize> {
    (position + 1..page.row().len()).find(|i| is_in_sight(page, *i, within))
}

/// Behind the last letter one sees; hidden lines may follow.
pub(crate) fn end_of_row(block: &Block, page: &Page, quiet: &Quiet) -> Option<rules::Stamp> {
    block.behind(meaning(block, page.kind()).end_seen(block.text(), quiet))
}
