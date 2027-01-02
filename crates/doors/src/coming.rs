//! Files on their way into the graph, remembered on this device: if Tine is ended without closing, the next start names those that
//! never arrived. Whoever only closes is asked, and waits for them or not.
use authority::Attach;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use store::outside::Own;
use ts_rs::TS;

/// Where they stand in the graph's drawer.
const FILE: &str = "coming";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NeverCame {
    pub name: String,
    /// The page into which it was to be put.
    pub page: String,
}

#[derive(Default)]
struct Now {
    /// By window and the window's number of the file.
    files: Vec<((usize, u64), NeverCame)>,
    /// The last of each window that was named or has come: a wish may be sent twice, and a file be there before it.
    last: Vec<(usize, u64)>,
}

pub(crate) struct Coming {
    now: Mutex<Now>,
    before: Mutex<Vec<NeverCame>>,
    /// The writing takes a thread of its own: no window waits for the drive.
    write: Sender<Vec<NeverCame>>,
}

impl Coming {
    pub(crate) fn of(own: Own) -> Self {
        let bytes = own.remembered(FILE);
        let before = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        let (write, writes) = mpsc::channel::<Vec<NeverCame>>();
        thread::spawn(move || {
            while let Ok(first) = writes.recv() {
                let last = writes.try_iter().last().unwrap_or(first);
                let _ = own.remember(FILE, &serde_json::to_vec(&last).expect("it is JSON"));
            }
        });
        Coming { now: Mutex::default(), before: Mutex::new(before), write }
    }

    /// What the last start left; whoever asks first gets it.
    pub(crate) fn never_came(&self) -> Option<Vec<NeverCame>> {
        let files = std::mem::take(&mut *self.before.lock().unwrap_or_else(PoisonError::into_inner));
        if files.is_empty() {
            return None;
        }
        self.remember(&self.now());
        Some(files)
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn remember(&self, now: &Now) {
        let _ = self.write.send(now.files.iter().map(|(_, file)| file.clone()).collect());
    }

    pub(crate) fn wished(&self, window: usize, attach: &Attach, page: &str) {
        let mut now = self.now();
        let before = now.last.iter().find(|(of, _)| *of == window).map_or(0, |(_, last)| *last);
        let new: Vec<_> = attach.files.iter().filter(|f| f.number > before).collect();
        let Some(last) = new.iter().map(|f| f.number).max() else { return };
        for file in new {
            let what = NeverCame { name: file.name.clone(), page: page.to_owned() };
            now.files.push(((window, file.number), what));
        }
        now.is_last(window, last);
        self.remember(&now);
    }

    /// It stands beside the notes, or never will, and he knows. The answer is what was awaited.
    pub(crate) fn is_over(&self, window: usize, number: u64) -> Option<NeverCame> {
        let mut now = self.now();
        now.is_last(window, number);
        let at = now.files.iter().position(|(of, _)| *of == (window, number))?;
        let (_, over) = now.files.remove(at);
        self.remember(&now);
        Some(over)
    }

    /// The names of all that comes.
    pub(crate) fn names(&self) -> Vec<String> {
        self.now().files.iter().map(|(_, file)| file.name.clone()).collect()
    }

    /// He did not want to wait for them.
    pub(crate) fn closed(&self, window: usize) {
        let mut now = self.now();
        let before = now.files.len();
        now.files.retain(|((of, _), _)| *of != window);
        now.last.retain(|(of, _)| *of != window);
        if now.files.len() < before {
            self.remember(&now);
        }
    }
}

impl Now {
    fn is_last(&mut self, window: usize, number: u64) {
        match self.last.iter_mut().find(|(of, _)| *of == window) {
            Some((_, last)) => *last = number.max(*last),
            None => self.last.push((window, number)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use authority::{Attached, PageId, PasteAt, Stamp};

    fn attach(files: &[(u64, &str)]) -> Attach {
        let files = files.iter().map(|(number, name)| Attached { number: *number, name: (*name).into(), file: None });
        let page = PageId(Stamp::new(0, 1));
        Attach { at: PasteAt::Blocks { page, blocks: vec![] }, instead_of: None, files: files.collect() }
    }

    #[test]
    fn what_was_on_its_way_is_known() {
        let coming = Coming::of(Own::default());
        let names = || coming.now().files.iter().map(|(_, f)| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(coming.never_came(), None);
        let both = attach(&[(3, "a.png"), (4, "b.png")]);
        coming.is_over(1, 3); // there before the wish
        coming.wished(1, &both, "p");
        coming.wished(2, &attach(&[(3, "c.png")]), "p");
        coming.wished(1, &both, "p"); // sent again
        assert_eq!(names(), ["b.png", "c.png"]);
        coming.is_over(1, 4);
        coming.wished(1, &both, "p");
        assert_eq!(names(), ["c.png"]);
        coming.closed(2);
        assert!(names().is_empty());
    }
}
