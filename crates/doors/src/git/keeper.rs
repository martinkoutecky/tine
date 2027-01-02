//! When a commit is made: one thread for each graph that has its history turned on; without that there is none.
use super::History;
use super::save::{Attempt, Of, Stop, since_1970};
use crate::commands::alone;
use authority::{Acted, FileAct, Running};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use store::outside::git_files::{self, Seen};
use ts_rs::TS;

/// Of this graph on this device.
const SETTING: &str = "git-history";
const HOUR: Duration = Duration::from_secs(3600);
/// So long nobody has changed anything.
const PAUSE: Duration = Duration::from_secs(5);
/// What was in the way may be gone.
const AGAIN: Duration = Duration::from_secs(60);
/// The files are on their way.
const SOON: Duration = Duration::from_secs(1);
/// The windows have gone, and the program stays no longer; the next start goes on from there.
const AT_THE_END: Duration = Duration::from_secs(5);
/// Git itself packs at 6,700 objects that stand in a file each. Here each commit leaves three or four.
const LOOSE: usize = 1024;
const RULES: [(&str, &str); 3] = [
    (".syncthing.*", ".syncthing.a"),
    ("logseq/.recycle", "logseq/.recycle/a"),
    ("logseq/.tine-*", "logseq/.tine-tmp/a"),
];

#[derive(Clone, Debug, Deserialize, TS)]
pub enum GitAction {
    Show,
    /// `top`: the repository that was named to him.
    On {
        seconds: u32,
        top: String,
    },
    /// The same, in a new repository at the graph's folder.
    Create {
        seconds: u32,
    },
    Off,
    Now,
    /// Git has ended, he says: the lock that was shown to him, by its time, can go.
    Unlock(f64),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
pub struct GitStatus {
    /// Seconds from one commit to the next at least. `None`: it is off.
    pub every: Option<u32>,
    /// The repository's folder; empty: there is none.
    pub top: String,
    /// The graph is only a part of it.
    pub is_part: bool,
    pub branch: String,
    /// What it is called, its id, and when.
    pub last: Option<(String, String, f64)>,
    /// Of a repository that is the graph's alone.
    pub bytes: Option<f64>,
    /// Lines that were added to `.gitignore`.
    pub added: Vec<String>,
    pub problem: Option<Stop>,
    /// Acts that have no commit of their own.
    pub missing: Vec<String>,
    /// Since when it is there.
    pub lock: Option<f64>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Setting {
    every: u32,
    top: PathBuf,
}

enum Event {
    Ask(GitAction),
    Changed,
    Close(Sender<()>),
}

type Tell = dyn Fn(GitStatus) + Send + Sync;

pub(crate) struct Keeper {
    graph: Running,
    root: PathBuf,
    tell: Arc<Tell>,
    worker: Mutex<Option<Sender<Event>>>,
}

impl Keeper {
    pub(crate) fn of(graph: &Running, root: &Path, tell: impl Fn(GitStatus) + Send + Sync + 'static) -> Self {
        let (graph, root) = (graph.clone(), root.to_path_buf());
        let this = Keeper { graph, root, tell: Arc::new(tell), worker: Mutex::default() };
        if set(&this.graph).is_some() {
            this.ask(GitAction::Show);
        }
        this
    }

    pub(crate) fn ask(&self, action: GitAction) {
        let mut worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        let to = worker.get_or_insert_with(|| {
            let (to, events) = mpsc::channel();
            let (graph, root, tell, back) = (self.graph.clone(), self.root.clone(), self.tell.clone(), to.clone());
            thread::spawn(move || Worker::of(graph, root, tell, back).run(&events));
            to
        });
        let _ = to.send(Event::Ask(action));
    }

    /// The window goes to the back of a phone: nobody knows whether it comes again.
    pub(crate) fn goes_away(&self) {
        if cfg!(any(target_os = "android", target_os = "ios")) && set(&self.graph).is_some() {
            self.ask(GitAction::Now);
        }
    }

