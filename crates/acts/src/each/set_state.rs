use super::Act;
use crate::draft::{Done, Draft};
use crate::task;
use page::State;
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The blocks are tasks in this state, or none any more (06).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetState {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub state: Option<State>,
}

impl Act for SetState {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        task::set(draft, self.page, &self.blocks, |_| self.state)
    }
}
