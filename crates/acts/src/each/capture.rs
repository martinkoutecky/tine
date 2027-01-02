use super::Act;
use crate::arrange::go;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use crate::{Cursor, Told};
use page::{Answer, Patch, begins_with_lines, block_of, ends_with_lines};
use rules::{BlockId, By, Change, Fresh, Page, PageId, Place, Spot};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What stands on this page, the box for captures, goes to the end of another one (chapter 15), and the box is empty again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Capture {
    pub page: PageId,
    /// The name of the page, as it stands in the box; empty: where the settings say.
    pub to: String,
}

impl Capture {
    /// The name of the page to which it goes.
    pub fn goes_to(&self, day: page::Day, settings: &page::Settings) -> String {
        page::Captures::goes_to(&self.to, day, settings)
    }
}

impl Act for Capture {
    on_its_page!();
    no_own_text!();
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        &[(By::Page, "all that is written there goes")]
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let given = draft.wish.given.time;
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        let Answer::Is(Some(to)) = directory.page_named(&self.goes_to(given.day, draft.settings)) else {
            return Err(Stop::NotHere);
        };
        let name = directory.name_of(to).unwrap_or_default().to_owned();
        let roots = self.words(draft)?;
        let Some(first) = roots.first() else { return Ok(()) };

        let (before, behind) = page::Captures::around(draft.settings, given);
        let (text, meaning) = (first.block().text(), first.meaning());
        let from = meaning.words_from(text);
        let kind = first.kind();
        let patches = if meaning.begins_with_line() || begins_with_lines(&text[from..], kind) {
            let words = format!("{} {}", before.trim_end(), behind.trim_start()).trim().to_owned();
            (!words.is_empty()).then(|| Patch { part: from..from, text: words + "\n" }).into_iter().collect()
        } else {
            let end = meaning.end_of_words(text);
            let has_own_line = !behind.trim().is_empty() && ends_with_lines(&text[..end], kind);
            let behind = if has_own_line { format!("\n{}", behind.trim_start()) } else { behind };
            vec![Patch { part: from..from, text: before }, Patch { part: end..end, text: behind }]
        };
        draft.patch(first, patches);
        draft.formed(self.page, first.id())?;

        // an empty bullet that waits there is filled
        let there = draft.page(to)?;
        if let Some(last) = there.blocks().last().filter(|b| b.depth == 0 && b.whole_text().trim().is_empty()) {
            let blocks = vec![last.id];
            draft.make(Change::Remove { page: to, blocks });
        }
        let roots = self.words(draft)?; // also what the first has become in its file's form
        go(draft, &roots, draft.last_place(to))?;
        let left: Vec<BlockId> = draft.page(self.page)?.blocks().map(|b| b.id).collect();
        if !left.is_empty() {
            draft.make(Change::Remove { page: self.page, blocks: left });
        }
        // he goes on in the empty row
        let head = draft.page(self.page)?.head().id;
        draft.cursor = Some(Cursor::At(Spot { page: self.page, block: head, behind: None }));
        draft.told.push(Told::Captured { page: to, name });
        Ok(())
    }
}

impl Capture {
    /// What is filed: not the empty rows before and behind it. What the box says as properties of a page is its first block.
    fn words(&self, draft: &mut Draft) -> Done<Vec<Found>> {
        let head = draft.at(self.page, 0)?;
        let said = head.block().text().len();
        if said > 0 {
            let text = block_of(&head.page, 0).text().to_owned();
            draft.make(Change::Erase { letters: head.letters(0..said) });
            let (id, first) = (draft.stamps.block(), draft.stamps.take(text.len()).first);
            let place = Place { page: self.page, under: None, after: None };
            draft.make(Change::Put { place, blocks: vec![Fresh { id, depth: 0, text, first }] });
        }
        let page: &Page = draft.page(self.page)?;
        let all: Vec<BlockId> = page.blocks().filter(|b| b.depth == 0).map(|b| b.id).collect();
        let mut roots = draft.roots(self.page, &all)?;
        let is_empty = |r: &Found| r.block().whole_text().trim().is_empty() && r.children().is_empty();
        roots.truncate(roots.iter().rposition(|r| !is_empty(r)).map_or(0, |last| last + 1));
        roots.drain(..roots.iter().position(|r| !is_empty(r)).unwrap_or(0));
        Ok(roots)
    }
}
