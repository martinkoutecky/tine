use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use crate::{Cursor, Reason};
use page::{Answer, GivenId, InItsPlace, in_its_place, reference_at};
use rules::{Letters, PageId, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Something else comes in the place of a reference to a block; that block stays as it is (chapter 04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TurnReference {
    /// The reference, as it was seen.
    pub letters: Letters,
    pub into: InItsPlace,
}

impl Act for TurnReference {
    fn pages(&self) -> Vec<PageId> {
        vec![self.letters.page]
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let Letters { page, block, runs } = &self.letters;
        let changed = Stop::Refused(Reason::ChangedSince(*block));
        let Some(found) = draft.find(*page, *block)? else { return Err(changed) };
        let part = found.part(runs);
        let reference = part.and_then(|part| reference_at(found.block(), found.kind(), &part));
        let Some(reference) = reference else { return Err(changed) };
        let of = if self.into.needs_block() { Some(leads_to(draft, &reference.id)?) } else { None };
        let of = of.as_ref().map(|of| (&**of.block(), of.kind()));
        // who writes elsewhere goes on writing there, but words of its own are asked for to be written
        let is_at_it = self.into == InItsPlace::Label
            || match draft.wish.given.cursor {
                Cursor::At(spot) => matches!(draft.before.stand(spot), Stand::At { page, position, at }
                if (page, position) == (found.page.id, found.position) && reference.part.start <= at && at <= reference.part.end),
                _ => false,
            };
        let (patches, at) = in_its_place(found.block(), found.kind(), &reference, of, self.into);
        if patches.is_empty() {
            return Ok(());
        }
        draft.patch(&found, patches);
        draft.formed(found.page.id, found.id())?;
        if let Some(now) = draft.find(*page, *block)? {
            let at = at.min(now.block().text().len());
            if is_at_it {
                draft.cursor = Some(Cursor::At(now.spot(at)));
            }
        }
        Ok(())
    }
}

/// The block that a reference to this id shows. Only who knows all pages can say it.
fn leads_to(draft: &mut Draft, id: &GivenId) -> Done<Found> {
    let gone = Stop::Refused(Reason::LeadsNowhere);
    let Answer::Is(who) = draft.directory.ok_or(Stop::NotHere)?.who_has(id, &draft.pages) else {
        return Err(Stop::NotHere);
    };
    let Some((page, block)) = who else { return Err(gone) };
    draft.find(page, block)?.ok_or(gone)
}
