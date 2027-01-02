use super::Act;
use super::set_date::there;
use crate::draft::{Done, Draft};
use page::{Priority, set_priority};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The blocks get a priority, or lose it (06).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetPriority {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub priority: Option<Priority>,
}

impl Act for SetPriority {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        for found in there(draft, self.page, &self.blocks)? {
            draft.patch(&found, set_priority(found.block(), found.kind(), self.priority));
            draft.stays_before_words(&found)?;
        }
        Ok(())
    }
}
