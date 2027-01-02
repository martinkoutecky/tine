use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::FileFor;
use rules::{Change, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The page gets a file with nothing in it, so that it is there before anything is written on it (chapter 04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CreatePage {
    pub page: PageId,
    /// Whoever wished has seen that there was no file. Today gets its template first (06), and has one by that: then it is
    /// made as he wished.
    pub was_free: bool,
}

impl Act for CreatePage {
    on_its_page!();
    no_own_text!();

    fn act(&self, draft: &mut Draft) -> Done {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        let page = draft.page(self.page)?;
        if page.file.is_some() {
            if self.was_free && directory.day_of(self.page) == Some(draft.wish.given.time.day) {
                return Ok(());
            }
            return Err(Stop::Refused(Reason::NameIsTaken(self.page)));
        }
        if page.name.trim_matches(['/', ' ']).is_empty() {
            return Err(Stop::Refused(Reason::NoName));
        }
        match directory.file_for(&page.name) {
            FileFor::Free(file) => draft.make(Change::File { page: self.page, file: Some(file) }),
            FileFor::Taken(other) => return Err(Stop::Refused(Reason::NameIsTaken(other))),
            FileFor::LeftOut => return Err(Stop::Refused(Reason::NameLeftOut)),
        }
        Ok(())
    }
}
