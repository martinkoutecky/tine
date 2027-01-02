//! The door of plugins (design/23-plugins.md): one for each graph, with a thread of its own as soon as the first plugin is switched
//! on. It hears what the programs say and what the authority answers them, one thing after the other, and waits for none of them.
use super::allowed::{Allowed, Needs, Place, needs};
use super::lines::{Entry, FromPlugin, ToPlugin, Today, WhyNot};
use super::running::{Begun, Heard, Taken};
use super::{Plugins, Said, Why, limits};
use authority::{
    Accepted, Answers, Cause, Connection, Expects, Hello, MayChange, News, Refused, Running, Sender, Who, Wish,
};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ts_rs::TS;

/// What of a plugin stands in the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "PluginShown")]
pub struct Shown {
    pub name: String,
    /// To be named in a press (`OfCore::Press`).
    pub sender: Sender,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "PluginCommand")]
pub struct Command {
    /// By the plugin.
    pub name: String,
    pub label: String,
}

/// Why nothing came of a press, or of the beginning of a plugin; each is a sentence in the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "PluginFailed")]
pub enum Failed {
    /// It held too much memory, and stays off.
    Ate,
    /// It didn't come to an end.
    Slow,
    Died,
    NotBegun(String),
    /// Plugins don't run here.
    NotHere,
    Fault(String),
    NotAllowed,
    /// Its command was chosen where no block is, or no page, and it may change only that.
    Nowhere,
    /// What it wished for could not be done.
    Refused,
    /// It is through, and has wished for nothing.
    Nothing,
}

/// What he is told of plugins.
pub(crate) enum Tells {
    /// To all windows, also those that come later: what the plugins add, all of it, whenever it has changed.
    Shown(Vec<Shown>),
    /// Of the plugin with this name; to the window where its command was chosen, else to the one in front.
    Failed { of: String, why: Failed, to: Option<Sender> },
}

pub(crate) struct SwitchedOn {
    pub(crate) name: String,
    pub(crate) program: String,
    pub(crate) allowed: Allowed,
}

enum Event {
    On(SwitchedOn),
    Off(String),
    /// Programs can run from now on.
    Runs,
    /// Answered when all stand still.
    Pause(mpsc::SyncSender<()>),
    Heard(Heard),
    News(Sender, News),
    Ends,
}

pub(crate) struct Door {
    pub(crate) plugins: Arc<Plugins>,
    graph: Running,
    pub(crate) tells: Arc<dyn Fn(Tells) + Send + Sync>,
    /// To its thread, which begins with the first plugin.
    runs: Mutex<Option<Its>>,
    /// `limits::time`
    pub(super) time: Duration,
}

struct Its {
    queue: mpsc::Sender<Event>,
    thread: JoinHandle<()>,
}

impl Door {
    pub(crate) fn of(plugins: Arc<Plugins>, graph: Running, tells: impl Fn(Tells) + Send + Sync + 'static) -> Self {
        Door { plugins, graph, tells: Arc::new(tells), runs: Mutex::default(), time: limits::time() }
    }

    /// He has switched it on, or it is another release, or allowed something else.
    pub(crate) fn switch_on(&self, one: SwitchedOn) {
        let _ = lock(&self.runs).get_or_insert_with(|| self.begins()).queue.send(Event::On(one));
    }
    pub(crate) fn switch_off(&self, name: &str) {
        self.says(Event::Off(name.to_owned()));
    }
    /// The app stands. Who was switched on before begins now.
    pub(crate) fn runs_now(&self) {
        self.says(Event::Runs);
    }
    /// No window is there any more, so nobody has use for what they do: none changes anything when this returns. Should a window come
    /// again, the next press begins its plugin anew.
    pub(crate) fn pause(&self) {
        let (stand, still) = mpsc::sync_channel(1);
        self.says(Event::Pause(stand));
        let _ = still.recv(); // at once an error, if none was ever switched on
    }
    /// The graph is let go: no plugin runs when this returns, and none begins. It waits for no plugin, as its thread never does.
    pub(crate) fn ends(&self) {
        let Some(Its { queue, thread }) = lock(&self.runs).take() else { return self.plugins.end_all() };
        let _ = queue.send(Event::Ends);
        let _ = thread.join();
    }
    #[cfg(test)]
    pub(super) fn has_a_thread(&self) -> bool {
        lock(&self.runs).is_some()
    }

    fn says(&self, event: Event) {
        if let Some(its) = &*lock(&self.runs) {
            let _ = its.queue.send(event);
        }
    }

