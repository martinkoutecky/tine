use super::Act;
use crate::draft::{Done, Draft};
use page::{Filters, PropertyName};
use rules::PageId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Narrows the list of what links to a page (chapter 04): kept in the page's own properties, as Logseq does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Filter {
    pub page: PageId,
    pub filters: Filters,
}

impl Act for Filter {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        draft.say_of_page(self.page, &PropertyName::FILTERS, self.filters.as_written().as_deref())
    }
}
