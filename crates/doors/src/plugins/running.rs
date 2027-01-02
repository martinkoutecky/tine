//! Which plugins of one graph run, each once, however many windows show the graph. The door begins them, says lines and hears.
use super::{Engine, Runs, Said, Says, Why, limits};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

/// The one of all graphs. It comes when the app stands; empty where none can run.
pub(crate) type TheEngine = Arc<OnceLock<Arc<dyn Engine>>>;

pub(crate) struct Plugins {
    engine: TheEngine,
    all: Arc<Mutex<All>>,
    says: SyncSender<(u32, Said, Taken)>,
    /// What `says` brings, until the first begins: who has no plugin has no thread for them.
    from_all: Mutex<Option<FromAll>>,
    /// The same for the door. Taken once.
    heard: Mutex<Option<Receiver<Heard>>>,
}

/// A program that is begun again is another run: what the one before said late is not taken for the next one's.
#[derive(Debug)]
pub(crate) struct Heard {
    pub(crate) of: String,
    pub(crate) run: u32,
    pub(crate) said: Said,
    pub(crate) taken: Taken,
}

/// As long as the door keeps this, the program that said it waits with what it says next; all others go on.
#[derive(Debug)]
pub(crate) struct Taken {
    _dropped: SyncSender<()>,
}

type FromAll = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct All {
    made: u32,
    runs: BTreeMap<String, One>,
    /// Those that ate, until he switches them on again.
    off: BTreeSet<String>,
}

struct One {
    number: u32,
    runs: Box<dyn Runs>,
    /// Lines that it isn't through with, and its beginning.
    owes: u32,
    last: Instant,
    is_needed: bool,
}

