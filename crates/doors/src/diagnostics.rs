//! Chapter 18. The allowlist is Run, down to its leaves. Even after a restart we decode
//! numbers and closed choices and generate fresh output. No error, key, path or label goes in.
use crate::device::InLanguage;
use crate::{ToWindow, places, words};
use authority::Running;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::time::{Duration, Instant};
use store::outside;
use ts_rs::TS;

const HISTORY: &str = "diagnostics";
const LOG: &str = "debug";
const RECENT: usize = 32;
const DETAIL: usize = 512;
/// So many falls of a window's core are remembered.
const FALLS: usize = 8;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, TS)]
pub enum Activity {
    Opening,
    Window,
    Search,
    References,
    Query,
    Edit,
    Notice,
    Refusal,
    Unsaved,
    InputMethod,
    DrawingFailed,
    AnswerFailed,
    WindowLost,
    KeyToFrame,
    Typed(u32),
    DriveFull,
    NoRights,
    ChangedElsewhere,
    CannotRead,
    FileBusy,
    FolderGone,
    CannotLog,
    CannotBackUp,
    ReadOnly,
    MissingTemplate,
}

#[derive(Clone, Copy, Debug, Deserialize, TS)]
pub enum Inspection {
    Preview,
    Clear,
    Logging(bool),
    Save(u32),
}

#[derive(Default, Deserialize, Serialize)]
struct Run {
    finished: bool,
    elapsed_ms: u64,
    #[serde(flatten)]
    size: Size,
    #[serde(default)]
    letters: u64,
    #[serde(default)]
    worst_at_ms: u64,
    worst_key_to_frame_ms: u32,
    stalls_over_100_ms: u32,
    // Milliseconds since opening, activity, duration in ms when known.
    recent: VecDeque<(u64, Activity, Option<u32>)>,
    // When the core of a window fell, and at which place of our source (`is_place`).
    #[serde(default)]
    falls: VecDeque<(u64, String)>,
}

