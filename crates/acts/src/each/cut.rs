use super::Act;
use super::delete::{remove, tell_links};
use crate::draft::{Done, Draft};
use crate::{Seen, Told};
use rules::PageId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// As `Delete`, wished for when the clipboard has the blocks (C11). Links to them follow the paste, and until then lead nowhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Cut {
    pub page: PageId,
    pub blocks: Vec<Seen>,
    /// As in `Delete`.
    pub unseen: bool,
}

impl Act for Cut {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        remove(draft, self.page, &self.blocks)?.tell(draft, self.unseen, true);
        tell_links(draft, |lost| Told::LinksWait { links: lost.from.len() as u32 });
        Ok(())
    }
}
