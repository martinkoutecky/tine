use super::Act;
use crate::Told;
use crate::draft::{Done, Draft};
use page::{State, astray};
use rules::{BlockId, By, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The cursor leaves the block, which gets its file form (P4), also that of the head. `state`: the one it had when the cursor came (C7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Leave {
    pub page: PageId,
    pub block: BlockId,
    pub state: Option<State>,
    /// At so many places the head had what is `page::astray` when the cursor came.
    pub astray: u32,
}

impl Act for Leave {
    on_its_page!();
    no_own_text!();
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        super::READS_BELOW
    }
    fn act(&self, draft: &mut Draft) -> Done {
        draft.leaves(self.block);
        if let Some(found) = draft.find(self.page, self.block)? {
            let astray = astray(found.block(), found.kind());
            draft.told.extend((astray.places > self.astray).then_some(Told::NoProperty { all: astray.breaks_all }));
        }
        draft.formed(self.page, self.block)?;
        // an act has started it since the cursor came, perhaps in another window
        let runs = draft.find(self.page, self.block)?.is_some_and(|f| f.meaning().clocks.iter().any(|c| c.runs));
        if !runs {
            draft.clocked(self.page, self.block, self.state)?;
        }
        draft.heads(self.page, self.block)
    }
}
