use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::{Heading, can_have_level, set_heading};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Makes these blocks headings of a level, or ones that follow their depth, or plain again; one step. Those that can't have a
/// level stay as they are; if none of them can, it is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetHeading {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub heading: Option<Heading>,
}

impl Act for SetHeading {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let (mut can, mut cannot) = (false, false);
        for block in &self.blocks {
            if let Some(found) = draft.find(self.page, *block)?.filter(|f| !f.is_head()) {
                if matches!(self.heading, Some(Heading::Level(_))) && !can_have_level(found.block(), found.kind()) {
                    cannot = true;
                    continue;
                }
                can = true;
                draft.patch(&found, set_heading(found.block(), found.kind(), self.heading));
                draft.stays_before_words(&found)?;
            }
        }
        if cannot && !can { Err(Stop::Refused(Reason::NoHeading)) } else { Ok(()) }
    }
}
