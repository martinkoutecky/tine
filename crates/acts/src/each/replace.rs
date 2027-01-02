use super::{Act, Erase};
use crate::Told;
use crate::draft::{Done, Draft, without};
use rules::{Change, Letters, PageId, Run};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Other words in the place of each of these (chapter 07). Where the letters no longer stand together as they were seen,
/// nothing is changed, and the user is told.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Replace {
    pub parts: Vec<Letters>,
    pub text: String,
}

impl Act for Replace {
    fn pages(&self) -> Vec<PageId> {
        let mut pages: Vec<PageId> = self.parts.iter().map(|p| p.page).collect();
        pages.sort();
        pages.dedup();
        pages
    }
    fn has_own_text(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let mut left = 0;
        for part in &self.parts {
            if !self.replace(part, draft)? {
                left += 1;
            }
        }
        let done = self.parts.len() as u32 - left;
        if done > 1 {
            draft.told.push(Told::Replaced { places: done });
        }
        if left > 0 {
            draft.told.push(Told::NotReplaced { places: left });
        }
        Ok(())
    }
}

impl Replace {
    fn replace(&self, part: &Letters, draft: &mut Draft) -> Done<bool> {
        draft.page(part.page)?;
        let there = draft.pages.letters(part);
        let [there] = &there[..] else { return Ok(false) };
        let Some(found) = draft.find(there.page, there.block)? else { return Ok(false) };
        let Some(place) = found.part(&part.runs) else { return Ok(false) };
        let count = |runs: &[Run]| runs.iter().map(|r| r.len as usize).sum::<usize>();
        let now = found.block().letters(place.clone());
        if count(&now) != count(&part.runs) || !without(&now, &part.runs).is_empty() {
            return Ok(false);
        }
        if !self.text.is_empty() {
            let first = draft.stamps.take(self.text.len()).first;
            // behind them, so that what is written on there stands behind them too when an Undo brings them back
            draft.make(Change::Type { spot: found.spot(place.end), first, text: self.text.clone() });
        }
        Erase { letters: found.these(now) }.act(draft)?;
        Ok(true)
    }
}
