//! The copy of the whole folder before the first write (14, M7), as the windows are told of it. The store makes it, and lets
//! nothing into the graph before; what is typed meanwhile is owed like all else.
use crate::authority::{Authority, Writer};
use acts::{FirstCopy, News, Sender};

impl<W: Writer> Authority<W> {
    pub(crate) fn hear_first_copy(&mut self, stands: Option<store::FirstCopy>) {
        self.first_copy = stands.map(|stands| match stands {
            store::FirstCopy::Whole { folder, missing, links } => {
                FirstCopy::Whole { folder: folder.display().to_string(), missing, links }
            }
            store::FirstCopy::Stuck { why, has_notes } => FirstCopy::Stuck { why: why.detail, has_notes },
        });
        self.tell_all_windows(&News::FirstCopy(self.first_copy.clone()));
    }

    pub(crate) fn tell_first_copy(&mut self, window: Sender) {
        if self.first_copy.is_some() {
            self.out.news.push((window, News::FirstCopy(self.first_copy.clone())));
        }
    }
}
