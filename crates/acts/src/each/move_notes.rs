use super::Act;
use crate::arrange::go;
use crate::draft::{Done, Draft};
use page::{link_to, own_name};
use rules::{BlockId, By, Change, Fresh, PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// All that is written on a page goes under what stands on another one, and a link to that one stays here: a day keeps its
/// date, but not its notes (chapter 04). What the page says of itself stays, too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MoveNotes {
    pub page: PageId,
    pub to: PageId,
}

impl Act for MoveNotes {
    fn pages(&self) -> Vec<PageId> {
        vec![self.page, self.to]
    }
    no_own_text!();

    fn costs_more(&self) -> &'static [(By, &'static str)] {
        &[(By::Page, "all that is written there goes")]
    }
    fn act(&self, draft: &mut Draft) -> Done {
        if self.page == self.to {
            return Ok(());
        }
        let name = draft.directory.and_then(|d| d.name_of(self.to)).map(str::to_owned);
        let name = name.map_or_else(|| draft.page(self.to).map(|page| own_name(page)), Ok)?;
        let page = draft.page(self.page)?.clone();
        let blocks: Vec<BlockId> = page.blocks().map(|b| b.id).collect();
        let mut roots = draft.roots(self.page, &blocks)?;
        // the empty row to type in is no note
        roots.retain(|r| !r.block().whole_text().trim().is_empty() || page.end_of(r.position) > r.position + 1);
        if roots.is_empty() {
            return Ok(());
        }
        let place = draft.last_place(self.to);
        go(draft, &roots, place)?;
        let text = link_to(&name);
        let (id, first) = (BlockId(draft.stamps.take(1).first), draft.stamps.take(text.len()).first);
        let place = Place { page: self.page, under: None, after: None };
        draft.make(Change::Put { place, blocks: vec![Fresh { id, depth: 0, text, first }] });
        Ok(())
    }
}
