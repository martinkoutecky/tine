use super::Act;
use crate::draft::{Done, Draft};
use page::{GivenId, PropertyName, set_property};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// These blocks get these `id::`, so that references can lead to them; one that has an id keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GiveId {
    pub page: PageId,
    pub ids: Vec<(BlockId, GivenId)>,
}

impl Act for GiveId {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        for (block, id) in &self.ids {
            give_id(draft, self.page, *block, id)?;
        }
        Ok(())
    }
}

pub(super) fn give_id(draft: &mut Draft, page: PageId, block: BlockId, id: &GivenId) -> Done {
    let found = draft.find(page, block)?.filter(|f| !f.is_head() && f.meaning().id().is_none());
    if let Some(found) = found {
        let patch = set_property(found.block(), found.kind(), &PropertyName::ID, Some(id.as_written()));
        draft.patch(&found, patch);
    }
    Ok(())
}
