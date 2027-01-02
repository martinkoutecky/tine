use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::{Cursor, Reason, Who};
use page::Moment;
use rules::{Change, Fresh, PageId, Place, Spot};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// New blocks at a place, as a text with one line `- ` for each; without a place as the last of the page. What stands before
/// the first bullet of the text is a block as well, but on a page without a word it is what stands before the first block
/// there, too; so are the page's properties behind a first bullet (chapter 13) or
/// alone, except for a command, which is told.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Add {
    pub page: PageId,
    pub place: Option<Place>,
    pub text: String,
    /// Who has written it, if that is to be seen: each new block gets it as `tine.author::` (chapter 16).
    pub author: Option<String>,
    /// The time in UTC. A message that comes into a comment's thread gets it as its date (chapter 11).
    pub sent: Option<Moment>,
}

impl Act for Add {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let page = draft.page(self.page)?.clone();
        let page::Read { row, look, .. } = page::read(self.text.as_bytes(), page.kind(), &mut draft.stamps);
        let mut blocks: Vec<Fresh> = Vec::new();
        let is_begun = page.blocks().next().is_some() || !page.head().says_nothing();
        let text = row[0].text();
        // written as a block, or as nobody can tell what
        let is_unsaid = look.had_bullet(row[0].id) || row.len() == 1 && page::says_of_page(text, look.kind());
        let is_head = !is_begun && !text.is_empty() && (row.len() > 1 || is_unsaid);
        if is_head && is_unsaid && draft.wish.from == Who::Agent {
            return Err(Stop::Refused(Reason::WouldBeOfPage));
        }
        if let (true, Some(run)) = (is_head, row[0].letters(0..row[0].text().len()).first()) {
            let spot = Spot { page: page.id, block: page.head().id, behind: None };
            draft.make(Change::Type { spot, first: run.first, text: row[0].text().to_owned() });
        }
        for (i, block) in row.iter().enumerate().filter(|(i, b)| *i > 0 || !is_head && !b.text().is_empty()) {
            let first = block.letters(0..block.text().len()).first().map_or(block.id.0, |r| r.first);
            let depth = if i > 0 { block.depth } else { 0 };
            blocks.push(Fresh { id: block.id, depth, text: block.text().to_owned(), first });
        }
        let place = self.place.unwrap_or_else(|| draft.last_place(page.id));
        let new: Vec<_> = blocks.iter().map(|b| b.id).collect();
        let is_message = |b: &&Fresh| b.depth == 0; // what stands under one belongs to it
        let messages: Vec<_> = blocks.iter().filter(is_message).map(|b| b.id).collect();
        let Some(first) = new.first() else { return Ok(()) };
        draft.cursor = Some(Cursor::At(Spot { page: place.page, block: *first, behind: None }));
        draft.unfold(place.page, place.under)?;
        draft.make(Change::Put { place, blocks });
        for block in new {
            draft.formed(place.page, block)?;
            draft.written_by(place.page, block, self.author.as_deref())?;
            draft.clocked(place.page, block, None)?;
        }
        if draft.is_in_thread(place.page, place.under)? {
            for block in messages {
                draft.dated(place.page, block, self.sent)?;
            }
        }
        Ok(())
    }
}