/// `crates/near/src/rows.rs:12`, or what the browser calls the place: one name without blanks, so no words of the user's.
fn is_place(at: &str) -> bool {
    let is_of_ours = at.rsplit_once(".rs:").is_some_and(|(_, line)| line.parse::<u32>().is_ok());
    let is_known = is_of_ours || at.starts_with("wasm-function[");
    is_known && at.len() <= 200 && at.chars().all(|c| c.is_ascii_alphanumeric() || "/._-:[]<>$".contains(c))
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
struct Size {
    pages: usize,
    blocks: usize,
    reading: bool,
    unread: usize,
}

#[derive(Deserialize, Serialize)]
struct History {
    // Private to the clean-exit check. Never a field of a report or log.
    boot: Option<[u8; 32]>,
    run: Run,
}

impl Activity {
    fn label(self, lang: InLanguage) -> String {
        match self {
            Self::Opening => words::diagnostic_event_opening(lang),
            Self::Window => words::diagnostic_event_window(lang),
            Self::Search => words::diagnostic_event_search(lang),
            Self::References => words::diagnostic_event_references(lang),
            Self::Query => words::diagnostic_event_query(lang),
            Self::Edit => words::diagnostic_event_edit(lang),
            Self::Notice => words::diagnostic_event_notice(lang),
            Self::Refusal => words::diagnostic_event_refusal(lang),
            Self::Unsaved => words::diagnostic_event_unsaved(lang),
            Self::InputMethod => words::diagnostic_event_input_method(lang),
            Self::DrawingFailed => words::diagnostic_event_drawing_failed(lang),
            Self::AnswerFailed => words::diagnostic_event_answer_failed(lang),
            Self::WindowLost => words::diagnostic_event_window_lost(lang),
            Self::KeyToFrame => words::diagnostic_event_key_to_frame(lang),
            Self::DriveFull => words::diagnostic_event_drive_full(lang),
            Self::NoRights => words::diagnostic_event_no_rights(lang),
            Self::ChangedElsewhere => words::diagnostic_event_changed_elsewhere(lang),
            Self::CannotRead => words::diagnostic_event_cannot_read(lang),
            Self::FileBusy => words::diagnostic_event_file_busy(lang),
            Self::FolderGone => words::diagnostic_event_folder_gone(lang),
            Self::CannotLog => words::diagnostic_event_cannot_log(lang),
            Self::CannotBackUp => words::diagnostic_event_cannot_back_up(lang),
            Self::ReadOnly => words::diagnostic_event_read_only(lang),
            Self::MissingTemplate => words::diagnostic_event_missing_template(lang),
            Self::Typed(count) => words::diagnostic_event_typed(lang, &count.to_string()),
        }
    }
}

pub(crate) fn unsaved(detail: &str, lang: InLanguage) -> (Activity, String) {
    use outside::Hindrance::*;
    match outside::hindrance(detail) {
        Some(Full) => (Activity::DriveFull, words::diagnostic_full(lang)),
        Some(NotAllowed) => (Activity::NoRights, words::diagnostic_denied(lang)),
        Some(Busy) => (Activity::FileBusy, words::diagnostic_busy(lang)),
        Some(FolderGone) => (Activity::FolderGone, words::diagnostic_gone(lang)),
        Some(NotCopied) => (Activity::Unsaved, words::diagnostic_not_copied(lang)),
        _ => (Activity::Unsaved, words::diagnostic_unsaved(lang)),
    }
}

fn report(current: &Run, previous: Option<&Run>) -> String {
    use std::env::consts::{ARCH, OS};
    let lang = InLanguage::English; // it is for whoever repairs Tine
    let mut lines = vec![format!("Tine {} · {OS} · {ARCH}", places::VERSION)];
    for (i, run) in [Some(current), previous].into_iter().enumerate() {
        let heading = if i == 0 { words::diagnostic_current(lang) } else { words::diagnostic_previous(lang) };
        let Some(run) = run else { continue };
        let size = run.size;
        lines.push(format!("\n{heading} · {} ms", run.elapsed_ms));
        if i == 1 {
            lines.push(if run.finished {
                words::diagnostic_finished(lang)
            } else {
                words::diagnostic_interrupted(lang)
            });
        }
        lines.push(words::diagnostic_size(
            lang,
            &size.pages.to_string(),
            &size.blocks.to_string(),
            &size.unread.to_string(),
        ));
        if size.reading {
            lines.push(words::diagnostic_reading(lang));
        }
        lines.push(words::diagnostic_typing(lang, &run.letters.to_string(), &run.stalls_over_100_ms.to_string()));
        lines.push(words::diagnostic_slowest(
            lang,
            &run.worst_key_to_frame_ms.to_string(),
            &run.worst_at_ms.to_string(),
        ));
        for (at, what, ms) in &run.recent {
            let duration = ms.map_or_else(String::new, |ms| format!("  {ms} ms"));
            lines.push(format!("{at} ms  {}{duration}", what.label(lang)));
        }
        for (at, place) in run.falls.iter().filter(|(_, place)| is_place(place)) {
            lines.push(format!("{at} ms  {}", words::diagnostic_event_core_fell(lang, place)));
        }
    }
    lines.join("\n")
}

// Without evidence of the same boot, never call a shutdown (or a phone reclaiming memory) a crash.
fn boot() -> Option<[u8; 32]> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let mut id = [0; 32];
    outside::file(Path::new("/proc/sys/kernel/random/boot_id")).ok()?.read_exact(&mut id).ok()?;
    Some(id)
}

enum Work {
    Measure(u64, Activity, Option<u32>),
    Fell(u64, String),
    Inspect(Inspection, Option<PathBuf>, Sender<ToWindow>),
    Read,
    Finish(Sender<()>),
}

pub(crate) struct Diagnostics {
    began: Instant,
    work: SyncSender<Work>,
    interrupted: AtomicBool,
}

