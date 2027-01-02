use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::set_query_title;
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The query in the block gets another title, or none if this is empty (08).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetQueryTitle {
    pub page: PageId,
    pub block: BlockId,
    pub title: String,
}

impl Act for SetQueryTitle {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        true
    }
    fn is_of_words(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let found = draft.find(self.page, self.block)?.ok_or(Stop::Refused(Reason::ChangedSince(self.block)))?;
        let patch = set_query_title(found.block(), found.kind(), &self.title);
        draft.patch(&found, patch);
        Ok(())
    }
}
