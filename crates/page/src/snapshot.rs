use crate::{Directory, Settings};
use rules::{PageId, Pages};
use std::sync::Arc;

/// The graph as it was at one revision: shared, never changes, free to keep.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub revision: u64,
    pub pages: Pages,
    pub directory: Arc<Directory>,
    pub settings: Arc<Settings>,
    /// The settings file can't be read just now, so these are the last that could be, or the usual ones (chapter 12).
    pub settings_broken: bool,
    /// Some pages have not been read yet after the start.
    pub reading: bool,
    /// Pages whose file could not be read, and why: nobody knows what they say.
    pub not_read: Vec<(PageId, String)>,
}

impl Snapshot {
    /// Since then nothing was said, by no page and not by the settings, and the same can be read.
    pub fn is_as(&self, then: &Snapshot) -> bool {
        let known = |graph: &Snapshot| (graph.revision, graph.settings_broken, graph.reading);
        known(self) == known(then) && self.not_read == then.not_read && self.settings == then.settings
    }
}