impl Diagnostics {
    pub(crate) fn begin(graph: Running, drawers: PathBuf, began: Instant, debug: bool) -> Self {
        let boot = boot();
        let before = graph
            .own()
            .remembered(HISTORY)
            .filter(|b| b.len() < 32 * 1024)
            .and_then(|b| serde_json::from_slice::<History>(&b).ok())
            .filter(|h| h.run.recent.len() <= RECENT);
        let interrupted = boot.is_some() && before.as_ref().is_some_and(|h| h.boot == boot && !h.run.finished);
        let (work, receive) = mpsc::sync_channel(256);
        let ready = work.clone();
        std::thread::spawn(move || {
            let history = History { boot, run: Run::default() };
            let mut state = State {
                graph,
                drawers,
                history,
                previous: before.map(|h| h.run),
                log: debug.then(Run::default),
                preview: String::new(),
                ticket: 0,
            };
            // Subscribe before looking. After the first complete snapshot no listener stays behind.
            let changes = state.graph.changes();
            if state.graph.snapshot().reading {
                std::thread::spawn(move || {
                    if changes.into_iter().any(|change| !change.reading) {
                        let _ = ready.send(Work::Read);
                    }
                });
            } else {
                drop((changes, ready));
            }
            state.listen(receive);
        });
        let this = Self { began, work, interrupted: AtomicBool::new(interrupted) };
        this.measure(Activity::Opening, Some(began.elapsed().as_millis() as u32));
        this
    }

    pub(crate) fn interrupted(&self) -> bool {
        self.interrupted.swap(false, Ordering::Relaxed)
    }

    pub(crate) fn measure(&self, activity: Activity, ms: Option<u32>) {
        let at = self.began.elapsed().as_millis() as u64;
        let _ = self.work.try_send(Work::Measure(at, activity, ms));
    }

    pub(crate) fn fell(&self, at: &str) {
        let at = if is_place(at) { at } else { "wasm-function[]" };
        eprintln!("tine: the core of a window has fallen at {at}");
        let _ = self.work.try_send(Work::Fell(self.began.elapsed().as_millis() as u64, at.to_owned()));
    }

    pub(crate) fn inspect(&self, action: Inspection, path: Option<PathBuf>, to: Sender<ToWindow>) {
        if self.work.try_send(Work::Inspect(action, path, to.clone())).is_err() {
            let _ = to.send(ToWindow::Inspected(None));
        }
    }

    pub(crate) fn finish(&self) {
        let (done, wait) = mpsc::channel();
        if self.work.send(Work::Finish(done)).is_ok() {
            let _ = wait.recv();
        }
    }
}

struct State {
    graph: Running,
    drawers: PathBuf,
    history: History,
    previous: Option<Run>,
    log: Option<Run>,
    preview: String,
    ticket: u32,
}

impl Activity {
    fn typing(self) -> bool {
        matches!(self, Self::Typed(_) | Self::KeyToFrame)
    }

    fn failure(self) -> bool {
        !matches!(
            self,
            Self::Opening
                | Self::Window
                | Self::Search
                | Self::References
                | Self::Query
                | Self::Edit
                | Self::Notice
                | Self::Typed(_)
                | Self::KeyToFrame
        )
    }
}

impl Run {
    fn record(&mut self, at: u64, activity: Activity, ms: Option<u32>, limit: usize) {
        self.elapsed_ms = at;
        if let Activity::Typed(n) = activity {
            self.letters = self.letters.saturating_add(u64::from(n));
        }
        if let (Activity::KeyToFrame, Some(duration)) = (activity, ms) {
            if duration > self.worst_key_to_frame_ms {
                self.worst_key_to_frame_ms = duration;
                self.worst_at_ms = at;
            }
            if duration > 100 {
                self.stalls_over_100_ms = self.stalls_over_100_ms.saturating_add(1);
            }
        }
        if limit == RECENT && activity.typing() {
            return;
        }
        if self.recent.len() == limit {
            // Only another failure may displace a failure. Keep the others in time order.
            if activity.failure() {
                self.recent.pop_front();
            } else if let Some(i) = self.recent.iter().position(|(_, a, _)| !a.failure()) {
                self.recent.remove(i);
            } else {
                return;
            }
        }
        self.recent.push_back((at, activity, ms));
    }
}

