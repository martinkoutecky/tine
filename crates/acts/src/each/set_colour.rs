use super::Act;
use crate::draft::{Done, Draft};
use page::{PropertyName, set_property};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Gives these blocks a background colour by its name (Logseq: `background-color::`), or takes it off; one step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetColour {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub colour: Option<String>,
}

impl Act for SetColour {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let colour = self.colour.as_deref().filter(|c| !c.contains(['\n', '\r']));
        for block in &self.blocks {
            if let Some(found) = draft.find(self.page, *block)?.filter(|f| !f.is_head()) {
                draft.patch(&found, set_property(found.block(), found.kind(), &PropertyName::BACKGROUND, colour));
            }
        }
        Ok(())
    }
}
