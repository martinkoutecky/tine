//! A grid (chapter 09): the blocks under one are its rows, the blocks under a row are its cells, in order.
use crate::{Kind, PropertyName, meaning};
use rules::{Block, BlockId, Page};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GridRow {
    pub block: BlockId,
    /// The block of the row has words of its own.
    pub says: bool,
    pub cells: Vec<BlockId>,
}

/// Of the block at this place. Comments (11) are no rows and no cells.
pub fn grid_rows(page: &Page, at: usize, kind: Kind) -> Vec<GridRow> {
    let Some(grid) = page.row().get(at) else { return vec![] };
    let is_comment = |block: &Block| {
        block.whole_text().contains("quote") && meaning(block, kind).property(&PropertyName::QUOTE).is_some()
    };
    let mut rows: Vec<GridRow> = Vec::new();
    let (mut depth, mut of_cells, mut left_out) = (None, None, None);
    for block in page.row()[at + 1..].iter().filter(|b| b.is_here()).take_while(|b| b.depth > grid.depth) {
        if left_out.is_some_and(|above| block.depth > above) {
            continue;
        }
        left_out = None;
        let is_row = block.depth <= *depth.get_or_insert(block.depth);
        let is_cell = !is_row && block.depth <= *of_cells.get_or_insert(block.depth);
        if (is_row || is_cell) && is_comment(block) {
            left_out = Some(block.depth);
        } else if is_row {
            of_cells = None;
            rows.push(GridRow { block: block.id, says: says_anything(block, kind), cells: vec![] });
        } else if is_cell && let Some(row) = rows.last_mut() {
            row.cells.push(block.id);
        }
    }
    rows
}

fn says_anything(block: &Block, kind: Kind) -> bool {
    let mut rest = block.text().to_owned();
    for hidden in meaning(block, kind).hidden(block.text()).into_iter().rev() {
        rest.replace_range(hidden, "");
    }
    !rest.trim().is_empty()
}