    pub(crate) fn close(&self) {
        if let Some(worker) = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let (done, is_done) = mpsc::channel();
            let _ = worker.send(Event::Close(done));
            let _ = is_done.recv_timeout(AT_THE_END);
        }
    }
}

fn set(graph: &Running) -> Option<Setting> {
    graph.own().remembered(SETTING).and_then(|bytes| serde_json::from_slice::<Option<Setting>>(&bytes).ok()?)
}

/// When the next commit is due: after a pause, not before the interval is over, and not much later than an hour.
#[derive(Default)]
struct Clock {
    first: Option<Instant>,
    last: Option<Instant>,
    due: Option<Instant>,
}

impl Clock {
    fn changed(&mut self, now: Instant, every: Duration) {
        let first = *self.first.get_or_insert(now);
        let after_the_pause = (now + PAUSE).max(self.last.map_or(now, |last| last + every));
        self.due = Some(after_the_pause.min(first + HOUR.max(every)));
    }
}

struct Worker {
    graph: Running,
    root: PathBuf,
    tell: Arc<Tell>,
    /// For those who tell of changes.
    back: Sender<Event>,
    setting: Option<Setting>,
    status: GitStatus,
    clock: Clock,
    /// While it is on.
    acting: Option<Receiver<Acted>>,
    /// They wait for a commit each.
    acts: Vec<Acted>,
    /// That of the last commit; a point of an act on another one would be nonsense.
    branch: Option<String>,
    lock: Option<Seen>,
    is_listening: bool,
}

impl Worker {
    fn of(graph: Running, root: PathBuf, tell: Arc<Tell>, back: Sender<Event>) -> Self {
        git_files::flush_what_git_writes();
        let setting = set(&graph);
        let mut worker = Worker {
            graph,
            root,
            tell,
            back,
            setting,
            status: GitStatus::default(),
            clock: Clock::default(),
            acting: None,
            acts: vec![],
            branch: None,
            lock: None,
            is_listening: false,
        };
        if worker.setting.is_some() {
            worker.listens();
        }
        worker
    }

    fn listens(&mut self) {
        self.acting = Some(self.graph.acts());
        if !std::mem::replace(&mut self.is_listening, true) {
            let (changes, touched) = (self.graph.changes(), self.graph.touched());
            let (one, other) = (self.back.clone(), self.back.clone());
            thread::spawn(move || changes.into_iter().all(|_| one.send(Event::Changed).is_ok()));
            thread::spawn(move || touched.into_iter().all(|_| other.send(Event::Changed).is_ok()));
        }
        self.clock.due = Some(Instant::now() + PAUSE); // other programs have been here meanwhile
    }

    fn every(&self) -> Option<Duration> {
        self.setting.as_ref().map(|s| Duration::from_secs(s.every.into()))
    }

