use super::Act;
use crate::arrange::{CANNOT, translated};
use crate::draft::{Done, Draft, Stop, without};
use crate::{Cursor, Erase, Reason, Told};
use page::{GivenId, Kind, Pasted, PropertyName, copied, meaning, pasted, set_property};
use rules::{
    Block, BlockId, Change, Edit, Fresh, Letters, PageId, Pages, Place, Run, Spot, Stamps, Stand, Standing,
    TYPED_BEFORE, apply,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use ts_rs::TS;

/// A text from the clipboard as blocks: where Enter would put the next one, or in the place of an empty block; words, or
/// anything in code, at the cursor. Blocks that were cut are the same again (C11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Paste {
    pub at: PasteAt,
    pub text: String,
    /// Selected letters that go.
    pub instead_of: Option<Letters>,
    pub clip: Option<Clip>,
    /// Exactly these letters, whatever they look like: all in one block (chapter 02).
    pub is_plain: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PasteAt {
    Spot(Spot),
    /// Behind the last of the selected blocks; in the place of a single one that is empty. Of none: below all that stands on
    /// the page.
    Blocks {
        page: PageId,
        blocks: Vec<BlockId>,
    },
}

/// Which blocks the text on the clipboard was made of: all, also those under others.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Clip {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    /// The window that pastes has copied or cut them. If not, their cut may still be on its way (T3).
    pub is_mine: bool,
}

/// More is refused whole.
pub const LARGEST_PASTE: usize = 4_000_000;
const DEEPEST: u16 = 250;

/// Where the blocks go.
pub(super) struct Goes {
    pub(super) page: PageId,
    /// In or behind which one pastes; `None`: the page has none. Not its number in the row, which changes when what was cut
    /// comes from above.
    block: Option<BlockId>,
    pub(super) place: Place,
    /// It is empty and gives its place.
    gives: bool,
}

impl Goes {
    /// One sees what comes in.
    pub(super) fn opens(&self, draft: &mut Draft) -> Done {
        let is_section = self.place.under == draft.wish.given.within;
        if is_section { Ok(()) } else { draft.unfold(self.page, self.place.under) }
    }
}

impl Act for Paste {
    fn pages(&self) -> Vec<PageId> {
        vec![self.at.page()]
    }
    /// Blocks that were cut stand on their page still, or among the kept texts; they may have to come from another file.
    fn has_own_text(&self) -> bool {
        self.clip.is_none()
    }
    fn drops(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        if self.text.len() > LARGEST_PASTE {
            return Err(Stop::Refused(Reason::TooLarge));
        }
        if let PasteAt::Spot(spot) = self.at
            && (self.is_plain || self.is_in_code(draft, spot)?)
        {
            return self.words(draft, spot, page::with_plain_ends(&self.text));
        }
        let kind = draft.page(self.pages()[0])?.kind();
        let read =
            if self.is_plain { Pasted::Words(page::with_plain_ends(&self.text)) } else { pasted(&self.text, kind) };
        let blocks = match (read, &self.at) {
            (Pasted::Words(words), PasteAt::Spot(spot)) => return self.words(draft, *spot, words),
            (Pasted::Words(words), _) if words.trim().is_empty() => return Ok(()),
            (Pasted::Words(words), _) => vec![(0, words)],
            (Pasted::Blocks(blocks), _) => blocks,
        };
        if blocks.iter().any(|(depth, _)| *depth > DEEPEST) {
            return Err(Stop::Refused(Reason::TooLarge));
        }
        if let Some(letters) = &self.instead_of {
            Erase { letters: letters.clone() }.act(draft)?;
        }
        let goes = self.at.goes(draft)?;
        goes.opens(draft)?;
        let known = self.known(draft)?;
        let new = match known.as_ref().filter(|k| k.stand_nowhere) {
            Some(cut) => cut_again(draft, cut, goes.place, kind)?,
            // what they say themselves, and not only what of it the clipboard's Markdown can say
            None if known.as_ref().is_some_and(|k| k.texts.len() == blocks.len()) => {
                let said = known.iter().flat_map(|k| k.texts.iter().map(|t| page::copy_in_kind(t, k.kind, kind)));
                let blocks = blocks.iter().map(|(depth, _)| *depth).zip(said).collect();
                new_blocks(draft, blocks, &goes, known.as_ref())?
            }
            None => new_blocks(draft, blocks, &goes, known.as_ref())?,
        };
        self.at.leaves(draft, &goes, &new);
        let Some(last) = new.last() else { return Ok(()) };
        self.at.ends(draft, goes.page, *last, &new)
    }
}

