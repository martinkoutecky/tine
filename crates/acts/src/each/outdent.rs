use super::Act;
use crate::arrange::{CANNOT, put_under, root_ids};
use crate::draft::{Done, Draft};
use rules::{BlockId, Change, PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Each goes behind its parent. The sisters that followed come under it, or stay, by the graph's setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Outdent {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
}

impl Act for Outdent {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let mut roots = root_ids(draft, self.page, &self.blocks)?;
        while !roots.is_empty() {
            let Some(first) = draft.find(self.page, roots[0])? else { return Ok(()) };
            let (page, Some(parent)) = (first.page.id, draft.parent(&first)) else { return Err(CANNOT) };
            // sisters that stand one behind the other go together
            let below = first.followers();
            let together = 1 + roots[1..].iter().zip(&below).take_while(|(a, b)| a == b).count();
            let group: Vec<_> = roots.drain(..together).collect();
            let followers = below[together - 1..].to_vec();
            if !draft.settings.logical_outdenting && !followers.is_empty() {
                let last = group[together - 1];
                if let Some(last) = draft.find(page, last)? {
                    put_under(draft, page, followers, &last)?;
                }
            }
            let place = Place { page, under: first.grandparent(), after: Some(parent) };
            draft.make(Change::Move { page, roots: group, place });
        }
        Ok(())
    }
}
