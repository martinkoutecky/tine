use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::resized;
use rules::{Letters, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A picture in a text gets another size (03). `letters`: its link with what stands behind it, so that of two that read alike the
/// one is meant that was pulled. `width`: in hundredths of the room its row has; without it, its own size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Resize {
    pub letters: Letters,
    pub width: Option<u32>,
}

impl Act for Resize {
    no_own_text!();

    fn pages(&self) -> Vec<PageId> {
        vec![self.letters.page]
    }
    fn is_of_words(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        draft.page(self.letters.page)?;
        for there in draft.pages.letters(&self.letters) {
            let Some(found) = draft.find(there.page, there.block)? else { continue };
            let width = self.width.map(|width| width.clamp(1, 100));
            let part = found.part(&there.runs);
            let Some(new) = part.and_then(|part| resized(found.block(), found.kind(), &part, width)) else { continue };
            draft.patch(&found, new);
            return Ok(());
        }
        Err(Stop::Refused(Reason::ChangedSince(self.letters.block)))
    }
}
