use super::Act;
use crate::Cursor;
use crate::arrange::{CANNOT, branch};
use crate::draft::{Done, Draft};
use crate::found::Found;
use page::{Kind, OF_ONE_BLOCK, opened, set_property};
use rules::{BlockId, Change, Fresh, PageId, Place, Spot, Stamps, Stand, TYPED_BEFORE};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The blocks once more, with all that is under them, below or above themselves. The copies are new blocks, without the
/// `id::`, so links lead to the old ones, and without the name of a template, which only one can have. Whoever writes goes on in the copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Duplicate {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub below: bool,
}

impl Act for Duplicate {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let roots = draft.roots(self.page, &self.blocks)?;
        if roots.iter().any(|r| draft.is_root(r)) {
            return Err(CANNOT); // beside it nobody would see the copy (C15)
        }
        let cursor = match draft.wish.given.cursor {
            Cursor::At(spot) => match draft.stand(spot) {
                Stand::At { page, position, at } => Some((draft.page(page)?.row()[position].id, at)),
                _ => None,
            },
            _ => None,
        };
        let mut new = Vec::new();
        let mut goes_on = None;
        for sisters in side_by_side(&roots) {
            let (first, last) = (&sisters[0], &sisters[sisters.len() - 1]);
            let after = if self.below { Some(last.id()) } else { first.sister_above().map(|s| s.id()) };
            let place = Place { page: first.page.id, under: first.parent(), after };
            let mut copies = Vec::new();
            for (root, block) in sisters.iter().flat_map(|r| branch(&r.page, r).map(move |b| (r, b))) {
                let block = &*opened(block, root.kind(), &mut Stamps::of(TYPED_BEFORE)); // only read
                let at = cursor.filter(|c| c.0 == block.id).map(|c| c.1);
                let (text, at) = copy(block, root.kind(), at);
                let id = draft.stamps.block();
                let first = if text.is_empty() { id.0 } else { draft.stamps.take(text.len()).first };
                if let Some(at) = at {
                    goes_on =
                        Some(Spot { page: place.page, block: id, behind: (at > 0).then(|| first.plus(at as u32 - 1)) });
                }
                let depth = block.depth - root.block().depth;
                if depth == 0 {
                    new.push(id);
                }
                copies.push(Fresh { id, depth, text, first });
            }
            draft.make(Change::Put { place, blocks: copies });
        }
        draft.cursor = match (goes_on, &draft.wish.given.cursor) {
            (Some(spot), _) => Some(Cursor::At(spot)),
            (None, Cursor::Selects { .. }) => Some(Cursor::Selects { page: self.page, blocks: new }),
            _ => None,
        };
        Ok(())
    }
}

/// Those that follow each other under one parent.
fn side_by_side(roots: &[Found]) -> impl Iterator<Item = &[Found]> {
    roots.chunk_by(|a, b| a.sister_below().is_some_and(|s| s.position == b.position))
}

/// What the copy says, and where the cursor is in it that stood there in the old text.
fn copy(block: &rules::Block, kind: Kind, mut at: Option<usize>) -> (String, Option<usize>) {
    let mut copy = block.clone();
    for name in &OF_ONE_BLOCK {
        let mut text = copy.text().to_owned();
        for patch in set_property(&copy, kind, name, None).into_iter().rev() {
            at = at.map(|at| match at {
                at if at >= patch.part.end => at - patch.part.len() + patch.text.len(),
                at => at.min(patch.part.start),
            });
            text.replace_range(patch.part, &patch.text);
        }
        copy = rules::Block::new(block.id, 0, text, block.id.0);
    }
    (copy.text().to_owned(), at)
}
