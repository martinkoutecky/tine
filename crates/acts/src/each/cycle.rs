use super::Act;
use crate::draft::{Done, Draft};
use crate::task;
use page::State;
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The key: no task, to do, doing, done, and no task again. As Logseq's key does it. A state that is not of
/// the round begins it. Each of several blocks goes on from its own, also as there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Cycle {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
}

impl Act for Cycle {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let open = task::open(draft);
        task::set(draft, self.page, &self.blocks, |now| match now {
            Some(State::Todo) => Some(State::Doing),
            Some(State::Later) => Some(State::Now),
            Some(State::Doing | State::Now) => Some(State::Done),
            Some(State::Done) => None,
            _ => Some(open),
        })
    }
}
