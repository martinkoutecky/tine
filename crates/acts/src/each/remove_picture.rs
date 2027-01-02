use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::without_picture;
use rules::{Letters, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A picture goes out of a text, and its file into the trash if nothing else links to it (03). `letters`: as for `Resize`.
/// `file`: its way from the graph's folder. The act takes the link; the core does the rest when the page is saved without it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RemovePicture {
    pub letters: Letters,
    pub file: String,
}

impl Act for RemovePicture {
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
            let out = |part| without_picture(found.block(), found.kind(), &part, &self.file);
            let Some(patch) = found.part(&there.runs).and_then(out) else { continue };
            draft.patch(&found, [patch]);
            return Ok(());
        }
        Err(Stop::Refused(Reason::ChangedSince(self.letters.block)))
    }
}
