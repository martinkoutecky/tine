//! A restore that ends in the middle (chapter 12). The other files are changed before the entry of the pages is logged, and
//! no log knows of them: so a note says what is under way until the log has the answer.
use crate::authority::{Authority, Writer};
use crate::prepare::{Backup, Waiting};
use crate::senders::Answered;
use acts::{BackupId, News, RestoreCut, Sender};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use store::{Answer, Number};

/// By its answer a wish is known in the log.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Asked {
    log: u32,
    count: u32,
    number: u64,
}

#[derive(Serialize, Deserialize)]
struct Note {
    asked: Asked,
    cut: RestoreCut,
}

#[derive(Default)]
pub(crate) struct Cut {
    /// The one that is being done.
    under_way: Option<Asked>,
    /// What the note says, if there is one.
    noted: Option<RestoreCut>,
    /// It has ended in the middle, and every window knows.
    is_told: bool,
}

impl Asked {
    fn of(answer: &Answer) -> Self {
        let Number { log, count } = answer.sender;
        Asked { log, count, number: answer.number }
    }
    fn by(waiting: &Waiting) -> Self {
        let Sender { log, count } = waiting.sender;
        Asked { log, count, number: waiting.ask.for_log() }
    }
}

impl<W: Writer> Authority<W> {
    /// `answers`: those that the log knows.
    pub(crate) fn finds_restore_cut(&mut self, noted: Option<&[u8]>, answers: &[Answer]) {
        let Some(noted) = noted else { return };
        let is_done = |note: &Note| {
            let answer = answers.iter().rfind(|a| Asked::of(a) == note.asked);
            let answer = answer.and_then(|a| serde_json::from_slice(&a.bytes).ok());
            matches!(answer, Some(Answered::Accepted(_)))
        };
        match serde_json::from_slice::<Note>(noted) {
            Ok(note) if !is_done(&note) => (self.cut_restore.noted, self.cut_restore.is_told) = (Some(note.cut), true),
            _ => self.store.strike(),
        }
    }

    pub(crate) fn tell_restore_cut(&mut self, window: Sender) {
        if self.cut_restore.is_told {
            self.out.news.push((window, News::RestoreCut(self.cut_restore.noted.clone())));
        }
    }

    /// The restore of a whole backup begins.
    pub(crate) fn restores_all(&mut self, waiting: &Waiting) {
        self.cut_restore.under_way = Some(Asked::by(waiting));
    }

    /// The note, for before the first file is changed.
    pub(crate) fn notes_restore(&mut self, waiting: &Waiting, backup: &BackupId) -> Arc<[u8]> {
        let before = match &waiting.backup {
            Backup::Made { name, .. } => Some(BackupId { of: None, name: name.clone() }),
            _ => None,
        };
        let note = Note { asked: Asked::by(waiting), cut: RestoreCut { backup: backup.clone(), before } };
        let bytes = serde_json::to_vec(&note).expect("a note is JSON").into();
        self.cut_restore.noted = Some(note.cut);
        bytes
    }

    /// The log has what was done, or there was nothing for it.
    pub(crate) fn restore_is_done(&mut self, waiting: &Waiting) {
        if self.cut_restore.under_way == Some(Asked::by(waiting)) {
            self.leaves_restore_cut();
        }
    }

    /// `has_changed`: other files, as far as anybody knows.
    pub(crate) fn restore_is_refused(&mut self, waiting: &Waiting, has_changed: bool) {
        if self.cut_restore.under_way != Some(Asked::by(waiting)) {
            return;
        }
        self.cut_restore.under_way = None;
        if has_changed && self.cut_restore.noted.is_some() {
            self.cut_restore.is_told = true;
            self.tell_all_windows(&News::RestoreCut(self.cut_restore.noted.clone()));
        } else if !self.cut_restore.is_told {
            self.leaves_restore_cut();
        }
    }

    /// It is over, or he leaves it as it is.
    pub(crate) fn leaves_restore_cut(&mut self) {
        let cut = std::mem::take(&mut self.cut_restore);
        if cut.noted.is_some() {
            self.store.strike();
        }
        if cut.is_told {
            self.tell_all_windows(&News::RestoreCut(None));
        }
    }

    pub(crate) fn tell_all_windows(&mut self, news: &News) {
        let windows = self.senders.iter().filter(|(_, one)| one.is_window);
        self.out.news.extend(windows.map(|(window, _)| (window, news.clone())));
    }
}
