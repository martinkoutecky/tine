use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::tick_box;
use rules::{Letters, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The box of an entry in a list within a text: ticked, or no longer (03). `letters`: its signs, so that of two boxes that
/// read alike the one is meant that was pressed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Check {
    pub letters: Letters,
}

impl Act for Check {
    no_own_text!();

    fn pages(&self) -> Vec<PageId> {
        vec![self.letters.page]
    }
    fn act(&self, draft: &mut Draft) -> Done {
        draft.page(self.letters.page)?;
        for there in draft.pages.letters(&self.letters) {
            let Some(found) = draft.find(there.page, there.block)? else { continue };
            let Some(patch) = found.part(&there.runs).and_then(|part| tick_box(found.block(), found.kind(), &part))
            else {
                continue;
            };
            draft.patch(&found, [patch]);
            return Ok(());
        }
        Err(Stop::Refused(Reason::ChangedSince(self.letters.block)))
    }
}
