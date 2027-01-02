//! Waiting until everything is in the files, with an end.
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use store::{Message, Store};

/// What comes meanwhile goes to `heard`.
pub(crate) fn until_saved(store: &Store, news: &Receiver<Message>, mut heard: impl FnMut(Message)) {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let owed = store.owed();
        if owed.is_empty() {
            return;
        }
        let owed: Vec<_> = owed.iter().map(|debt| (&debt.errand.path, &debt.why)).collect();
        assert!(Instant::now() < end, "after a minute this is still owed, and why: {owed:?}");
        // the last message may have been read already
        if let Ok(message) = news.recv_timeout(Duration::from_millis(100)) {
            heard(message);
        }
    }
}
