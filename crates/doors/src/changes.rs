//! When the pages were changed last, for the windows that show it: all at first, then each that changes. The drive knows it;
//! of what is not in its file yet, the time it was said here.
use crate::ToWindow;
use crate::answers::Due;
use authority::{Changed, PageId, Running, Sender};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub(crate) struct LastChanges {
    queue: mpsc::Sender<Message>,
}

enum Message {
    Wants(Sender, mpsc::Sender<ToWindow>),
    WantsNoMore(Sender),
    Changed(Changed),
}

impl LastChanges {
    /// `all_read` is called once, when every file has been read.
    pub(crate) fn of(graph: &Running, all_read: impl FnOnce() + Send + 'static) -> Self {
        let (queue, come) = mpsc::channel();
        let (changes, changed) = (graph.changes(), queue.clone());
        thread::spawn(move || changes.into_iter().all(|c| changed.send(Message::Changed(c)).is_ok()));
        let graph = graph.clone();
        thread::spawn(move || tells(&graph, &come, all_read));
        LastChanges { queue }
    }

    pub(crate) fn wants(&self, window: Sender, to: mpsc::Sender<ToWindow>) {
        self.tell(Message::Wants(window, to));
    }
    pub(crate) fn wants_no_more(&self, window: Sender) {
        self.tell(Message::WantsNoMore(window));
    }
    fn tell(&self, message: Message) {
        self.queue.send(message).expect("the thread ends only when nobody can tell it anything");
    }
}

/// One after the other, so that no old time comes after a new one. After letters only a pause brings them, as it does the
/// answers: a window sorts all its pages by them.
fn tells(graph: &Running, come: &Receiver<Message>, all_read: impl FnOnce()) {
    let mut windows: HashMap<Sender, mpsc::Sender<ToWindow>> = HashMap::new();
    let mut is_reading = graph.snapshot().reading;
    let mut all_read = Some(all_read);
    let mut waiting: HashMap<PageId, When> = HashMap::new();
    let mut due: Option<Due> = None;
    loop {
        if !is_reading && let Some(all_read) = all_read.take() {
            all_read();
        }
        let message = match due {
            None => come.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(due) => come.recv_timeout(due.at.saturating_duration_since(Instant::now())),
        };
        match message {
            Ok(Message::Wants(window, to)) => {
                if to.send(ToWindow::LastChanges(all(graph))).is_ok() {
                    windows.insert(window, to);
                }
            }
            Ok(Message::WantsNoMore(window)) => drop(windows.remove(&window)),
            Ok(Message::Changed(changed)) => {
                let is_read_now = std::mem::replace(&mut is_reading, changed.reading) && !changed.reading;
                if windows.is_empty() || changed.reading {
                    continue; // to be read for the first time is no change
                }
                if is_read_now {
                    waiting.extend(all(graph).into_iter().filter_map(|(page, time)| Some((page, When::Said(time?)))));
                }
                let when = |page| if changed.unsaved.contains(page) { When::Said(now()) } else { When::Written };
                waiting.extend(changed.pages.iter().map(|page| (*page, when(page))));
                due = Some(Due::after(due, changed.by_letters, Instant::now()));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if due.take_if(|due| due.at <= Instant::now()).is_some() {
            let times = of_these(graph, std::mem::take(&mut waiting));
            if !times.is_empty() {
                windows.retain(|_, to| to.send(ToWindow::LastChanges(times.clone())).is_ok());
            }
        }
    }
}

enum When {
    /// It is not in its file yet.
    Said(f64),
    /// The drive knows it.
    Written,
}

/// In ms since 1970; of a page without a file, nothing.
type Times = Vec<(PageId, Option<f64>)>;

/// Of each page with a file. One whose file can't be opened just now is left out.
fn all(graph: &Running) -> Times {
    let mut times: HashMap<PageId, f64> = HashMap::new();
    let pages = graph.snapshot().pages.clone();
    times.extend(pages.iter().filter_map(|page| Some((page.id, written(graph, page.file.as_deref()?)?))));
    let owed = graph.standing().owed;
    let has_file = |page| pages.get(page).is_some_and(|page| page.file.is_some());
    let owed = owed.iter().filter(|debt| has_file(debt.page));
    times.extend(owed.map(|debt| (debt.page, now() - debt.seconds as f64 * 1000.0)));
    times.into_iter().map(|(page, time)| (page, Some(time))).collect()
}

/// The same; one that has lost its file is said, as its time was told before.
fn of_these(graph: &Running, these: HashMap<PageId, When>) -> Times {
    let pages = graph.snapshot().pages.clone();
    let time = |page, when| match (pages.get(page).and_then(|page| page.file.as_deref()), when) {
        (None, _) => Some(None),
        (_, When::Said(time)) => Some(Some(time)),
        (Some(file), When::Written) => written(graph, file).map(Some),
    };
    these.into_iter().filter_map(|(page, when)| Some((page, time(page, when)?))).collect()
}

fn written(graph: &Running, file: &str) -> Option<f64> {
    Some(since_1970(graph.part(file, 0, 0)?.time))
}
fn now() -> f64 {
    since_1970(SystemTime::now())
}
fn since_1970(time: SystemTime) -> f64 {
    time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64() * 1000.0
}