    fn run(mut self, events: &Receiver<Event>) {
        loop {
            // not every change is told: a file that is no page's, in a hidden folder
            let wait = match self.every() {
                Some(every) => {
                    self.clock.due.map_or(HOUR.max(every), |due| due.saturating_duration_since(Instant::now()))
                }
                None => HOUR,
            };
            let mut closed = None;
            match events.recv_timeout(wait) {
                Ok(Event::Ask(GitAction::Now)) => self.commits(),
                Ok(Event::Ask(GitAction::Show)) => {
                    if self.setting.is_none() {
                        self.status.problem = None; // it may have gone
                    }
                    self.shows();
                }
                Ok(Event::Ask(action)) => {
                    self.status.problem = self.does(action).err();
                    self.shows();
                }
                Ok(Event::Close(done)) => {
                    self.commits();
                    closed = Some(done);
                }
                Ok(Event::Changed) => self.hears(),
                Err(RecvTimeoutError::Timeout) => self.commits(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if let Some(done) = closed {
                let _ = done.send(());
                return;
            }
        }
    }

    /// An act is told of before the change that it is.
    fn hears(&mut self) {
        let Some(every) = self.every() else { return };
        if self.takes_acts() {
            self.clock.due = Some(Instant::now());
        } else if self.acts.is_empty() {
            self.clock.changed(Instant::now(), every);
        }
    }

    fn takes_acts(&mut self) -> bool {
        let had = self.acts.len();
        self.acts.extend(self.acting.iter().flat_map(Receiver::try_iter));
        self.acts.len() > had
    }

    fn does(&mut self, action: GitAction) -> Attempt<()> {
        let (every, top) = match action {
            GitAction::On { seconds, top } => (seconds, PathBuf::from(top)),
            GitAction::Create { seconds } => {
                History::begin_at(&self.root)?;
                (seconds, self.root.canonicalize()?)
            }
            GitAction::Off => {
                self.graph.own().remember(SETTING, b"null")?;
                self.acting = None;
                (self.setting, self.status) = (None, GitStatus::default());
                (self.clock, self.acts) = (Clock::default(), vec![]);
                return Ok(());
            }
            GitAction::Unlock(since) => {
                let (path, seen) = History::around(&self.root)?.lock(self.graph.own())?.ok_or(Stop::Changed)?;
                if self.lock.as_ref() != Some(&seen) || since_1970(seen.modified) != since {
                    return Err(Stop::Changed);
                }
                git_files::remove(&path)?;
                self.clock.due = Some(Instant::now());
                return Ok(());
            }
            GitAction::Show | GitAction::Now => return Ok(()),
        };
        let setting = Setting { every: every.clamp(1, 86_400), top };
        self.opens(&setting)?;
        self.graph.own().remember(SETTING, &serde_json::to_vec(&setting).expect("it is JSON"))?;
        let was_on = self.setting.replace(setting).is_some();
        if !was_on {
            self.listens();
            self.clock.due = Some(Instant::now());
        }
        Ok(())
    }

    /// The repository he was asked about, and no other that may lie around it by now.
    fn opens(&self, setting: &Setting) -> Attempt<History> {
        let history = History::around(&self.root)?;
        let top = history.top()?;
        if top != setting.top { Err(Stop::Other(top.display().to_string())) } else { Ok(history) }
    }

    fn shows(&mut self) {
        self.status.every = self.setting.as_ref().map(|s| s.every);
        if let Err(why) = self.describes() {
            self.status.problem.get_or_insert(why);
        }
        (self.tell)(self.status.clone());
    }

    fn describes(&mut self) -> Attempt<()> {
        let empty = (String::new(), String::new(), None, None);
        (self.status.top, self.status.branch, self.status.last, self.status.bytes) = empty;
        let history = History::around(&self.root)?;
        self.status.top = history.top()?.display().to_string();
        self.status.is_part = !history.is_the_graphs();
        if let Ok(commit) = history.repository.head().and_then(|head| head.peel_to_commit()) {
            let subject = String::from_utf8_lossy(commit.summary_bytes().unwrap_or_default()).into_owned();
            self.status.last = Some((subject, commit.id().to_string(), commit.time().seconds() as f64));
            self.status.bytes =
                history.is_the_graphs().then(|| history.pack(usize::MAX).ok()).flatten().map(|n| n as f64);
        }
        self.status.branch = history.tip()?.0.trim_start_matches("refs/heads/").into();
        Ok(())
    }

    fn commits(&mut self) {
        let Some(setting) = self.setting.clone() else { return };
        self.takes_acts();
        if self.acts.is_empty() {
            self.graph.before_the_end(SOON); // what was typed last is in its file
        }
        let done = self.tries(&setting);
        self.clock.due = match &done {
            Ok(()) => None,
            Err(Stop::Unsaved) => Some(Instant::now() + SOON),
            Err(_) => Some(Instant::now() + AGAIN),
        };
        if done != Err(Stop::Unsaved) {
            self.clock.first = None;
            // their bytes are in no commit, but what they left behind comes with the next one
            let missing = self.acts.drain(..).map(|acted| subject(&acted.act));
            self.status.missing.extend(missing);
        }
        self.status.problem = done.err();
        self.lock = None;
        if let (Some(Stop::Busy(_)), Ok(history)) = (&self.status.problem, History::around(&self.root)) {
            self.lock = history.lock(self.graph.own()).ok().flatten().map(|(_, seen)| seen);
        }
        self.status.lock = self.lock.as_ref().map(|seen| since_1970(seen.modified));
        self.shows();
    }

    fn tries(&mut self, setting: &Setting) -> Attempt<()> {
        if !self.acts.is_empty() {
            self.graph.hurry();
            if !self.graph.at_the_end().is_saved() {
                return Err(Stop::Unsaved);
            }
            self.takes_acts(); // one more may have been accepted and written just now
        }
        if !self.graph.is_there() {
            return Err(Stop::Changed);
        }
        let alone = alone();
        let history = self.opens(setting)?;
        let own = self.graph.own().clone();
        let branch = history.tip()?.0;
        let is_moved = self.branch.replace(branch.clone()).is_some_and(|was| was != branch);
        if is_moved && !self.acts.is_empty() {
            return Err(Stop::Changed);
        }
        let acts: Vec<Acted> = std::mem::take(&mut self.acts).into_iter().map(Acted::with_what_was_typed).collect();
        // as it was before the first of them
        let mut before = BTreeMap::new();
        for acted in acts.iter().rev() {
            before.extend(acted.before.clone());
        }
        let is_due = own.remembered(Rules::DONE).is_none();
        let rules = Rules { graph: &self.graph, added: Cell::default() };
        let mut is_new = false;
        let mut saves = |of: &Of| -> Attempt<()> {
            is_new |= self.opens(setting)?.save(&own, of, is_due.then_some(&rules))?.is_some();
            Ok(())
        };
        let done = saves(&Of::Folder(&before))
            .and_then(|()| acts.iter().try_for_each(|acted| saves(&Of::Act(&subject(&acted.act), &acted.after))));
        self.status.added.extend(rules.added.take().into_iter().map(str::to_owned));
        if let Err(why) = done {
            self.acts = acts;
            return Err(why);
        }
        drop(alone);
        if is_new {
            self.clock.last = Some(Instant::now());
        }
        // another's repository is packed by whoever it belongs to. If it fails, the commit stands all the same
        if history.is_the_graphs() {
            let _ = history.pack(LOOSE);
        }
        Ok(())
    }
}

/// What is added to `.gitignore`, once for each graph on a device: a line that he takes away again stays away.
pub(super) struct Rules<'a> {
    graph: &'a Running,
    added: Cell<Vec<&'static str>>,
}

impl Rules<'_> {
    const DONE: &'static str = "git-ignore";

