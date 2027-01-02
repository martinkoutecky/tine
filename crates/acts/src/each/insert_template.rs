use super::{Act, PasteAt};
use crate::draft::{Done, Draft, Stop};
use crate::{Reason, Told};
use page::{Answer, Beginning, Filling, as_beginning, from_template, has_words};
use rules::{BlockId, Change, Fresh, Page, PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A copy of the template that has this name now comes where pasted blocks go, its blanks filled (05). The template is found
/// when it is done, so it is never one that another program has changed since the list was opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct InsertTemplate {
    pub at: PasteAt,
    pub name: String,
}

impl Act for InsertTemplate {
    fn pages(&self) -> Vec<PageId> {
        vec![self.at.page()]
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        let (from, template) = match directory.template_named(&self.name, &draft.pages) {
            Answer::NotYet => return Err(Stop::NotHere),
            Answer::Is(None) => return Err(Stop::Refused(Reason::NoTemplate(self.name.clone()))),
            Answer::Is(Some(found)) => found,
        };
        let from = draft.page(from)?.clone();
        let root = from.position(template).ok_or(Stop::NotHere)?;
        let goes = self.at.goes(draft)?;
        let page = draft.page(goes.page)?.clone();
        let filling = Filling {
            now: draft.wish.given.time,
            page: directory.name_of(page.id).unwrap_or(&page.name),
            kind: page.kind(),
            settings: draft.settings,
        };
        let blocks = from_template(&from, root, &filling);
        if blocks.is_empty() {
            return Err(Stop::Refused(Reason::EmptyTemplate(self.name.clone())));
        }
        goes.opens(draft)?;
        let blocks = if has_words(&page) {
            blocks
        } else {
            let Beginning { blocks, left_out, .. } = begins(draft, &page, blocks)?;
            if !left_out.is_empty() {
                draft.told.push(Told::KeepsItsName { left_out });
            }
            blocks
        };
        let new = put(draft, goes.place, &blocks)?;
        self.at.leaves(draft, &goes, &new);
        // of a template that says nothing but properties of a page nothing else came
        self.at.ends(draft, goes.page, *new.last().unwrap_or(&page.head().id), &new)
    }
}

/// A page without a word begins with it: what the template says of a page it says of this one. The blocks that are left, and the
/// lines that would give the page another name.
pub(super) fn begins(draft: &mut Draft, page: &Page, blocks: Vec<(u16, String)>) -> Done<Beginning> {
    let begins = as_beginning(blocks, page.kind());
    for line in &begins.properties {
        draft.say_of_page(page.id, &line.name, Some(line.value.trim()))?;
    }
    Ok(begins)
}

/// What `from_template` gave comes there, also as the beginning of a day. The topmost of the new blocks.
pub(super) fn put(draft: &mut Draft, place: Place, blocks: &[(u16, String)]) -> Done<Vec<BlockId>> {
    let mut fresh = Vec::new();
    for (depth, text) in blocks {
        let id = draft.stamps.block();
        let first = if text.is_empty() { id.0 } else { draft.stamps.take(text.len()).first };
        fresh.push(Fresh { id, depth: *depth, text: text.clone(), first });
    }
    let new: Vec<_> = fresh.iter().map(|b| (b.id, b.depth)).collect();
    draft.make(Change::Put { place, blocks: fresh });
    for (block, _) in &new {
        draft.formed(place.page, *block)?;
        draft.clocked(place.page, *block, None)?;
    }
    Ok(new.into_iter().filter(|(_, depth)| *depth == 0).map(|(id, _)| id).collect())
}