    fn begins(&self) -> Its {
        let (queue, events) = mpsc::channel();
        if let Some(heard) = self.plugins.heard() {
            let queue = queue.clone();
            std::thread::spawn(move || heard.into_iter().all(|heard| queue.send(Event::Heard(heard)).is_ok()));
        }
        let worker = Worker {
            graph: self.graph.clone(),
            plugins: self.plugins.clone(),
            tells: self.tells.clone(),
            shown: vec![],
            queue: queue.clone(),
            time: self.time,
            all: BTreeMap::new(),
            presses: 0,
        };
        Its { queue, thread: std::thread::spawn(move || worker.works(&events)) }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.ends();
    }
}

struct Worker {
    graph: Running,
    plugins: Arc<Plugins>,
    tells: Arc<dyn Fn(Tells) + Send + Sync>,
    /// As the windows were told last.
    shown: Vec<Shown>,
    queue: mpsc::Sender<Event>,
    time: Duration,
    all: BTreeMap<String, One>,
    /// So many there were, of all plugins: a number never comes twice.
    presses: u64,
}

struct One {
    hello: Hello,
    program: String,
    allowed: Allowed,
    commands: Vec<Command>,
    /// In their place, when it is through with what it is doing.
    adds: Option<Vec<Command>>,
    runs: Option<Run>,
    now: Option<Press>,
    waits: VecDeque<Chosen>,
    /// Of its last wish.
    wishes: u64,
}

/// The program, from one beginning to its end.
struct Run {
    number: u32,
    /// What it was given and isn't through with, its beginning too.
    owes: u32,
    /// When it was given something last.
    since: Instant,
    /// The last one.
    fault: Option<String>,
}

/// A command of its that he has chosen.
struct Chosen {
    cause: Cause,
    press: authority::Press,
}

/// The one that it is at.
struct Press {
    number: u64,
    cause: Cause,
    place: Place,
    /// The change that isn't answered. Until then nothing more is heard from the plugin: so a letter of his stands behind one of
    /// its changes at most.
    asked: Option<Asked>,
    /// So many it has wished for.
    changes: usize,
    /// It takes no more changes.
    is_over: bool,
    has_changed: bool,
    is_taken_back: bool,
    why_not: Option<WhyNot>,
}

struct Asked {
    /// Of our wish.
    wish: u64,
    /// The plugin's own.
    number: u64,
    _taken: Taken,
}

impl One {
    /// When it has taken too long.
    fn until(&self, time: Duration) -> Option<Instant> {
        let run = self.runs.as_ref().filter(|run| run.owes > 0)?;
        let waits = self.now.as_ref().is_some_and(|now| now.asked.is_some());
        (!waits).then(|| run.since + time)
    }
}

