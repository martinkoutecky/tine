use super::Act;
use crate::draft::{Done, Draft};
use page::{PropertyName, set_property};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Blocks become points of a numbered list, or are none any more. The numbers stand nowhere: the window counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Number {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    /// `None`: they are none any more if all are such points, else all become some.
    pub on: Option<bool>,
}

impl Act for Number {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let mut found = Vec::new();
        for block in &self.blocks {
            found.extend(draft.find(self.page, *block)?.filter(|f| !f.is_head()));
        }
        let on = self.on.unwrap_or_else(|| !found.iter().all(|f| f.meaning().is_numbered()));
        for one in found {
            draft.patch(&one, set_property(one.block(), one.kind(), &PropertyName::NUMBERED, on.then_some("number")));
        }
        Ok(())
    }
}
