use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop, without};
use page::{Named, Patch, link_to};
use rules::{Letters, PageId, Run};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Makes a link to a page of each of these places, which say its name already (chapter 04: unlinked references).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LinkMentions {
    /// The page, by a name of it.
    #[ts(as = "page::PageName")]
    pub to: String,
    /// In one block, as they were seen.
    pub letters: Vec<Letters>,
}

impl Act for LinkMentions {
    fn pages(&self) -> Vec<PageId> {
        self.letters.first().map(|l| l.page).into_iter().collect()
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let Some(Letters { page, block, .. }) = self.letters.first() else { return Ok(()) };
        let changed = || Stop::Refused(Reason::ChangedSince(*block));
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        let Some(found) = draft.find(*page, *block)? else { return Err(changed()) };
        let settings = draft.settings;
        // what stands there now says what can be a link: it may stand in code or in another link since
        let there = Named::of(&self.to, directory, settings).in_block(found.block(), found.kind(), settings);
        let mut parts = Vec::new();
        for Letters { runs, .. } in &self.letters {
            let count = |runs: &[Run]| runs.iter().map(|r| r.len as usize).sum::<usize>();
            let is_it = |part: &std::ops::Range<usize>| {
                let now = found.block().letters(part.clone());
                count(&now) == count(runs)
                    && without(&now, runs).is_empty()
                    && there.iter().any(|m| m.can_link && m.part == *part)
            };
            parts.push(found.part(runs).filter(is_it).ok_or_else(changed)?);
        }
        parts.sort_by_key(|part| part.start);
        parts.dedup();
        // the words themselves stay the ones that were typed, with the cursor that may be in them
        let mut patches = Vec::new();
        for part in parts {
            let words = &found.block().text()[part.clone()];
            let link = link_to(words);
            let (before, behind) = link.split_once(words).ok_or_else(changed)?;
            patches.push(Patch { part: part.start..part.start, text: before.to_owned() });
            patches.push(Patch { part: part.end..part.end, text: behind.to_owned() });
        }
        draft.patch(&found, patches);
        draft.formed(found.page.id, found.id())?;
        Ok(())
    }
}
