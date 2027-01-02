use super::Act;
use crate::arrange::{CANNOT, go};
use crate::draft::{Done, Draft};
use rules::{BlockId, PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Blocks with everything under them to another place, perhaps on another page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Move {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub to: Place,
}

impl Act for Move {
    fn pages(&self) -> Vec<PageId> {
        if self.page == self.to.page { vec![self.page] } else { vec![self.page, self.to.page] }
    }
    no_own_text!();
    fn drops(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let target = draft.page(self.to.page)?.clone();
        let roots = draft.held(self.page, &self.blocks)?;
        for root in &roots {
            let part = &root.page.row()[root.position..root.page.end_of(root.position)];
            let is_inside = part.iter().any(|b| Some(b.id) == self.to.under || Some(b.id) == self.to.after);
            if root.page.id == target.id && is_inside {
                return Err(CANNOT);
            }
        }
        if self.to.under == Some(target.head().id) {
            return Err(CANNOT);
        }
        draft.unfold(target.id, self.to.under)?;
        go(draft, &roots, self.to)
    }
}
