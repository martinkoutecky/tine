use super::Act;
use super::delete::{remove, tell_links};
use crate::Seen;
use crate::draft::{Done, Draft};
use crate::links::lead_nowhere;
use rules::{Change, PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One block goes, and what stood under it takes its place: a heading among the favorites (chapter 07). If its words were
/// others when they were seen, all stays as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TakeOut {
    pub page: PageId,
    pub block: Seen,
}

impl Act for TakeOut {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let Some(found) = draft.find(self.page, self.block.block)?.filter(|f| !f.is_head()) else { return Ok(()) };
        if page::print_of(found.block(), found.kind()) == self.block.print && !found.children().is_empty() {
            let place = Place { page: found.page.id, under: found.parent(), after: Some(found.id()) };
            draft.make(Change::Move { page: found.page.id, roots: found.children(), place });
        }
        remove(draft, self.page, &[self.block])?;
        tell_links(draft, lead_nowhere);
        Ok(())
    }
}