impl One {
    fn rests_at(&self) -> Option<Instant> {
        (self.owes == 0 && !self.is_needed).then(|| self.last + limits::rest())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Begun {
    /// It runs as the one with this number, and perhaps did before.
    Runs(u32),
    /// It ate, and stays off.
    IsOff,
    /// Nothing can run it here.
    NotHere,
}

impl Plugins {
    pub(crate) fn of_a_graph(engine: TheEngine) -> Self {
        let (says, said) = sync_channel(0);
        let (to_door, heard) = sync_channel(0);
        let all = Arc::<Mutex<All>>::default();
        let own = all.clone();
        let from_all: FromAll = Box::new(move || hears_all(&own, &said, &to_door));
        let (from_all, heard) = (Mutex::new(Some(from_all)), Mutex::new(Some(heard)));
        Plugins { engine, all, says, from_all, heard }
    }

    /// What they all say. To be taken once, before the first begins.
    pub(crate) fn heard(&self) -> Option<Receiver<Heard>> {
        lock(&self.heard).take()
    }

    pub(crate) fn begin(&self, name: &str, program: &str) -> Begun {
        let Some(engine) = self.engine.get() else { return Begun::NotHere };
        let mut all = lock(&self.all);
        if all.off.contains(name) {
            return Begun::IsOff;
        }
        if let Some(one) = all.runs.get(name) {
            return Begun::Runs(one.number);
        }
        if let Some(from_all) = lock(&self.from_all).take() {
            std::thread::spawn(from_all);
        }
        all.made += 1;
        let number = all.made;
        let runs = engine.start(program, one_by_one(number, self.says.clone()));
        all.runs.insert(name.to_owned(), One { number, runs, owes: 1, last: Instant::now(), is_needed: false });
        Begun::Runs(number)
    }

    /// `false`: it doesn't run, and has to be begun for this.
    pub(crate) fn say(&self, name: &str, line: &str) -> bool {
        let mut all = lock(&self.all);
        let Some(one) = all.runs.get_mut(name) else { return false };
        (one.owes, one.last) = (one.owes + 1, Instant::now());
        one.runs.hears(line);
        true
    }

    /// As long as it shows something, listens or waits for an answer it doesn't rest.
    pub(crate) fn needs(&self, name: &str, is_needed: bool) {
        if let Some(one) = lock(&self.all).runs.get_mut(name) {
            (one.is_needed, one.last) = (is_needed, Instant::now());
        }
    }

    pub(crate) fn end(&self, name: &str) {
        lock(&self.all).runs.remove(name);
    }

    /// He has switched it on again.
    pub(crate) fn is_on_again(&self, name: &str) {
        lock(&self.all).off.remove(name);
    }

    /// The graph is let go.
    pub(crate) fn end_all(&self) {
        lock(&self.all).runs.clear();
    }
}

/// What one program says goes on when the last was taken.
fn one_by_one(number: u32, says: SyncSender<(u32, Said, Taken)>) -> Says {
    let (its, said) = sync_channel(0);
    std::thread::spawn(move || {
        for said in said {
            let (_dropped, is_taken) = sync_channel(0);
            if says.send((number, said, Taken { _dropped })).is_err() {
                return;
            }
            let _ = is_taken.recv();
        }
    });
    its
}

/// From the first beginning on until the graph is let go.
fn hears_all(all: &Mutex<All>, said: &Receiver<(u32, Said, Taken)>, to_door: &SyncSender<Heard>) {
    loop {
        let next = {
            let all = lock(all);
            let rests = all.runs.values().filter_map(One::rests_at).min();
            // one may be needed no more meanwhile; it rests a little later then
            rests.or_else(|| (!all.runs.is_empty()).then(|| Instant::now() + limits::rest()))
        };
        let come = match next {
            Some(at) => said.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => said.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let for_door = match come {
            Ok((number, said, taken)) => takes(&mut lock(all), number, said, taken).into_iter().collect(),
            Err(RecvTimeoutError::Timeout) => puts_to_rest(&mut lock(all)),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        for heard in for_door {
            if to_door.send(heard).is_err() {
                return;
            }
        }
    }
}

/// With the name of who has said that. `None`: it was ended meanwhile, and nobody wants to hear this any more.
fn takes(all: &mut All, number: u32, said: Said, taken: Taken) -> Option<Heard> {
    let (name, one) = all.runs.iter_mut().find(|(_, one)| one.number == number)?;
    let name = name.clone();
    one.last = Instant::now();
    match &said {
        Said::DoneWith => one.owes = one.owes.saturating_sub(1),
        Said::Ended(why) => {
            if *why == Why::Ate {
                all.off.insert(name.clone());
            }
            all.runs.remove(&name);
        }
        Said::Line(_) | Said::Fault(_) => {}
    }
    Some(Heard { of: name, run: number, said, taken })
}

fn puts_to_rest(all: &mut All) -> Vec<Heard> {
    let now = Instant::now();
    let rest = all.runs.extract_if(.., |_, one| one.rests_at().is_some_and(|at| at <= now));
    let heard = |(of, one): (String, One)| {
        let taken = Taken { _dropped: sync_channel(0).0 };
        Heard { of, run: one.number, said: Said::Ended(Why::Rests), taken }
    };
    rest.map(heard).collect()
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    /// An engine that runs nothing: it counts, and hands out what the programs could say by.
    #[derive(Default)]
    struct Counts {
        started: Mutex<Vec<Says>>,
        heard: Arc<AtomicU32>,
        ended: Arc<AtomicU32>,
    }
    struct One(Arc<AtomicU32>, Arc<AtomicU32>);
    impl Engine for Counts {
        fn start(&self, _: &str, says: Says) -> Box<dyn Runs> {
            lock(&self.started).push(says);
            Box::new(One(self.heard.clone(), self.ended.clone()))
        }
    }
    impl Runs for One {
        fn hears(&self, _: &str) {
            self.0.fetch_add(1, Relaxed);
        }
    }
    impl Drop for One {
        fn drop(&mut self) {
            self.1.fetch_add(1, Relaxed);
        }
    }

    type Graph = (Plugins, Arc<Counts>, Receiver<Heard>);
    fn of_a_graph() -> Graph {
        let (counts, engine) = (Arc::new(Counts::default()), TheEngine::default());
        assert!(engine.set(counts.clone()).is_ok());
        let plugins = Plugins::of_a_graph(engine);
        let heard = plugins.heard().expect("taken once");
        (plugins, counts, heard)
    }

    fn next(heard: &Receiver<Heard>) -> (String, u32, Said) {
        let Heard { of, run, said, .. } = heard.recv().unwrap();
        (of, run, said)
    }

    #[test]
    fn who_says_much_waits_for_himself_alone() {
        let (plugins, counts, heard) = of_a_graph();
        plugins.begin("a", "x");
        plugins.begin("b", "x");
        let [a, b] = [0, 1].map(|n| lock(&counts.started)[n].clone());
        std::thread::spawn(move || (0..3).try_for_each(|_| a.send(Said::DoneWith)));
        let kept = heard.recv().unwrap();
        b.send(Said::Fault("b".into())).unwrap();
        assert_eq!(next(&heard), ("b".into(), 2, Said::Fault("b".into())), "before the next of a");
        drop(kept);
        assert_eq!(next(&heard), ("a".into(), 1, Said::DoneWith));
    }

    #[test]
    fn two_windows_have_one() {
        let (plugins, counts, _heard) = of_a_graph();
        assert!(!plugins.say("a", "before it runs"));
        assert_eq!((plugins.begin("a", "x"), plugins.begin("a", "x")), (Begun::Runs(1), Begun::Runs(1)));
        assert!(plugins.say("a", "one"));
        assert_eq!((lock(&counts.started).len(), counts.heard.load(Relaxed)), (1, 1));
        plugins.end_all();
        assert_eq!(counts.ended.load(Relaxed), 1);
    }

    #[test]
    fn who_ate_stays_off_until_he_switches_it_on() {
        let (plugins, counts, heard) = of_a_graph();
        plugins.begin("a", "x");
        plugins.begin("b", "x");
        let says = lock(&counts.started)[0].clone();
        says.send(Said::Ended(Why::Ate)).unwrap();
        assert_eq!(next(&heard), ("a".into(), 1, Said::Ended(Why::Ate)));
        assert!(!plugins.say("a", "one") && plugins.say("b", "one"));
        assert_eq!(plugins.begin("a", "x"), Begun::IsOff);
        plugins.is_on_again("a");
        assert_eq!(plugins.begin("a", "x"), Begun::Runs(3));
    }

    #[test]
    fn what_an_ended_one_says_late_is_not_taken_for_the_next() {
        let (plugins, counts, heard) = of_a_graph();
        plugins.begin("a", "x");
        let old = lock(&counts.started)[0].clone();
        plugins.end("a");
        plugins.begin("a", "x");
        old.send(Said::Line("late".into())).unwrap();
        let now = lock(&counts.started)[1].clone();
        now.send(Said::Line("now".into())).unwrap();
        assert_eq!(next(&heard), ("a".into(), 2, Said::Line("now".into())));
    }

    #[test]
    fn without_an_engine_none_begins() {
        let plugins = Plugins::of_a_graph(TheEngine::default());
        assert_eq!(plugins.begin("a", "x"), Begun::NotHere);
    }
}
