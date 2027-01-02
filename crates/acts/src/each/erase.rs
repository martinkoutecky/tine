use super::Act;
use crate::draft::{Done, Draft};
use rules::{Change, Letters, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Letters go: a selection, or the one beside the cursor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Erase {
    pub letters: Letters,
}

impl Act for Erase {
    fn pages(&self) -> Vec<PageId> {
        vec![self.letters.page]
    }
    no_own_text!();
    fn is_of_words(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        draft.page(self.letters.page)?;
        draft.make(Change::Erase { letters: self.letters.clone() });
        Ok(())
    }
}