impl Worker {
    fn works(mut self, events: &mpsc::Receiver<Event>) {
        loop {
            let next = self.all.values().filter_map(|one| one.until(self.time)).min();
            let come = match next {
                Some(at) => events.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match come {
                Ok(Event::Ends) | Err(RecvTimeoutError::Disconnected) => {
                    std::mem::take(&mut self.all).values().for_each(|one| self.graph.gone(one.hello.sender));
                    return self.plugins.end_all();
                }
                Ok(Event::On(one)) => self.on(one),
                Ok(Event::Off(name)) => self.off(&name),
                Ok(Event::Runs) => {
                    let all: Vec<String> = self.all.keys().cloned().collect();
                    all.iter().for_each(|name| self.begins_by_itself(name));
                }
                Ok(Event::Pause(still)) => {
                    let all: Vec<String> = self.all.keys().cloned().collect();
                    all.iter().for_each(|name| drop(self.stops(name)));
                    let _ = still.send(());
                }
                Ok(Event::Heard(heard)) => self.hears(heard),
                Ok(Event::News(me, news)) => self.is_told(me, news),
                Err(RecvTimeoutError::Timeout) => {}
            }
            // not only when nothing comes: one that loops may be beside one that floods
            let now = Instant::now();
            let late = self.all.iter().filter(|(_, one)| one.until(self.time).is_some_and(|at| at <= now));
            let late: Vec<String> = late.map(|(name, _)| name.clone()).collect();
            for name in late {
                self.has_ended(&name, Failed::Slow);
            }
        }
    }

    // ---- On and off

    fn on(&mut self, SwitchedOn { name, program, allowed }: SwitchedOn) {
        self.goes(&name);
        self.plugins.is_on_again(&name);
        let Connection { hello, news, .. } = self.graph.connect_command();
        let (me, queue) = (hello.sender, self.queue.clone());
        std::thread::spawn(move || news.into_iter().all(|news| queue.send(Event::News(me, news)).is_ok()));
        let one = One {
            hello,
            program,
            allowed,
            commands: vec![],
            adds: None,
            runs: None,
            now: None,
            waits: VecDeque::new(),
            wishes: 0,
        };
        self.all.insert(name.clone(), one);
        self.begins_by_itself(&name);
    }

    /// Nobody waits for it: it says what it adds.
    fn begins_by_itself(&mut self, name: &str) {
        match self.begins(name) {
            Ok(()) | Err(Failed::NotHere) => {} // the app may not stand yet
            Err(why) => self.tell(name, why, None),
        }
    }

    fn off(&mut self, name: &str) {
        self.goes(name);
        self.show();
    }

    /// What it has changed stays; the authority calls off what waits for it.
    fn goes(&mut self, name: &str) {
        if let Some(one) = self.all.remove(name) {
            self.plugins.end(name);
            self.graph.gone(one.hello.sender);
        }
    }

    fn show(&mut self) {
        let of = |(name, one): (&String, &One)| Shown {
            name: name.clone(),
            sender: one.hello.sender,
            commands: one.commands.clone(),
        };
        let now: Vec<Shown> = self.all.iter().filter(|(_, one)| !one.commands.is_empty()).map(of).collect();
        if self.shown != now {
            self.shown.clone_from(&now);
            (self.tells)(Tells::Shown(now));
        }
    }

    /// `of`: with which press it has to do.
    fn tell(&self, name: &str, why: Failed, of: Option<Cause>) {
        (self.tells)(Tells::Failed { of: name.to_owned(), why, to: of.map(|cause| cause.sender) });
    }

    // ---- The program

    fn begins(&mut self, name: &str) -> Result<(), Failed> {
        let Some(one) = self.all.get_mut(name) else { return Ok(()) };
        match self.plugins.begin(name, &one.program) {
            Begun::Runs(number) => {
                if one.runs.as_ref().is_none_or(|run| run.number != number) {
                    one.runs = Some(Run { number, owes: 1, since: Instant::now(), fault: None });
                }
                Ok(())
            }
            Begun::IsOff => Err(Failed::Ate),
            Begun::NotHere => Err(Failed::NotHere),
        }
    }

    /// `false`: it doesn't run.
    fn gives(&mut self, name: &str, line: &ToPlugin) -> bool {
        let line = serde_json::to_string(line).expect("a line is JSON");
        let Some(run) = self.all.get_mut(name).and_then(|one| one.runs.as_mut()) else { return false };
        if !self.plugins.say(name, &line) {
            return false;
        }
        (run.owes, run.since) = (run.owes + 1, Instant::now());
        true
    }

    fn hears(&mut self, Heard { of, run, said, taken }: Heard) {
        let Some(one) = self.all.get_mut(&of) else { return };
        let Some(its) = one.runs.as_mut().filter(|its| its.number == run) else { return };
        match said {
            Said::Line(line) => {
                if let Err(why) = self.does(&of, &line, taken) {
                    self.has_fault(&of, why);
                }
            }
            Said::Fault(why) => self.has_fault(&of, why),
            Said::DoneWith => {
                its.owes = its.owes.saturating_sub(1);
                if its.owes == 0 {
                    if let Some(adds) = one.adds.take() {
                        one.commands = adds;
                        self.show();
                    }
                    self.has_done_all(&of);
                }
            }
            Said::Ended(Why::Rests) => one.runs = None,
            Said::Ended(Why::Ate) => {
                self.has_ended(&of, Failed::Ate);
                self.off(&of);
            }
            Said::Ended(Why::Died) => self.has_ended(&of, Failed::Died),
            Said::Ended(Why::NotBegun(why)) => self.has_ended(&of, Failed::NotBegun(short(&why))),
        }
    }

    fn has_fault(&mut self, name: &str, why: String) {
        if let Some(run) = self.all.get_mut(name).and_then(|one| one.runs.as_mut()) {
            run.fault = Some(why);
        }
    }

    fn has_ended(&mut self, name: &str, why: Failed) {
        let presses = self.stops(name);
        self.tell(name, why, presses.first().copied());
    }

    /// It runs no more, and its presses are over: these. What was changed stays; the next press begins it anew.
    fn stops(&mut self, name: &str) -> Vec<Cause> {
        self.plugins.end(name);
        let Some(one) = self.all.get_mut(name) else { return vec![] };
        (one.runs, one.adds) = (None, None);
        let (now, waits) = (one.now.take(), std::mem::take(&mut one.waits));
        if let Some(Asked { wish: number, .. }) = now.as_ref().and_then(|now| now.asked.as_ref()) {
            self.graph.call_off(Answers::Wish { sender: one.hello.sender, number: *number });
        }
        let all: Vec<Cause> = now.iter().map(|now| now.cause).chain(waits.iter().map(|chosen| chosen.cause)).collect();
        all.iter().for_each(|cause| self.graph.is_over(*cause));
        all
    }

    // ---- What it says

    /// Foreign text. `Err`: what is wrong with it, for whoever mends the plugin.
    fn does(&mut self, name: &str, line: &str, taken: Taken) -> Result<(), String> {
        let line: FromPlugin = serde_json::from_str(line).map_err(|e| format!("a line that can't be read: {e}"))?;
        let Some(one) = self.all.get_mut(name) else { return Ok(()) };
        let may_change = match needs(&line) {
            Needs::Nothing => Ok(MayChange::Nothing),
            Needs::Changes => one.now.as_ref().map_or(Err(WhyNot::Nowhere), |now| one.allowed.limits(now.place)),
        };
        match line {
            FromPlugin::Adds(entries) => one.adds = Some(commands(entries)?),
            FromPlugin::Change { number, press, what, seen } => {
                let Some(now) = one.now.as_mut().filter(|now| now.number == press) else {
                    return Err(format!("change {number} names press {press}, which it is not at"));
                };
                if now.is_over {
                    return Ok(()); // it was told so, once for all its changes
                }
                now.changes += 1;
                if now.changes > limits::CHANGES {
                    self.closes(name, WhyNot::TooMuch);
                    return Ok(());
                }
                let is_too_long = what.size() > limits::CHANGE;
                let expects =
                    seen.map_or(Expects::Nothing, |seen| Expects::Words { page: what.page(), blocks: vec![seen] });
                let act = may_change.and_then(|may_change| {
                    if is_too_long { Err(WhyNot::TooLong) } else { Ok((what.into_act()?, may_change)) }
                });
                match act {
                    Ok((what, may_change)) => {
                        one.wishes += 1;
                        now.asked = Some(Asked { wish: one.wishes, number, _taken: taken });
                        let wish = Connection::wish_of(&one.hello, what, Who::Plugin(name.to_owned()), expects);
                        let wish = Wish { because_of: Some(now.cause), may_change, ..wish };
                        self.graph.submit(one.hello.sender, one.wishes, wish);
                    }
                    Err(why) => {
                        now.why_not = Some(why.clone());
                        self.gives(name, &ToPlugin::Refused { number, why });
                    }
                }
            }
        }
        Ok(())
    }

    /// This press takes no more changes.
    fn closes(&mut self, name: &str, why: WhyNot) {
        let Some(now) = self.all.get_mut(name).and_then(|one| one.now.as_mut()).filter(|now| !now.is_over) else {
            return;
        };
        (now.is_over, now.why_not) = (true, Some(why.clone()));
        let press = now.number;
        self.gives(name, &ToPlugin::Over { press, why });
    }

    // ---- What the authority says

    fn is_told(&mut self, me: Sender, news: News) {
        let Some(name) = self.all.iter().find(|(_, one)| one.hello.sender == me).map(|(name, _)| name.clone()) else {
            return;
        };
        match news {
            News::Pressed { cause, press } => {
                self.all.get_mut(&name).expect("just found").waits.push_back(Chosen { cause, press });
                self.next_press(&name);
            }
            News::Accepted(Accepted { answers, edit, .. }) => {
                let changes = |now: &mut Press| now.has_changed |= !edit.0.is_empty();
                if let Some(Asked { number, .. }) = self.was_answered(&name, answers, changes) {
                    self.gives(&name, &ToPlugin::Done { number });
                }
            }
            News::Refused(Refused { answers: Answers::Wish { sender, number }, .. }) if sender != me => {
                self.is_called_off(&name, Cause { sender, number });
            }
            News::Refused(Refused { answers, reason, .. }) => {
                let why = WhyNot::from(reason);
                let keeps = |now: &mut Press| now.why_not = Some(why.clone());
                if let Some(Asked { number, .. }) = self.was_answered(&name, answers, keeps) {
                    self.gives(&name, &ToPlugin::Refused { number, why: why.clone() });
                    if why == WhyNot::TakenBack {
                        self.is_taken_back(&name);
                    }
                }
            }
            _ => {}
        }
    }

    /// The change that this answers. As it is dropped, the plugin's next line is taken.
    fn was_answered(&mut self, name: &str, answers: Answers, and: impl FnOnce(&mut Press)) -> Option<Asked> {
        let one = self.all.get_mut(name)?;
        let now = one.now.as_mut()?;
        let is_it = |asked: &mut Asked| answers == Answers::Wish { sender: one.hello.sender, number: asked.wish };
        let asked = now.asked.take_if(is_it)?;
        and(now);
        Some(asked)
    }

    fn is_taken_back(&mut self, name: &str) {
        if let Some(now) = self.all.get_mut(name).and_then(|one| one.now.as_mut()) {
            now.is_taken_back = true;
        }
        self.closes(name, WhyNot::TakenBack);
    }

    /// By Undo, or as Tine is closed.
    fn is_called_off(&mut self, name: &str, cause: Cause) {
        let Some(one) = self.all.get_mut(name) else { return };
        one.waits.retain(|chosen| chosen.cause != cause);
        if one.now.as_ref().is_some_and(|now| now.cause == cause) {
            self.is_taken_back(name);
        }
    }

    // ---- Presses, one after the other

    fn next_press(&mut self, name: &str) {
        let Some(one) = self.all.get_mut(name).filter(|one| one.now.is_none()) else { return };
        let Some(Chosen { cause, press }) = one.waits.pop_front() else { return };
        self.presses += 1;
        let (number, allowed, graph) = (self.presses, one.allowed, self.graph.snapshot());
        let place = Place::of(&graph, &press);
        one.now = Some(Press {
            number,
            cause,
            place,
            asked: None,
            changes: 0,
            is_over: false,
            has_changed: false,
            is_taken_back: false,
            why_not: None,
        });
        if let Some(run) = &mut one.runs {
            run.fault = None; // of before this press
        }
        let day = Running::now().day;
        let today = Today { day, name: graph.directory.name_of_day(day) };
        let on = allowed.handed(&graph, place);
        let line = ToPlugin::Pressed { press: number, command: press.command, today, on };
        drop(graph);
        if !self.gives(name, &line) {
            if let Err(why) = self.begins(name) {
                return self.has_ended(name, why);
            }
            self.gives(name, &line);
        }
        self.plugins.needs(name, true);
    }

    /// It is through with all it was given. As nothing that it says is taken while a change waits, each of them is answered too.
    fn has_done_all(&mut self, name: &str) {
        let Some(one) = self.all.get_mut(name) else { return };
        let fault = one.runs.as_mut().and_then(|run| run.fault.take());
        let fault = fault.map(|why| Failed::Fault(short(&why)));
        let Some(now) = one.now.take() else {
            // it began by itself, and had nothing else to do
            return fault.into_iter().for_each(|why| self.tell(name, why, None));
        };
        self.plugins.needs(name, false);
        self.graph.is_over(now.cause);
        if !now.has_changed && !now.is_taken_back {
            let why = match now.why_not {
                _ if fault.is_some() => fault,
                Some(WhyNot::NotAllowed) => Some(Failed::NotAllowed),
                Some(WhyNot::Nowhere) => Some(Failed::Nowhere),
                Some(_) => Some(Failed::Refused),
                None => Some(Failed::Nothing),
            };
            why.into_iter().for_each(|why| self.tell(name, why, Some(now.cause)));
        }
        self.next_press(name);
    }
}

fn commands(entries: Vec<Entry>) -> Result<Vec<Command>, String> {
    if entries.len() > limits::ENTRIES {
        return Err(format!("{} entries: at most {}", entries.len(), limits::ENTRIES));
    }
    let is_label = |text: &str| {
        !text.trim().is_empty() && text.chars().count() <= limits::LABEL && !text.chars().any(char::is_control)
    };
    let all = entries.into_iter().map(|Entry::Command { name, label }| {
        if !is_label(&name) || !is_label(&label) {
            return Err(format!("a command needs a name and a label of 1 to {} letters", limits::LABEL));
        }
        // so he can give it a key
        if !page::can_have_keys(&format!("plugin/{name}")) {
            return Err(format!(
                "“{name}” is no name of a command: only letters, digits and -_.?!, and no digit first"
            ));
        }
        Ok(Command { name, label })
    });
    let all = all.collect::<Result<Vec<_>, _>>()?;
    let names: std::collections::BTreeSet<&str> = all.iter().map(|command| command.name.as_str()).collect();
    if names.len() < all.len() {
        return Err("two commands have one name".into());
    }
    Ok(all)
}

/// As it can stand in a sentence.
fn short(why: &str) -> String {
    let line = why.lines().next().unwrap_or_default();
    line.chars().filter(|c| !c.is_control()).take(200).collect()
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}
