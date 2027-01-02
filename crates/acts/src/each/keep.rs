use super::{Act, Add};
use crate::draft::{Done, Draft};
use page::{Kept, Kind, PropertyName, set_property};
use rules::PageId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// These are favorites from now on, the last ones on the page that arranges them (chapter 07). A page without a word becomes
/// such a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Keep {
    pub page: PageId,
    pub kept: Vec<Kept>,
}

impl Keep {
    fn add(&self, kind: Kind) -> Add {
        let bullet = if kind == Kind::Org { "*" } else { "-" };
        let text = self.kept.iter().map(|kept| format!("{bullet} {}\n", kept.written())).collect();
        Add { page: self.page, place: None, text, author: None, sent: None }
    }
}

impl Act for Keep {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let page = draft.page(self.page)?.clone();
        let cursor = draft.cursor.take(); // nobody goes there by it
        self.add(page.kind()).act(draft)?;
        draft.cursor = cursor;
        if page.head().says_nothing() && page.blocks().next().is_none() {
            let Some(found) = draft.find(self.page, page.head().id)? else { return Ok(()) };
            let patch = set_property(found.block(), found.kind(), &PropertyName::FAVORITES, Some("true"));
            draft.patch(&found, patch);
        }
        Ok(())
    }
}
