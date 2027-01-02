use super::Act;
use super::insert_template::put;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::{Kind, PropertyName, has_words, set_property, text_in_kind};
use rules::{PageId, Place};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A new page arranges from now on what shows with today (06). It begins with what shows there now, a block each, as
/// `page::sections_of_today` has them. A page on which something stands stays as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ArrangeToday {
    pub page: PageId,
    /// In Markdown.
    pub sections: Vec<String>,
}

impl Act for ArrangeToday {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let page = draft.page(self.page)?.clone();
        if has_words(&page) {
            return Err(Stop::Refused(Reason::NameIsTaken(self.page)));
        }
        if page.name.trim_matches(['/', ' ']).is_empty() {
            return Err(Stop::Refused(Reason::NoName));
        }
        let kind = page.kind();
        let blocks: Vec<_> = self.sections.iter().map(|text| (0, text_in_kind(text, Kind::Markdown, kind))).collect();
        put(draft, Place { page: self.page, under: None, after: None }, &blocks)?;
        let Some(head) = draft.find(self.page, page.head().id)? else { return Ok(()) };
        let patch = set_property(head.block(), kind, &PropertyName::JOURNAL_SECTIONS, Some("true"));
        draft.patch(&head, patch);
        Ok(())
    }
}