impl Paste {
    fn is_in_code(&self, draft: &mut Draft, spot: Spot) -> Done<bool> {
        let (page, position, at) = match draft.stand(spot) {
            Stand::NotHeld(_) => return Err(Stop::NotHere),
            Stand::Never => return Ok(false),
            Stand::At { page, position, at } => (page, position, at),
        };
        let found = draft.at(page, position)?;
        Ok(found.meaning().is_in_code(at))
    }

    fn words(&self, draft: &mut Draft, spot: Spot, text: String) -> Done {
        crate::Type { spot, text, instead_of: self.instead_of.clone() }.act(draft)?;
        if let Some(Cursor::At(end)) = draft.cursor {
            self.at.leads(draft, end);
        }
        Ok(())
    }

    /// What is pasted, or a part of it, has not been cut.
    pub fn stands_elsewhere(&self, pages: &Pages) -> bool {
        let is_there = |clip: &Clip| {
            pages.get(clip.page).is_some_and(|page| page.positions(&clip.blocks).iter().any(Option::is_some))
        };
        self.clip.as_ref().is_some_and(is_there)
    }

    /// The blocks of the mark, if they say what is pasted; what a mark from another graph names says something else.
    fn known(&self, draft: &Draft) -> Done<Option<Known>> {
        let Some(clip) = self.clip.as_ref() else { return Ok(None) };
        let mut found = Vec::new();
        for block in &clip.blocks {
            match draft.pages.find(clip.page, *block) {
                Stand::NotHeld(_) if draft.directory.is_none() => return Err(Stop::NotHere),
                Stand::At { page, position, .. } if position > 0 => found.push((page, position)),
                _ => return Ok(None),
            }
        }
        let Some((page, _)) = found.first().copied().filter(|(p, _)| found.iter().all(|(q, _)| p == q)) else {
            return Ok(None);
        };
        let was_removed =
            |(_, i): &(PageId, usize)| draft.pages.get(page).is_some_and(|p| p.row()[*i].standing == Standing::Removed);
        let removed = found.iter().filter(|f| was_removed(f)).count();
        if removed != 0 && removed != found.len() {
            return Ok(None);
        }
        // as they are when they stand again
        let awake = match removed {
            0 => draft.pages.clone(),
            _ => apply(&draft.pages, &Edit(vec![wakes(page, &clip.blocks)])),
        };
        let awake = awake.get(page).ok_or(Stop::NotHere)?;
        let mut roots: Vec<usize> = Vec::new();
        let mut positions: Vec<usize> = clip.blocks.iter().filter_map(|b| awake.position(*b)).collect();
        positions.sort_unstable();
        for position in positions {
            if roots.last().is_none_or(|r| position >= awake.end_of(*r)) {
                roots.push(position);
            }
        }
        if copied(awake, &roots) != page::with_plain_ends(&self.text).trim_end_matches('\n') {
            return Ok(None);
        }
        let kind = awake.kind();
        let mut texts = Vec::new();
        for root in &roots {
            let part = awake.row()[*root..awake.end_of(*root)].iter().filter(|b| b.is_here());
            texts.extend(part.map(|b| page::opened(b, kind, &mut Stamps::of(TYPED_BEFORE)))); // only read
        }
        let roots = roots.iter().map(|r| awake.row()[*r].id).collect();
        Ok(Some(Known { page, blocks: clip.blocks.clone(), roots, texts, kind, stand_nowhere: removed > 0 }))
    }
}

