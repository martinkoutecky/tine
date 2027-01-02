use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::set_language;
use rules::{Letters, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A code block gets another language, or none (03). `letters`: the line with which it begins, so that of two that begin
/// alike the one is meant that was pressed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetLanguage {
    pub letters: Letters,
    pub language: String,
}

impl Act for SetLanguage {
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
            let part = found.part(&there.runs);
            let Some(new) = part.and_then(|part| set_language(found.block(), found.kind(), &part, &self.language))
            else {
                continue;
            };
            draft.patch(&found, [new]);
            return Ok(());
        }
        Err(Stop::Refused(Reason::ChangedSince(self.letters.block)))
    }
}
