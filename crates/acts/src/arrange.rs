//! What the acts share that put blocks elsewhere.
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use page::{Kind, PropertyName, set_property};
use rules::{BlockId, Change, Page, PageId, Place};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

pub(crate) const CANNOT: Stop = Stop::Refused(Reason::CannotGoThere);

pub(crate) fn root_ids(draft: &Draft, page: PageId, blocks: &[BlockId]) -> Done<Vec<BlockId>> {
    Ok(draft.roots(page, blocks)?.iter().map(Found::id).collect())
}

/// These blocks, of one page, go there with all that is under them. On a page of the other kind each says the same as
/// before in the other language.
pub(crate) fn go(draft: &mut Draft, roots: &[Found], place: Place) -> Done {
    let Some(first) = roots.first() else { return Ok(()) };
    let (page, from, to) = (first.page.clone(), first.kind(), draft.page(place.page)?.kind());
    let all: Vec<BlockId> = roots.iter().flat_map(|r| branch(&page, r)).map(|b| b.id).collect();
    if page.id != place.page {
        draft.begins_file(place.page)?;
    }
    draft.make(Change::Move { page: page.id, roots: roots.iter().map(Found::id).collect(), place });
    translated(draft, place.page, &all, from, to)
}

/// These blocks have come to a page of the other kind, and are to say the same there. If one wouldn't, as its words make other
/// blocks there or are no words any more, nothing is done: he can change them, and lose nothing (chapter 13).
pub(crate) fn translated(draft: &mut Draft, page: PageId, blocks: &[BlockId], from: Kind, to: Kind) -> Done {
    if from == to {
        return Ok(());
    }
    for block in blocks {
        let Some(was) = draft.find_as(page, *block, from)? else { continue };
        for step in page::in_kind(was.block(), from, to) {
            let Some(found) = draft.find(page, *block)? else { break };
            draft.patch(&found, step);
        }
        let Some(now) = draft.find(page, *block)? else { continue };
        if !page::says_the_same((was.block(), from), (now.block(), to)) {
            let words = page::beginning(was.block(), from);
            return Err(Stop::Refused(Reason::SaysOtherwiseThere { words }));
        }
        draft.formed(page, *block)?;
    }
    Ok(())
}

/// What stands in this branch.
pub(crate) fn branch<'a>(page: &'a Page, root: &Found) -> impl Iterator<Item = &'a Arc<rules::Block>> {
    page.row()[root.position..page.end_of(root.position)].iter().filter(|b| b.is_here())
}

/// Behind the children that stand there.
pub(crate) fn put_under(draft: &mut Draft, page: PageId, roots: Vec<BlockId>, under: &Found) -> Done {
    draft.unfold(page, Some(under.id()))?;
    let place = Place { page, under: Some(under.id()), after: under.children().last().copied() };
    draft.make(Change::Move { page, roots, place });
    Ok(())
}

/// New blocks between the points of a numbered list, or at its end, are points of it too, and so are those dropped there
/// (chapter 02); not one that a key moves past them, which would keep it. It is asked of what the act has made, so no act has
/// to remember it.
pub(crate) fn number_what_came(draft: &mut Draft, drops: bool) -> Done {
    let mut came: BTreeMap<PageId, Vec<BlockId>> = BTreeMap::new();
    for change in &draft.edit.0 {
        match change {
            Change::Put { place, blocks } => {
                let first = blocks.iter().filter(|b| b.depth == 0).map(|b| b.id);
                came.entry(place.page).or_default().extend(first);
            }
            Change::Move { place, roots, .. } if drops => came.entry(place.page).or_default().extend(roots),
            _ => {}
        }
    }
    let is_point = |f: &Option<Found>| f.as_ref().is_some_and(|f| f.meaning().is_numbered());
    for (page, blocks) in came {
        // what comes after changes words only, so each keeps its place in the row
        let mut found = draft.find_all(page, &blocks)?;
        found.retain(|f| !f.is_head());
        found.sort_by_key(|f| (f.page.id, f.position));
        let ids: HashSet<BlockId> = blocks.into_iter().collect();
        let mut asked: HashSet<BlockId> = HashSet::new();
        for first in found {
            if asked.contains(&first.id()) {
                continue;
            }
            // those that came together, and what stood there above and below them
            let above = first.sister_above();
            let next = |f: &Found| f.sister_below().filter(|f| ids.contains(&f.id()));
            let together: Vec<Found> = std::iter::successors(Some(first), next).collect();
            let below = together.last().and_then(Found::sister_below);
            asked.extend(together.iter().map(Found::id));
            let (from, to) = (is_point(&above), is_point(&below));
            let is_at_an_end = below.is_none() && from || above.is_none() && to;
            let own: Vec<bool> = together.iter().map(|f| f.meaning().is_numbered()).collect();
            let mut up = from;
            for (i, one) in together.iter().enumerate() {
                let down = own.get(i + 1).copied().unwrap_or(to);
                let is_among = (up || from) && (down || to) || is_at_an_end;
                if is_among {
                    let one = draft.open(one.clone());
                    draft.patch(&one, set_property(one.block(), one.kind(), &PropertyName::NUMBERED, Some("number")));
                }
                up = is_among || own[i];
            }
        }
    }
    Ok(())
}
