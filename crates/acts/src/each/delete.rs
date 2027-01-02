use super::Act;
use crate::away::away;
use crate::draft::{Done, Draft};
use crate::links::{lead_nowhere, links_lost};
use crate::{Seen, Told};
use page::{LinksLost, print_of};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use ts_rs::TS;

/// All blocks that go, also those under others and in folds, with the words they had when they were seen (C6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Delete {
    pub page: PageId,
    pub blocks: Vec<Seen>,
    /// The window did not show all of them, as some were folded away: then he is told how many went.
    pub unseen: bool,
}

impl Act for Delete {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        remove(draft, self.page, &self.blocks)?.tell(draft, self.unseen, false);
        tell_links(draft, lead_nowhere);
        Ok(())
    }
}

/// What was removed.
pub(super) struct Went {
    /// So many that stood under none of the others,
    roots: usize,
    /// and so many under these.
    under: usize,
}

impl Went {
    pub(super) fn tell(self, draft: &mut Draft, unseen: bool, cut: bool) {
        if unseen && self.roots > 0 && self.under > 0 {
            draft.told.push(Told::Went { cut, under: self.under as u32, several: self.roots > 1 });
        }
    }
}

/// Takes away those that still say what they said when they were seen (C6), no others.
pub(super) fn remove(draft: &mut Draft, page: PageId, blocks: &[Seen]) -> Done<Went> {
    let seen: HashMap<BlockId, page::Print> = blocks.iter().map(|s| (s.block, s.print)).collect();
    let ids: Vec<BlockId> = blocks.iter().map(|s| s.block).collect();
    let roots = draft.roots(page, &ids)?;
    let away = away(&roots, |root, block| seen.get(&block.id).map(|print| *print == print_of(block, root.kind())));
    if !away.stays.is_empty() {
        draft.told.push(Told::Stayed { page, blocks: away.stays.clone() });
    }
    let gone: HashSet<BlockId> = away.goes.iter().flat_map(|(_, blocks)| blocks).copied().collect();
    let roots = roots.iter().filter(|root| gone.contains(&root.id())).count();
    away.changes().for_each(|change| draft.make(change));
    Ok(Went { roots, under: gone.len() - roots })
}

/// Links to blocks that are gone now, or have lost their `id::`.
pub(super) fn tell_links(draft: &mut Draft, told: fn(LinksLost) -> Told) {
    let Some(directory) = draft.directory else { return };
    let told = links_lost(directory, draft.before, &draft.pages, told);
    draft.told.extend(told);
}
