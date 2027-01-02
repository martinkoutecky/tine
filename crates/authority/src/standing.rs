use acts::{Unsaved, Waits};
use page::ReadOnly;
use rules::PageId;
use store::Unplaced;

/// What the user can be told about the state of his files; read from what is owed, nobody keeps flags (T12).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// Pages whose file does not hold everything yet.
    pub owed: Vec<Unsaved>,
    pub read_only: Vec<(PageId, ReadOnly)>,
    pub kept_texts: usize,
    /// The pages that were brought up to date after a crash (D5).
    pub recovered: Vec<PageId>,
    /// Acts over several files that wait, and for what (T17).
    pub waiting: Vec<Waits>,
}

/// What the user has to know before Tine ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AtTheEnd {
    /// Their files don't hold everything yet.
    pub pages: Vec<Unsaved>,
    /// Texts that have come off their pages and stand nowhere: the log has not taken them yet, by which they are kept.
    pub to_keep: Vec<Unplaced>,
    /// Why it hasn't, if it has said so.
    pub why_not: String,
    /// Nor does the file of the settings.
    pub owes_settings: bool,
    /// But the log does, so the next start saves it.
    pub is_logged: bool,
    pub cannot_log: bool,
}

impl AtTheEnd {
    pub fn is_saved(&self) -> bool {
        self.pages.is_empty() && self.to_keep.is_empty() && !self.owes_settings
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Closed {
    Saved,
    /// These could not be written; their text is in the log, unless `is_logged` says that it isn't.
    StillUnsaved(AtTheEnd),
    /// By a fault of ours it was over before. What had been accepted until shortly before is in the log.
    BrokenDown,
}
