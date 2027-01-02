use super::{Act, What};
use crate::Erase;
use crate::draft::{Done, Draft};
use rules::{Letters, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Letters by which something to do was looked for in a menu go, and it is done, in one step (16, W12). It is wished for as
/// if they stood there still. Not for what only the authority does: Undo, Redo, a kept text put back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Instead {
    pub letters: Letters,
    pub then: Box<What>,
}

impl Act for Instead {
    fn pages(&self) -> Vec<PageId> {
        let mut pages = self.then.as_act().pages();
        if !pages.contains(&self.letters.page) {
            pages.push(self.letters.page);
        }
        pages
    }
    fn has_own_text(&self) -> bool {
        self.then.as_act().has_own_text()
    }
    fn drops(&self) -> bool {
        self.then.as_act().drops()
    }
    fn act(&self, draft: &mut Draft) -> Done {
        Erase { letters: self.letters.clone() }.act(draft)?;
        self.then.as_act().act(draft)
    }
}
