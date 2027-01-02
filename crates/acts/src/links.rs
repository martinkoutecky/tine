//! References that lead nowhere by a change (chapter 04: he is told at once how many).
use crate::Told;
use page::{Answer, Directory, GivenId, LinksLost};
use rules::Pages;

/// `told`: how that is said. Costs what changing the directory costs: only blocks that differ are looked at.
pub fn links_lost(directory: &Directory, before: &Pages, after: &Pages, told: fn(LinksLost) -> Told) -> Option<Told> {
    let differing = after.differing(before);
    let pages = differing.into_iter().filter_map(|id| Some((&**before.get(id)?, &**after.get(id)?)));
    say(directory.links_lost(pages), told)
}

/// Of ids whose blocks can't come back any more by themselves.
pub fn links_left(directory: &Directory, ids: impl IntoIterator<Item = GivenId>) -> Option<Told> {
    say(directory.leads_nowhere(ids), lead_nowhere)
}

fn say(lost: Answer<LinksLost>, told: fn(LinksLost) -> Told) -> Option<Told> {
    match lost {
        Answer::Is(lost) => (!lost.from.is_empty()).then(|| told(lost)),
        Answer::NotYet => Some(Told::LinksMayLeadNowhere),
    }
}

pub fn lead_nowhere(LinksLost { ids, from }: LinksLost) -> Told {
    Told::LinksLeadNowhere { links: from.len() as u32, ids }
}
