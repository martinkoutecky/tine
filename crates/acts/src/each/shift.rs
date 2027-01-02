use super::Act;
use crate::arrange::{CANNOT, go};
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use rules::{BlockId, Page, PageId, Place};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

/// Up or down by one, past the end of the parent into the neighbouring one, and from day to day; where that is, the act
/// finds out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Shift {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub down: bool,
    /// The day that is shown there, if it was seen: it may be one that has no file yet, as something only names it.
    #[serde(default)]
    pub day: Option<PageId>,
}

impl Act for Shift {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let roots = draft.roots(self.page, &self.blocks)?;
        let (Some(first), Some(last)) = (roots.first(), roots.last()) else { return Ok(()) };
        if roots.iter().any(|r| draft.is_root(r)) {
            return Err(CANNOT);
        }
        let (page, parent) = (first.page.id, first.parent());
        if last.parent() != parent {
            return Err(CANNOT);
        }
        let is_edge = if self.down { last.sister_below().is_none() } else { first.sister_above().is_none() };
        if is_edge && parent.is_some() && draft.parent(first).is_none() {
            return Err(CANNOT); // beyond it the section ends (C15)
        }
        let place = if self.down {
            match (last.sister_below(), first.parent_found()) {
                (Some(next), _) => Place { page, under: parent, after: Some(next.id()) },
                (None, Some(parent)) => {
                    let next = parent.sister_below().ok_or(CANNOT)?.id();
                    draft.unfold(page, Some(next))?;
                    Place { page, under: Some(next), after: None }
                }
                (None, None) => Place { page: self.day_beside(draft, first)?.id, under: None, after: None },
            }
        } else {
            match (first.sister_above(), first.parent_found()) {
                (Some(above), _) => Place { page, under: parent, after: above.sister_above().map(|f| f.id()) },
                (None, Some(parent)) => {
                    let above = parent.sister_above().ok_or(CANNOT)?;
                    draft.unfold(page, Some(above.id()))?;
                    Place { page, under: Some(above.id()), after: above.children().last().copied() }
                }
                (None, None) => {
                    let above = self.day_beside(draft, first)?;
                    let after = above.blocks().rfind(|b| b.depth == 0).map(|b| b.id);
                    Place { page: above.id, under: None, after }
                }
            }
        };
        go(draft, &roots, place)
    }
}

impl Shift {
    fn day_beside(&self, draft: &Draft, block: &Found) -> Done<Arc<Page>> {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        // the blocks may have gone to another page since
        let seen = self.day.filter(|_| block.page.id == self.page);
        let next = || directory.day_beside(block.page.id, self.down, draft.wish.given.time.day);
        draft.page(seen.or_else(next).ok_or(CANNOT)?).cloned()
    }
}
