use super::Act;
use super::give_id::give_id;
use crate::draft::{Done, Draft};
use page::GivenId;
use rules::{BlockId, Change, Fresh, PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// These blocks stay where they are, and a reference to each comes there: they are dragged there with a key held down.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Refer {
    pub page: PageId,
    /// Each with the `id::` that it gets if it has none.
    pub blocks: Vec<(BlockId, GivenId)>,
    pub to: Place,
}

impl Act for Refer {
    fn pages(&self) -> Vec<PageId> {
        if self.page == self.to.page { vec![self.page] } else { vec![self.page, self.to.page] }
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let blocks: Vec<BlockId> = self.blocks.iter().map(|b| b.0).collect();
        let mut references = Vec::new();
        for root in draft.held(self.page, &blocks)? {
            let Some((_, new)) = self.blocks.iter().find(|b| b.0 == root.id()) else { continue };
            give_id(draft, root.page.id, root.id(), new)?;
            let id = draft.find(root.page.id, root.id())?.and_then(|f| f.meaning().id());
            let text = id.as_ref().unwrap_or(new).reference(false);
            let first = draft.stamps.take(text.len()).first;
            references.push(Fresh { id: draft.stamps.block(), depth: 0, text, first });
        }
        draft.unfold(self.to.page, self.to.under)?;
        draft.make(Change::Put { place: self.to, blocks: references });
        Ok(())
    }
}
