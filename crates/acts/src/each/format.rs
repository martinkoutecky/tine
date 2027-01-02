use super::Act;
use crate::Cursor;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use page::{Formatting, format};
use rules::{Block, Change, Letters, PageId, Spot, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// These words get a formatting, or lose it if they have it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Format {
    /// Where the cursor is: counts if no words are selected.
    pub at: Spot,
    pub letters: Option<Letters>,
    pub how: Formatting,
}

impl Act for Format {
    fn pages(&self) -> Vec<PageId> {
        vec![self.at.page]
    }
    fn has_own_text(&self) -> bool {
        matches!(&self.how, Formatting::Link(Some(_)))
    }
    fn is_of_words(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        draft.page(self.at.page)?;
        let Some(letters) = &self.letters else { return at_cursor(draft, self) };
        for there in draft.pages.letters(letters) {
            let Some(found) = draft.find(there.page, there.block)? else { continue };
            let Some(part) = found.part(&there.runs) else { continue };
            let Some(new) = format(found.block(), found.kind(), part.clone(), &self.how) else { continue };
            // a cursor at an end of the words stays with them, inside of the signs
            let to = match cursor_in(draft, &found) {
                _ if new.part.is_empty() => Some(new.part.start),
                Some(at) if at == part.start => Some(new.part.start),
                Some(at) if at == part.end => Some(new.part.end),
                _ => None,
            };
            puts(draft, &found, new.patches, to)?;
        }
        Ok(())
    }
}

fn at_cursor(draft: &mut Draft, wish: &Format) -> Done {
    match draft.stand(wish.at) {
        Stand::NotHeld(_) => Err(Stop::NotHere),
        Stand::At { page, position, at } => {
            let found = draft.at(page, position)?;
            let Some(new) = format(found.block(), found.kind(), at..at, &wish.how) else { return Ok(()) };
            puts(draft, &found, new.patches, Some(new.part.start))
        }
        // the empty row of a page (W7)
        Stand::Never => {
            let nothing = Block::new(wish.at.block, 0, String::new(), wish.at.block.0);
            let kind = draft.page(wish.at.page)?.kind();
            let Some(new) = format(&nothing, kind, 0..0, &wish.how) else { return Ok(()) };
            for text in new.patches.into_iter().map(|p| p.text) {
                let first = draft.stamps.take(text.len()).first;
                let behind = Some(first.plus(new.part.start as u32 - 1));
                draft.make(Change::Type { spot: wish.at, first, text });
                draft.cursor = Some(Cursor::At(Spot { behind, ..wish.at }));
            }
            Ok(())
        }
    }
}

fn cursor_in(draft: &mut Draft, found: &Found) -> Option<usize> {
    let Cursor::At(spot) = &draft.wish.given.cursor else { return None };
    match draft.stand(*spot) {
        Stand::At { page, position, at } if (page, position) == (found.page.id, found.position) => Some(at),
        _ => None,
    }
}

/// `to`: where the cursor is then, in the new text.
fn puts(draft: &mut Draft, found: &Found, patches: Vec<page::Patch>, to: Option<usize>) -> Done {
    let before = found.meaning().state.map(|s| s.0);
    draft.patch(found, patches);
    if let (Some(at), Some(now)) = (to, draft.find(found.page.id, found.id())?) {
        draft.cursor = Some(Cursor::At(now.spot(at)));
    }
    draft.clocked(found.page.id, found.id(), before)
}
