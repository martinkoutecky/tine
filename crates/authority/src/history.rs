//! For a history beside the graph (chapter 14): what an act over several files found in them and what it leaves there, so
//! that it can be recorded by itself, however late. Nothing is kept as long as nobody asks for it.
use crate::authority::{Authority, Writer, as_file};
use acts::{OfCore, Restore, What};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use store::{Errand, Held};

pub enum FileAct {
    Rename(String, String),
    Merge(String, String),
    Delete(String),
    /// By the name of the backup.
    Restore(String),
}

/// What stands in files, by the way from the graph's folder. `None`: there is no such file.
pub type Files = BTreeMap<String, Held>;

/// An accepted act. Its files may not hold it yet.
pub struct Acted {
    pub act: FileAct,
    /// They share their bytes with the log's entry.
    pub before: Files,
    pub after: Files,
    /// What was typed on them before, and was in no file yet.
    typed: Vec<(Arc<rules::Page>, Arc<page::Look>)>,
}

impl Acted {
    /// Takes its time; not for the queue. Once it is done, `before` is whole.
    pub fn with_what_was_typed(mut self) -> Self {
        for (page, look) in std::mem::take(&mut self.typed) {
            if let (Some(file), Some(text)) = (&page.file, as_file(&page, &look)) {
                self.before.insert(file.clone(), Some(text.into_bytes().into()));
            }
        }
        self
    }

    fn writes(&mut self, errand: &Errand) {
        let path = errand.path.to_string();
        self.before.entry(path.clone()).or_insert_with(|| errand.from.clone());
        self.after.insert(path, errand.to.clone());
    }
}

pub(crate) struct Recording {
    pub(crate) tell: Sender<Acted>,
    /// It is being decided.
    pub(crate) begun: Option<Acted>,
}

impl<W: Writer> Authority<W> {
    /// Before the act is done. `besides`: files that were replaced for it already.
    pub(crate) fn begins_to_record(&mut self, what: &What, touched: &[rules::PageId], besides: &[Errand]) {
        if self.recording.is_none() {
            return;
        }
        let act = match what {
            What::RenamePage(p) => {
                let (old, new) = (p.had.clone().unwrap_or_else(|| self.name(p.page)), p.name.trim().to_owned());
                if p.into.is_empty() { FileAct::Rename(old, new) } else { FileAct::Merge(old, new) }
            }
            What::DeletePage(p) => FileAct::Delete(self.name(p.page)),
            What::OfCore(OfCore::Restore(Restore::All(id))) => FileAct::Restore(id.name.clone()),
            _ => return,
        };
        let typed = |id: &rules::PageId| {
            let sheet = self.sheets.get(id).filter(|s| s.changed.is_some())?;
            Some((self.pages.get(*id)?.clone(), sheet.look.clone()))
        };
        let typed = touched.iter().filter_map(typed).collect();
        let mut begun = Acted { act, before: BTreeMap::new(), after: BTreeMap::new(), typed };
        besides.iter().for_each(|errand| begun.writes(errand));
        self.recording.as_mut().expect("asked above").begun = Some(begun);
    }

    pub(crate) fn records<'a>(&mut self, errands: impl Iterator<Item = &'a Errand>) {
        if let Some(begun) = self.recording.as_mut().and_then(|r| r.begun.as_mut()) {
            errands.for_each(|errand| begun.writes(errand));
        }
    }

    pub(crate) fn has_recorded(&mut self, is_done: bool) {
        if let Some(recording) = &mut self.recording
            && let Some(acted) = recording.begun.take()
            && is_done
            && recording.tell.send(acted).is_err()
        {
            self.recording = None; // nobody listens any more
        }
    }
}
