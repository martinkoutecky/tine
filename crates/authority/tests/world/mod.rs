//! The authority over the real store in the simulated world.
#![allow(dead_code)] // each test takes of it what it needs
pub(crate) mod life;

use authority::{
    Add, Authority, Closed, Cursor, Expects, Given, MayChange, Message, News, PageId, Sender, Time, What, Who, Wish,
};
use page::{Day, Moment};
use rules::Run;
use sim_world::{Clock, Env};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use store::{Sizes, Store};

pub(crate) const SIZES: Sizes = Sizes { log: 4096, readers: 1, ..Sizes::USUAL };

pub(crate) struct Tine {
    pub(crate) env: Env,
    pub(crate) authority: Authority<Store>,
    pub(crate) queue: std::sync::mpsc::Sender<Message>,
    pub(crate) came: Receiver<Message>,
    pub(crate) wake: Option<Duration>,
    /// When it was woken last, and how often in that moment.
    woken: (Duration, usize),
    pub(crate) heard: Vec<(Sender, News)>,
    pub(crate) closed: Option<Closed>,
    /// Our program breaks down over each file it reads or takes in.
    pub(crate) is_broken: bool,
    /// Which days have been begun, whenever that was said.
    pub(crate) begun: Vec<Vec<Day>>,
    /// Whatever is done with the page of this name takes so long.
    pub(crate) hangs: Option<(&'static str, Duration)>,
    /// So much was looked at in the queue, while everything else waits.
    pub(crate) in_queue: rules::Looked,
    /// The time it is where the user lives, so long after the start.
    pub(crate) clock: fn(Duration) -> Moment,
}

impl Tine {
    pub(crate) fn open(env: &Env) -> Option<Self> {
        Tine::open_as(env, false, SIZES)
    }

    pub(crate) fn open_as(env: &Env, is_broken: bool, sizes: Sizes) -> Option<Self> {
        let (queue, came) = channel();
        let (graph, drawers) = (Path::new("/graph"), Path::new("/home/drawers"));
        let open = || store::open_in(env.clone(), graph, drawers, false, queue.clone(), sizes);
        let (store, opened) = open().or_else(|_| open()).ok()?;
        let (authority, out) = Authority::new(store, opened, time(env));
        let (env, heard) = (env.clone(), vec![]);
        let mut tine = Tine {
            env,
            authority,
            queue,
            came,
            wake: None,
            woken: (Duration::ZERO, 0),
            heard,
            closed: None,
            is_broken,
            begun: vec![],
            hangs: None,
            in_queue: rules::Looked::default(),
            clock: nine,
        };
        tine.carries_out(out);
        Some(tine)
    }

    pub(crate) fn carries_out(&mut self, out: authority::Out) {
        for work in out.work {
            let (queue, is_broken) = (self.queue.clone(), self.is_broken);
            let hangs = self.hangs.filter(|(name, _)| format!("{work:?}").contains(&format!("name: {name:?}")));
            self.env.spawn(move |env| {
                env.pause();
                if let Some((_, long)) = hangs {
                    env.sleep(long);
                }
                let done = if is_broken { work.if_tine_breaks_down() } else { work.run() };
                let _ = queue.send(Message::Done(done));
            });
        }
        self.wake = out.wake;
        self.closed = out.closed;
        self.begun.extend(out.begun);
        self.heard.extend(out.news);
    }

    pub(crate) fn takes(&mut self, message: Message) {
        if let Message::Store(message) = &message {
            self.env.say(&format!("{message:?}"));
        }
        let before = rules::looked();
        let out = self.authority.take(message, self.time());
        self.in_queue = self.in_queue.and(rules::looked().since(before));
        self.carries_out(out);
    }

    fn time(&self) -> Time {
        let since_start = self.env.elapsed();
        Time { since_start, moment: (self.clock)(since_start) }
    }

    pub(crate) fn until(&mut self, is_so: impl Fn(&Self) -> bool) {
        while !is_so(self) {
            if let Some(message) = self.soon() {
                self.takes(message);
            }
        }
    }

    /// What comes next, not taken yet.
    pub(crate) fn next(&mut self) -> Message {
        loop {
            if let Some(message) = self.soon() {
                return message;
            }
        }
    }

    /// The next message, or a moment later none.
    fn soon(&mut self) -> Option<Message> {
        let now = time(&self.env).since_start;
        if let Ok(message) = self.came.try_recv() {
            return Some(message);
        }
        if self.wake.is_some_and(|wake| wake <= now) {
            self.woken = (now, if self.woken.0 == now { self.woken.1 + 1 } else { 0 });
            assert!(self.woken.1 < 200, "woken again and again, and nothing comes of it");
            return Some(Message::Tick);
        }
        let step = Duration::from_millis(20);
        self.env.sleep(self.wake.map_or(step, |wake| step.min(wake - now)));
        None
    }

    pub(crate) fn page(&self) -> Option<PageId> {
        let snapshot = self.authority.snapshot();
        snapshot.pages.iter().find(|p| p.name == "a").map(|p| p.id).filter(|_| !snapshot.reading)
    }

    pub(crate) fn asks_for(&mut self, word: &str) -> Sender {
        let page = self.page().expect("it was read");
        self.asks(What::Add(Add { page, place: None, text: format!("- {word}"), author: None, sent: None }))
    }

    /// With ticket 1, as a sender of its own.
    pub(crate) fn asks(&mut self, what: What) -> Sender {
        self.asks_as(Who::Agent, what)
    }

    pub(crate) fn asks_as(&mut self, from: Who, what: What) -> Sender {
        let hello = self.authority.connect_command();
        let stamps = Run::none_of(hello.writer);
        let given = Given {
            time: time(&self.env).moment,
            stamps,
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        let wish =
            Wish { what, given, from, because_of: None, expects: Expects::Nothing, may_change: MayChange::Everything };
        self.takes(Message::AskFor { sender: hello.sender, ticket: 1, wish });
        hello.sender
    }
}

pub(crate) fn time(env: &Env) -> Time {
    Time { since_start: env.elapsed(), moment: nine(env.elapsed()) }
}

fn nine(_: Duration) -> Moment {
    Moment { day: Day::new(2026, 3, 2).unwrap(), hour: 9, minute: 0, second: 0 }
}
