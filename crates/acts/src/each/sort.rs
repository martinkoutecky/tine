use super::Act;
use crate::draft::{Done, Draft};
use rules::{BlockId, Change, Edit, PageId, Place};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use ts_rs::TS;

/// What stands directly under these blocks gets an order, each with everything under it. Which one, the window says by the
/// names it has seen: only there it is known how the user's language sorts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Sort {
    pub lists: Vec<Sorted>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Sorted {
    pub page: PageId,
    pub under: BlockId,
    /// All that was seen directly under it, the first first.
    pub blocks: Vec<BlockId>,
}

impl Act for Sort {
    fn pages(&self) -> Vec<PageId> {
        let mut pages: Vec<PageId> = self.lists.iter().map(|l| l.page).collect();
        pages.sort_unstable();
        pages.dedup();
        pages
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        for list in &self.lists {
            let Some(under) = draft.find(list.page, list.under)?.filter(|f| !f.is_head()) else { continue };
            let (page, parent) = (under.page.id, Some(under.id()));
            let stand = under.children();
            let wanted = in_order(&stand, &list.blocks);
            let stay = longest_in_order(&stand, &wanted);
            let mut after = None;
            let mut moves = Vec::new();
            for block in wanted {
                if !stay.contains(&block) {
                    moves.push(Change::Move { page, roots: vec![block], place: Place { page, under: parent, after } });
                }
                after = Some(block);
            }
            draft.make_all(Edit(moves));
        }
        Ok(())
    }
}

/// Those that stand there now, in the order that was wished for. One that nobody had seen stays behind the one it stands behind.
fn in_order(stand: &[BlockId], seen: &[BlockId]) -> Vec<BlockId> {
    let is_here: HashSet<BlockId> = stand.iter().copied().collect();
    let mut known = HashSet::new();
    let seen: Vec<BlockId> = seen.iter().copied().filter(|b| is_here.contains(b) && known.insert(*b)).collect();
    let mut behind: HashMap<Option<BlockId>, Vec<BlockId>> = HashMap::new();
    let mut last = None;
    for block in stand {
        if known.contains(block) {
            last = Some(*block);
        } else {
            behind.entry(last).or_default().push(*block);
        }
    }
    let mut with_new = |block: Option<BlockId>| block.into_iter().chain(behind.remove(&block).unwrap_or_default());
    std::iter::once(None).chain(seen.into_iter().map(Some)).flat_map(|b| with_new(b).collect::<Vec<_>>()).collect()
}

/// As many as can stay where they are, so that no more is moved than has to be.
fn longest_in_order(stand: &[BlockId], wanted: &[BlockId]) -> HashSet<BlockId> {
    let place: HashMap<BlockId, usize> = stand.iter().enumerate().map(|(i, b)| (*b, i)).collect();
    // for each length the row that ends earliest: its last one; and for each block the one before it in its row
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(wanted.len());
    for (i, block) in wanted.iter().enumerate() {
        let length = ends.partition_point(|end| place[&wanted[*end]] < place[block]);
        before.push(length.checked_sub(1).map(|l| ends[l]));
        if length == ends.len() { ends.push(i) } else { ends[length] = i }
    }
    std::iter::successors(ends.last().copied(), |i| before[*i]).map(|i| wanted[i]).collect()
}
