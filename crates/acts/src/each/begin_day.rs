use super::Act;
use super::insert_template::{begins, put};
use crate::draft::{Done, Draft};
use page::has_words;
use rules::{PageId, Place, TYPED_NOW};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The template of the day comes onto its page (06): below what was typed there already, and not at all if some text came
/// with the file of the page. Only the core wishes for it, once a day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BeginDay {
    pub page: PageId,
    /// The depth and the text of each block that `page::from_template` gave.
    pub blocks: Vec<(u16, String)>,
}

impl Act for BeginDay {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let page = draft.page(self.page)?.clone();
        let mut rows = page.with_head();
        let is_from_before = |b: &rules::Block| b.whole_letters().iter().any(|r| r.first.writer() < TYPED_NOW);
        if self.blocks.is_empty() || rows.any(|b| is_from_before(b)) {
            return Ok(());
        }
        let last = page.blocks().rfind(|b| b.depth == 0).map(|b| b.id);
        let place = Place { page: self.page, under: None, after: last };
        let blocks = self.blocks.clone();
        // a day has its name; nobody is told each morning that it keeps it
        let blocks = if has_words(&page) { blocks } else { begins(draft, &page, blocks)?.blocks };
        put(draft, place, &blocks)?;
        Ok(())
    }
}
