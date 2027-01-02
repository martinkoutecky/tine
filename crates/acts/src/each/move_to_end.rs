use super::Act;
use crate::arrange::go;
use crate::draft::{Done, Draft};
use rules::{BlockId, PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Blocks with everything under them to the end of a page: what is the last one there, the act finds out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MoveToEnd {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub to: PageId,
}

impl Act for MoveToEnd {
    fn pages(&self) -> Vec<PageId> {
        if self.page == self.to { vec![self.page] } else { vec![self.page, self.to] }
    }
    no_own_text!();
    fn drops(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let roots = draft.roots(self.page, &self.blocks)?;
        let is_moved = |block: BlockId| roots.iter().any(|r| r.id() == block);
        let after = draft.page(self.to)?.blocks().rfind(|b| b.depth == 0 && !is_moved(b.id)).map(|b| b.id);
        go(draft, &roots, Place { page: self.to, under: None, after })
    }
}
