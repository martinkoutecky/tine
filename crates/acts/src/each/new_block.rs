use super::Act;
use crate::Cursor;
use crate::draft::{Done, Draft};
use rules::{BlockId, PageId, Place, Spot};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// An empty block beside or under these, and the cursor in it; nothing is split.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NewBlock {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub at: NewAt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum NewAt {
    /// Before the first of them.
    Above,
    /// Behind the last of them and all that is under it.
    Behind,
    /// The last child of the last of them.
    Under,
    /// The same, as a row of its table: with the first thing that is written in it it is one step of Undo (T10).
    AsRow,
}

impl Act for NewBlock {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let roots = draft.roots(self.page, &self.blocks)?;
        let Some(found) = (if self.at == NewAt::Above { roots.first() } else { roots.last() }) else {
            return Ok(());
        };
        let (page, block) = (found.page.id, found.id());
        let under = |after| Place { page, under: Some(block), after };
        let last_child = found.children().last().copied();
        // beside the root of a section it would not be seen (C15)
        let place = match (self.at, draft.is_root(found)) {
            (NewAt::Above, true) => under(None),
            (NewAt::Behind, true) | (NewAt::Under | NewAt::AsRow, _) => under(last_child),
            (NewAt::Above, false) => Place { page, under: found.parent(), after: found.sister_above().map(|s| s.id()) },
            (NewAt::Behind, false) => Place { page, under: found.parent(), after: Some(block) },
        };
        if place.under == Some(block) && !draft.is_root(found) {
            draft.unfold(page, place.under)?;
        }
        let new = draft.stamps.block();
        draft.puts(self.page, place, new);
        draft.cursor = Some(Cursor::At(Spot { page, block: new, behind: None }));
        Ok(())
    }
}