/// Where blocks come in, pasted or from a template.
impl PasteAt {
    pub(super) fn page(&self) -> PageId {
        match self {
            PasteAt::Spot(spot) => spot.page,
            PasteAt::Blocks { page, .. } => *page,
        }
    }

    /// Where Enter would put the next block, or in the place of an empty one.
    pub(super) fn goes(&self, draft: &mut Draft) -> Done<Goes> {
        let found = match self {
            PasteAt::Blocks { page, blocks } if blocks.is_empty() => {
                let place = draft.last_place(*page);
                let last = place.after.map(|last| draft.find(*page, last)).transpose()?.flatten();
                let gives = last.is_some_and(|last| last.block().says_nothing() && last.children().is_empty());
                return Ok(Goes { page: *page, block: place.after, place, gives });
            }
            PasteAt::Blocks { page, blocks } => {
                let Some(last) = draft.roots(*page, blocks)?.pop() else { return Err(CANNOT) };
                let page = last.page.id;
                let place = match draft.is_root(&last) {
                    true => Place { page, under: Some(last.id()), after: None },
                    false => Place { page, under: last.parent(), after: Some(last.id()) },
                };
                let is_empty = last.block().says_nothing() && last.children().is_empty();
                let gives = blocks.len() == 1 && is_empty && !draft.is_root(&last) && !last.is_head();
                return Ok(Goes { page, block: Some(last.id()), place, gives });
            }
            PasteAt::Spot(spot) => match draft.stand(*spot) {
                Stand::NotHeld(_) => return Err(Stop::NotHere),
                Stand::Never => {
                    let place = draft.last_place(spot.page);
                    return Ok(Goes { page: spot.page, block: None, place, gives: false });
                }
                Stand::At { page, position, .. } => draft.at(page, position)?,
            },
        };
        let (page, block, children) = (found.page.id, found.id(), found.children());
        let is_root = draft.is_root(&found);
        let is_open = !children.is_empty() && !found.meaning().folded();
        let place = if found.is_head() {
            Place { page, under: None, after: None }
        } else if is_root || is_open {
            Place { page, under: Some(block), after: None }
        } else {
            Place { page, under: found.parent(), after: Some(block) }
        };
        let said = found.meaning();
        let is_empty = found.block().text().is_empty()
            || said.is_numbered()
                && said.records.is_empty()
                && said
                    .property_lines()
                    .iter()
                    .all(|p| [PropertyName::NUMBERED, PropertyName::COLLAPSED].contains(&p.name))
                && found.seen(&draft.settings.quiet).trim().is_empty();
        let gives = is_empty && children.is_empty() && !is_root && !found.is_head();
        Ok(Goes { page, block: Some(block), place, gives })
    }

    /// What becomes of the block in which one has pasted.
    pub(super) fn leaves(&self, draft: &mut Draft, goes: &Goes, new: &[BlockId]) {
        let Some(first) = new.first() else { return };
        if let (true, Some(empty)) = (goes.gives, goes.block) {
            draft.make(Change::Remove { page: goes.page, blocks: vec![empty] });
        }
        if let (None, PasteAt::Spot(spot)) = (goes.block, self) {
            // whoever types in the empty row meanwhile (C4)
            let to = Spot { page: goes.page, block: *first, behind: None };
            draft.make(Change::Lead { page: spot.page, stamps: Run::new(spot.block.0, 1), to });
        }
    }

    /// The cursor behind the last row one sees of `last`, the last of the topmost `new` ones.
    pub(super) fn ends(&self, draft: &mut Draft, page: PageId, last: BlockId, new: &[BlockId]) -> Done {
        let end = end_of(draft, page, last)?;
        draft.cursor = match (self, &draft.wish.given.cursor) {
            (PasteAt::Spot(_), _) => Some(Cursor::At(end)),
            (PasteAt::Blocks { .. }, Cursor::At(_)) => None, // who writes elsewhere goes on
            (PasteAt::Blocks { .. }, _) => Some(Cursor::Selects { page, blocks: new.to_vec() }),
        };
        self.leads(draft, end);
        Ok(())
    }

