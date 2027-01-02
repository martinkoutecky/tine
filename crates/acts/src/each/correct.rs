use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::{Span, correct_clock};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A span in the time record of a task began or ended at another time (06). It stood open for a while: the span is known by
/// what it said then, and if it doesn't say that any more, nothing is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Correct {
    pub page: PageId,
    pub block: BlockId,
    pub old: Span,
    /// So many spans above it say the same.
    pub before: usize,
    pub new: Span,
}

impl Act for Correct {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let changed = || Stop::Refused(Reason::ChangedSince(self.block));
        let found = draft.find(self.page, self.block)?.ok_or_else(changed)?;
        let patch =
            correct_clock(found.block(), found.kind(), self.before, &self.old, &self.new).ok_or_else(changed)?;
        draft.patch(&found, Some(patch));
        Ok(())
    }
}
