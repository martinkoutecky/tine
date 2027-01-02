use super::Act;
use crate::arrange::{CANNOT, put_under};
use crate::draft::{Done, Draft};
use crate::found::Found;
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Blocks with everything under them, in the order of the page: each goes under the sister above it, behind what stands there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Indent {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
}

impl Act for Indent {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let roots = draft.roots(self.page, &self.blocks)?;
        // sisters in a row all go under the one above the first
        for sisters in roots.chunk_by(|a, b| b.sister_above().is_some_and(|s| s.position == a.position)) {
            let Some(first) = draft.find(self.page, sisters[0].id())? else { continue };
            let is_free = !sisters.iter().any(|s| draft.is_root(s));
            let above = Some(&first).filter(|_| is_free).and_then(Found::sister_above).ok_or(CANNOT)?;
            put_under(draft, first.page.id, sisters.iter().map(Found::id).collect(), &above)?;
        }
        Ok(())
    }
}
