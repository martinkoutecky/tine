use super::Act;
use crate::draft::{Done, Draft};
use crate::task;
use page::State;
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The state word: from to do to doing, or later to now, and back. Any other state stays as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Switch {
    pub page: PageId,
    pub block: BlockId,
}

impl Act for Switch {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        task::set(draft, self.page, &[self.block], |now| match now {
            Some(State::Todo) => Some(State::Doing),
            Some(State::Doing) => Some(State::Todo),
            Some(State::Later) => Some(State::Now),
            Some(State::Now) => Some(State::Later),
            other => other,
        })
    }
}
