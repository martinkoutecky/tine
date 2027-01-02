//! What a fold hides, for whoever draws rows or puts the cursor into one.
use crate::{Kind, PropertyName, meaning};
use rules::{Block, BlockId, Page};

pub fn is_folded(block: &Block, kind: Kind) -> bool {
    // looked at for every row: the parser is asked only if the word is there
    let word = PropertyName::COLLAPSED;
    let word = word.as_page().as_bytes();
    block.whole_text().as_bytes().windows(word.len()).any(|w| w.eq_ignore_ascii_case(word))
        && meaning(block, kind).folded()
}

/// The row one sees for this block: its own, or that of the uppermost folded block it is under. `within`: seen in the
/// section of this block, which is open there and hides nothing (W11).
pub fn row_shown_for(page: &Page, position: usize, within: Option<BlockId>) -> usize {
    let up: Vec<usize> = std::iter::successors(Some(position), |i| page.parent(*i)).collect();
    let root = up.iter().position(|i| Some(page.row()[*i].id) == within);
    let mut above = up[..root.unwrap_or(up.len())].iter().skip(1).copied().rev();
    above.find(|i| is_folded(&page.row()[*i], page.kind())).unwrap_or(position)
}

/// The next row above that one sees. What stands before the first bullet is none.
pub fn row_above(page: &Page, position: usize, within: Option<BlockId>) -> Option<usize> {
    let shown = row_shown_for(page, position, within);
    if shown != position {
        return Some(shown);
    }
    (1..position).rev().find(|i| page.row()[*i].is_here()).map(|i| row_shown_for(page, i, within))
}