    /// A window that has done it otherwise ahead, as it did not know all, has the next letters behind some letter that is
    /// not there: they come to where the cursor is (C4).
    pub(super) fn leads(&self, draft: &mut Draft, to: Spot) {
        let itself: Vec<Run> = [Some(to.block.0), to.behind].into_iter().flatten().map(|s| Run::new(s, 1)).collect();
        for stamps in without(&[draft.wish.given.stamps], &itself) {
            draft.make(Change::Lead { page: self.page(), stamps, to });
        }
    }
}

/// The blocks of the mark.
struct Known {
    page: PageId,
    blocks: Vec<BlockId>,
    roots: Vec<BlockId>,
    /// Of each block of the text, in order.
    texts: Vec<Arc<Block>>,
    kind: Kind,
    stand_nowhere: bool,
}

fn wakes(page: PageId, blocks: &[BlockId]) -> Change {
    Change::Wake { page, blocks: blocks.to_vec(), letters: vec![] }
}

fn cut_again(draft: &mut Draft, cut: &Known, place: Place, kind: Kind) -> Done<Vec<BlockId>> {
    draft.make(wakes(cut.page, &cut.blocks));
    draft.make(Change::Move { page: cut.page, roots: cut.roots.clone(), place });
    let all: Vec<BlockId> = cut.texts.iter().map(|block| block.id).collect();
    translated(draft, place.page, &all, cut.kind, kind)?;
    Ok(cut.roots.clone())
}

/// The topmost of the new blocks.
fn new_blocks(draft: &mut Draft, blocks: Vec<(u16, String)>, goes: &Goes, known: Option<&Known>) -> Done<Vec<BlockId>> {
    let kind = draft.page(goes.page)?.kind();
    // as they are written
    let id_of = |k: &Known, t: &Block| meaning(t, k.kind).value(&PropertyName::ID).map(str::to_owned);
    let ids = known.iter().flat_map(|k| k.texts.iter().filter_map(|t| id_of(k, t)));
    let mut not_followed: Vec<GivenId> = ids.map(|id| GivenId::of(&id)).collect();
    let mut fresh = Vec::new();
    for (depth, text) in blocks {
        let id = draft.stamps.block();
        let first = if text.is_empty() { id.0 } else { draft.stamps.take(text.len()).first };
        fresh.push(Fresh { id, depth, text, first });
    }
    let all: Vec<_> = fresh.iter().map(|b| b.id).collect();
    let roots = fresh.iter().filter(|b| b.depth == 0).map(|b| b.id).collect();
    draft.make(Change::Put { place: goes.place, blocks: fresh });
    let mut has = HashSet::new();
    for block in all {
        let Some(found) = draft.find(goes.page, block)? else { continue };
        let said = found.meaning().id().filter(GivenId::is_usual);
        let is_taken = |id: &GivenId| draft.directory.is_some_and(|d| d.is_taken(id, block));
        if let Some(id) = said.filter(|id| is_taken(id) || !has.insert(id.clone())) {
            draft.patch(&found, set_property(found.block(), kind, &PropertyName::ID, None));
            not_followed.push(id);
        }
        draft.formed(goes.page, block)?;
    }
    not_followed.sort_unstable();
    not_followed.dedup();
    let links = not_followed.iter().filter_map(|id| draft.links_to(id)).sum();
    if links > 0 {
        draft.told.push(Told::LinksDoNotFollow { links });
    }
    Ok(roots)
}

/// The end of the last row one sees of what stands under this block.
fn end_of(draft: &Draft, page: PageId, root: BlockId) -> Done<Spot> {
    let within = draft.wish.given.within;
    let page = draft.page(page)?;
    let from = page.remembered_position(root).ok_or(Stop::NotHere)?; // pasted in its own place, it has given that up
    let part = from..page.end_of(from);
    let last =
        part.rev().find(|i| page.row()[*i].is_here() && page::row_shown_for(page, *i, within) == *i).unwrap_or(from);
    let block = &page.row()[last];
    Ok(Spot { page: page.id, block: block.id, behind: crate::cursor::end_of_row(block, page, &draft.settings.quiet) })
}
