use super::Act;
use crate::draft::{Done, Draft};
use page::{PropertyName, set_property};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Takes the author's name off these blocks: the user has made the words his (chapter 11). Each is named, also one under
/// another or in a fold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Unsign {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
}

impl Act for Unsign {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        for block in &self.blocks {
            if let Some(found) = draft.find(self.page, *block)?.filter(|f| f.meaning().author().is_some()) {
                draft.patch(&found, set_property(found.block(), found.kind(), &PropertyName::AUTHOR, None));
            }
        }
        Ok(())
    }
}
