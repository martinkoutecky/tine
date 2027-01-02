use super::Act;
use crate::Cursor;
use crate::draft::{Done, Draft};
use page::{Direction, set_direction};
use rules::{BlockId, PageId, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// These blocks are read this way; `None`: each as its first word says. One step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetDirection {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub direction: Option<Direction>,
}

impl Act for SetDirection {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        for block in &self.blocks {
            let Some(found) = draft.find(self.page, *block)?.filter(|f| !f.is_head()) else { continue };
            let Some(patch) = set_direction(found.block(), found.kind(), self.direction) else { continue };
            let (part, behind) = (patch.part.clone(), patch.part.start + patch.text.len());
            draft.patch(&found, [patch]);
            // a letter typed next before the mark would decide instead of it
            let Cursor::At(spot) = draft.wish.given.cursor else { continue };
            let Stand::At { page, position, at } = draft.before.stand(spot) else { continue };
            if (page, position) == (found.page.id, found.position) && (part.start..=part.end).contains(&at) {
                let now = draft.find(self.page, *block)?;
                draft.cursor = now.map(|now| Cursor::At(now.spot(behind)));
            }
        }
        Ok(())
    }
}
