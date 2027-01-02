use super::Act;
use crate::draft::{Done, Draft};
use crate::task;
use page::State;
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The box in front of a task: finishes it, or opens it again. A block that is no task becomes one that is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Tick {
    pub page: PageId,
    pub block: BlockId,
}

impl Act for Tick {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let open = task::open(draft);
        task::set(draft, self.page, &[self.block], |now| {
            Some(if now.is_some_and(|s| !s.is_open()) { open } else { State::Done })
        })
    }
}
