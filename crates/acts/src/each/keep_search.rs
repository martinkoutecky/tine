use super::Act;
use super::insert_template::put;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::{Search, has_words, set_answer_look, set_property};
use rules::{PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A search gets a name (07): the page of this name holds a query that asks the same and looks the same. One that is there
/// already, under this or any other name, stays as it is, but for one without a word.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct KeepSearch {
    pub page: PageId,
    pub search: Box<Search>,
}

impl Act for KeepSearch {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let page = draft.page(self.page)?;
        if has_words(page) {
            return Err(Stop::Refused(Reason::NameIsTaken(self.page)));
        }
        if page.name.trim_matches(['/', ' ']).is_empty() {
            return Err(Stop::Refused(Reason::NoName));
        }
        let text = self.search.asks.as_text().ok_or(Stop::Refused(Reason::NotWhole))?;
        let place = Place { page: self.page, under: None, after: None };
        let new = put(draft, place, &[(0, text)])?[0];
        for (of_pages, change) in self.search.looks.changes() {
            let find = |draft: &mut Draft| draft.find(self.page, new)?.ok_or(Stop::NotHere);
            let found = find(draft)?;
            for (name, value) in set_answer_look(found.block(), found.kind(), of_pages, &change) {
                let found = find(draft)?;
                draft.patch(&found, set_property(found.block(), found.kind(), &name, value.as_deref()));
            }
        }
        Ok(())
    }
}