    pub(super) fn missing(&self, history: &History) -> Attempt<Vec<&'static str>> {
        let mut rules = vec![];
        for (rule, like) in RULES {
            if !history.repository.status_should_ignore(&history.path(like))? {
                rules.push(rule);
            }
        }
        if rules.is_empty() {
            self.graph.own().remember(Self::DONE, b"1")?;
        }
        Ok(rules)
    }

    /// If not, such files stay out of Tine's commits anyway.
    pub(super) fn are_added(&self, rules: Vec<&'static str>) -> bool {
        if self.graph.waits_for_copy() {
            return false; // at the next save
        }
        let is_noted = self.graph.own().remember(Self::DONE, b"1").is_ok();
        let are_added = is_noted && self.graph.ignores(&rules).is_ok();
        if are_added {
            self.added.set(rules);
        }
        are_added
    }
}

fn subject(act: &FileAct) -> String {
    match act {
        FileAct::Rename(old, new) => format!("Rename page \"{old}\" to \"{new}\""),
        FileAct::Merge(old, new) => format!("Merge page \"{old}\" into \"{new}\""),
        FileAct::Delete(name) => format!("Delete page \"{name}\""),
        FileAct::Restore(which) => format!("Restore backup {which}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::save::AUTOSAVE;

    #[test]
    fn the_names_of_commits() {
        #[derive(Deserialize)]
        struct Case {
            message: String,
        }
        let all: Vec<Case> =
            serde_json::from_str(include_str!("../../../../fixtures/export/commit-messages.json")).unwrap();
        let (old, new) = (|| "Old".to_owned(), || "New".to_owned());
        let ours = [
            AUTOSAVE.to_owned(),
            "Tine: initial graph".to_owned(),
            subject(&FileAct::Rename(old(), new())),
            subject(&FileAct::Merge(old(), new())),
            subject(&FileAct::Delete(old())),
        ];
        assert_eq!(all.iter().map(|case| &case.message).collect::<Vec<_>>(), ours.iter().collect::<Vec<_>>());
        assert_eq!(subject(&FileAct::Restore("Friday".into())), "Restore backup Friday");
    }

    #[test]
    fn a_pause_the_interval_and_an_hour() {
        let (start, every) = (Instant::now(), Duration::from_secs(300));
        let mut clock = Clock::default();
        clock.changed(start, every);
        assert_eq!(clock.due, Some(start + PAUSE));
        clock.last = Some(start);
        for second in 0..3600 {
            clock.changed(start + Duration::from_secs(second), every);
            let pause = start + Duration::from_secs(second) + PAUSE;
            assert_eq!(clock.due, Some(pause.max(start + every).min(start + HOUR)));
        }
        clock.changed(start + HOUR, HOUR * 24);
        assert_eq!(clock.due, Some(start + HOUR * 24));
    }
}
