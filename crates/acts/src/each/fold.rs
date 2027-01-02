use super::Act;
use crate::Cursor;
use crate::cursor::end_of_row;
use crate::draft::{Done, Draft};
use crate::found::Found;
use page::{PropertyName, has_more_under, set_property};
use rules::{BlockId, PageId, Spot, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Hides what stands under some blocks, and shows it under others; one step, also for a whole page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Fold {
    pub page: PageId,
    pub shut: Vec<BlockId>,
    pub open: Vec<BlockId>,
}

impl Fold {
    /// Of one block, as by its bullet.
    pub fn one(page: PageId, block: BlockId, folded: bool) -> Fold {
        let (shut, open) = if folded { (vec![block], vec![]) } else { (vec![], vec![block]) };
        Fold { page, shut, open }
    }
}

impl Act for Fold {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        // the cursor goes to the uppermost of those that now hide it
        let mut hiding: Option<Found> = None;
        for (block, folded) in self.shut.iter().map(|b| (b, true)).chain(self.open.iter().map(|b| (b, false))) {
            let Some(found) = draft.find(self.page, *block)? else { continue };
            if found.is_head() || (folded && !has_some(&found)) {
                continue;
            }
            // also if it was open only as long as one was writing there (W5)
            if folded && has_cursor_under(draft, &found) && hiding.as_ref().is_none_or(|h| found.position < h.position)
            {
                hiding = draft.find(self.page, *block)?;
            }
            if found.meaning().folded() != folded {
                let patch =
                    set_property(found.block(), found.kind(), &PropertyName::COLLAPSED, folded.then_some("true"));
                draft.patch(&found, patch);
            }
        }
        if let Some(found) = hiding {
            let Some(found) = draft.find(self.page, found.id())? else { return Ok(()) };
            let row = Spot { behind: end_of_row(found.block(), &found.page, &draft.settings.quiet), ..found.spot(0) };
            draft.cursor = Some(Cursor::At(row));
        }
        Ok(())
    }
}

/// Blocks, or what its text puts there: an answer, or what it embeds.
fn has_some(found: &Found) -> bool {
    !found.children().is_empty() || has_more_under(found.block(), found.kind())
}

fn has_cursor_under(draft: &Draft, found: &Found) -> bool {
    let Cursor::At(spot) = &draft.wish.given.cursor else { return false };
    let Stand::At { page, position, .. } = draft.pages.stand(*spot) else { return false };
    page == found.page.id && (found.position + 1..found.page.end_of(found.position)).contains(&position)
}