impl State {
    // No disk or walk of a graph on the path of a key. At rest the thread sleeps without a timer.
    fn listen(&mut self, receive: Receiver<Work>) {
        let mut due: Option<Instant> = None;
        let mut only_typing = true;
        loop {
            let work = match due {
                None => receive.recv().ok(),
                Some(until) if Instant::now() >= until => None,
                Some(until) => receive.recv_timeout(until.saturating_duration_since(Instant::now())).ok(),
            };
            match work {
                Some(Work::Measure(at, what, ms)) => {
                    self.history.run.record(at, what, ms, RECENT);
                    if let Some(log) = &mut self.log {
                        log.record(at, what, ms, DETAIL);
                    }
                    if matches!(what, Activity::Opening) {
                        self.count();
                        self.flush();
                    } else if only_typing {
                        // Each letter postpones a typing-only write. Other events are batched
                        // together and further typing cannot postpone them.
                        only_typing = what.typing();
                        let delay = if only_typing { Duration::from_secs(5) } else { Duration::from_millis(500) };
                        due = Some(Instant::now() + delay);
                    }
                }
                Some(Work::Fell(at, place)) => {
                    for run in [Some(&mut self.history.run), self.log.as_mut()].into_iter().flatten() {
                        run.falls.push_back((at, place.clone()));
                        if run.falls.len() > FALLS {
                            run.falls.pop_front();
                        }
                    }
                    self.flush();
                }
                Some(Work::Read) => {
                    self.count();
                    self.flush();
                    due = None;
                    only_typing = true;
                }
                Some(Work::Inspect(action, path, to)) => {
                    let answer = self.inspect(action, path);
                    let _ = to.send(answer);
                    if !matches!(action, Inspection::Save(_)) {
                        only_typing = true;
                        due = None;
                    }
                }
                Some(Work::Finish(done)) => {
                    self.count();
                    self.history.run.finished = true;
                    if let Some(log) = &mut self.log {
                        log.finished = true;
                    }
                    self.flush();
                    let _ = done.send(());
                    return;
                }
                None if due.take().is_some() => {
                    only_typing = true;
                    self.flush();
                }
                None => return,
            }
        }
    }

    fn save(&self, name: &str, bytes: &[u8]) -> bool {
        self.graph.own().remember_sample(name, bytes).is_ok()
    }

    fn count(&mut self) {
        let snapshot = self.graph.snapshot();
        let mut size = Size { reading: snapshot.reading, unread: snapshot.not_read.len(), ..Size::default() };
        for page in snapshot.pages.iter() {
            size.pages += 1;
            size.blocks += page.blocks().count();
        }
        if size.unread > 0 && self.history.run.size.unread == 0 {
            let run = &mut self.history.run;
            run.record(run.elapsed_ms, Activity::CannotRead, None, RECENT);
            if let Some(log) = &mut self.log {
                log.record(run.elapsed_ms, Activity::CannotRead, None, DETAIL);
            }
        }
        self.history.run.size = size;
    }

    fn flush(&mut self) -> bool {
        if let Some(log) = &mut self.log {
            log.size = self.history.run.size;
        }
        let saved = self.save(HISTORY, &serde_json::to_vec(&self.history).expect("fixed fields"));
        self.log.as_ref().is_none_or(|log| self.save(LOG, report(log, None).as_bytes())) && saved
    }

    fn inspect(&mut self, action: Inspection, path: Option<PathBuf>) -> ToWindow {
        let mut ok = true;
        match action {
            Inspection::Save(ticket) => {
                let Some(path) = path else { return ToWindow::Inspected(None) };
                ok = ticket == self.ticket
                    && !self.preview.is_empty()
                    && outside::save_as(&self.drawers, &path, self.preview.as_bytes()).is_ok();
                return ToWindow::Inspected(Some((ticket, String::new(), self.log.is_some(), ok)));
            }
            Inspection::Clear => {
                self.previous = None;
                self.history.run = Run::default();
                self.log = None;
                ok = self.save(LOG, &[]);
            }
            Inspection::Logging(true) => {
                self.log.get_or_insert_with(Run::default);
            }
            Inspection::Logging(false) => {
                ok = self.flush();
                self.log = None;
            }
            Inspection::Preview => {}
        }
        self.count();
        self.ticket = self.ticket.wrapping_add(1);
        self.preview = report(&self.history.run, self.previous.as_ref());
        let stored = self.flush();
        ToWindow::Inspected(Some((self.ticket, self.preview.clone(), self.log.is_some(), ok && stored)))
    }
}
