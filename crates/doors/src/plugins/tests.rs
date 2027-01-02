//! The door over the real authority. A plugin's program is a closure here, in a thread of its own; `app` runs the same lines in a web
//! view (tests/app/thread/test_plugin_door.py).
#![allow(clippy::disallowed_methods, clippy::disallowed_types)] // the files of a graph, and lines that no type of ours would make
use super::door::{Door, Failed, Shown, SwitchedOn, Tells};
use super::{Allowed, Engine, Plugins, Reach, Runs, Said, Says, TheEngine, Why, limits};
use authority::{
    Answers, Connection, Expects, News, OfCore, Page, Press, Reason, Running, Sender, UndoWhich, What, Who,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// So long a test waits for what must come.
const LONG: Duration = Duration::from_secs(30);
const TEXT: &str = "- DONE first\n- second\n- third\n";

type Program = Arc<dyn Fn(&Host) + Send + Sync>;

#[derive(Default)]
struct Closures(Mutex<HashMap<String, Program>>, AtomicUsize);

/// What a program has in its hands.
struct Host {
    says: Says,
    lines: Receiver<String>,
}
struct Ends(mpsc::Sender<String>);

impl Engine for Closures {
    fn start(&self, program: &str, says: Says) -> Box<dyn Runs> {
        self.1.fetch_add(1, Relaxed);
        let program = self.0.lock().unwrap()[program].clone();
        let (to, lines) = mpsc::channel();
        std::thread::spawn(move || program(&Host { says, lines }));
        Box::new(Ends(to))
    }
}
impl Runs for Ends {
    fn hears(&self, line: &str) {
        let _ = self.0.send(line.to_owned());
    }
}

impl Host {
    /// `false`: it has been ended.
    fn says(&self, line: impl ToString) -> bool {
        self.says.send(Said::Line(line.to_string())).is_ok()
    }
    fn is_through(&self) {
        let _ = self.says.send(Said::DoneWith);
    }
    fn ends(&self, why: Why) {
        let _ = self.says.send(Said::Ended(why));
    }
    fn next(&self) -> Option<Value> {
        Some(serde_json::from_str(&self.lines.recv().ok()?).unwrap())
    }
    /// Until somebody ends it.
    fn loops(&self) {
        while self.lines.recv().is_ok() {}
    }
    /// As `await change(…)` in the middle of a handler.
    fn changes(&self, press: &Value, what: &Value) -> Option<Value> {
        self.says(json!({ "Change": { "number": 7, "press": press["press"], "what": what, "seen": null } }));
        self.hears_back()
    }
    fn hears_back(&self) -> Option<Value> {
        let answer = self.next();
        self.is_through();
        answer
    }
}

/// Adds the command `go`, and does this whenever that is chosen.
fn at_a_press(does: impl Fn(&Host, &Value) + Send + Sync + 'static) -> Program {
    Arc::new(move |host| {
        host.says(json!({ "Adds": [{ "Command": { "name": "go", "label": "Go" } }] }));
        host.is_through();
        while let Some(line) = host.next() {
            if line["Pressed"].is_object() {
                does(host, &line["Pressed"]);
            }
            host.is_through();
        }
    })
}

/// A property of the block for which it was chosen.
fn sets(press: &Value, name: &str, value: &str) -> Value {
    json!({ "SetProperty": { "page": press["on"]["page"], "block": press["on"]["block"], "name": name, "value": value } })
}
fn adds(page: &Value, text: &str) -> Value {
    json!({ "Add": { "page": page, "under": null, "after": null, "text": text } })
}

/// The first plugin of all: "Note the date it was done".
fn notes_the_date() -> Program {
    at_a_press(|host, press| {
        if press["on"]["says"]["text"].as_str().is_some_and(|text| text.starts_with("DONE")) {
            let day = format!("[[{}]]", press["today"]["name"].as_str().unwrap());
            host.changes(press, &sets(press, "finished", &day));
        }
    })
}

struct Graph {
    graph: Running,
    door: Option<Door>,
    engine: Arc<Closures>,
    told: Receiver<Tells>,
    /// He, at his window.
    he: Connection,
    wishes: u64,
    shown: Vec<Shown>,
    failed: Vec<(String, Failed)>,
    /// So often the windows were told what the plugins add.
    often: usize,
}

const ALL: Allowed = Allowed { reads: Reach::All, changes: Reach::All };
const BLOCK: Allowed = Allowed { reads: Reach::Block, changes: Reach::Block };

impl Graph {
    fn new() -> Self {
        Self::whose_plugins_have(LONG)
    }
    fn whose_plugins_have(time: Duration) -> Self {
        let folder = std::env::temp_dir().join(format!("tine-plugins-{}", store::outside::new_id()));
        for made in ["graph/pages", "graph/journals", "graph/logseq", "drawers"] {
            std::fs::create_dir_all(folder.join(made)).unwrap();
        }
        std::fs::write(folder.join("graph/pages/a.md"), TEXT).unwrap();
        std::fs::write(folder.join("graph/pages/b.md"), "- other\n").unwrap();
        let graph = Running::open(&folder.join("graph"), &folder.join("drawers"), false).unwrap();
        let engine = Arc::new(Closures::default());
        let of_all = TheEngine::default();
        assert!(of_all.set(engine.clone()).is_ok());
        let (tell, told) = mpsc::channel();
        let (tell, plugins) = (Mutex::new(tell), Arc::new(Plugins::of_a_graph(of_all)));
        let tells = move |tells| drop(tell.lock().unwrap().send(tells));
        let mut door = Door::of(plugins, graph.clone(), tells);
        door.time = time;
        let he = graph.connect();
        let mut all =
            Graph { graph, door: Some(door), engine, told, he, wishes: 0, shown: vec![], failed: vec![], often: 0 };
        all.until(|all| all.page("a").is_some() && all.page("b").is_some());
        all
    }

    fn door(&self) -> &Door {
        self.door.as_ref().unwrap()
    }
    fn page(&self, name: &str) -> Option<Arc<Page>> {
        let now = self.graph.snapshot();
        let page::Answer::Is(Some(page)) = now.directory.page_named(name) else { return None };
        now.pages.get(page).cloned()
    }
    fn says(&self, name: &str) -> String {
        self.graph.as_file(&self.page(name).unwrap()).unwrap()
    }
    #[track_caller]
    fn until(&mut self, is_so: impl Fn(&Self) -> bool) {
        let end = Instant::now() + LONG;
        loop {
            for tells in self.told.try_iter() {
                match tells {
                    Tells::Shown(now) => (self.shown, self.often) = (now, self.often + 1),
                    Tells::Failed { of, why, .. } => self.failed.push((of, why)),
                }
            }
            if is_so(self) {
                return;
            }
            assert!(Instant::now() < end, "it never came; {:?}, {:?}", self.failed, self.says("a"));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn switch_on(&mut self, name: &str, allowed: Allowed, program: Program) {
        self.engine.0.lock().unwrap().insert(name.into(), program);
        self.door().switch_on(SwitchedOn { name: name.into(), program: name.into(), allowed });
        self.until(|all| all.sender(name).is_some());
    }
    fn sender(&self, name: &str) -> Option<Sender> {
        self.shown.iter().find(|one| one.name == name).map(|one| one.sender)
    }

    fn wishes(&mut self, what: What) -> u64 {
        self.wishes += 1;
        let wish = self.he.wish(what, Who::Me, Expects::Nothing);
        self.graph.submit(self.he.hello.sender, self.wishes, wish);
        self.wishes
    }
    /// In this block of page `a`; `None`: for the page.
    fn presses(&mut self, name: &str, block: Option<usize>) -> u64 {
        let (plugin, page) = (self.sender(name).unwrap(), self.page("a").unwrap());
        let block = block.map(|n| page.blocks().nth(n).unwrap().id);
        let press = Press { plugin, command: "go".into(), page: Some(page.id), block };
        self.wishes(What::OfCore(OfCore::Press(press)))
    }
    /// What became of his wish.
    fn answer(&self, number: u64) -> Result<(), Reason> {
        let its = Answers::Wish { sender: self.he.hello.sender, number };
        loop {
            match self.he.news.recv_timeout(LONG).expect("an answer") {
                News::Accepted(it) if it.answers == its => return Ok(()),
                News::Refused(it) if it.answers == its => return Err(it.reason),
                _ => {}
            }
        }
    }
    fn undoes(&mut self) -> Result<(), Reason> {
        let number = self.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
        self.answer(number)
    }
    fn types(&mut self, text: &str) -> Result<(), Reason> {
        let page = self.page("b").unwrap().id;
        let what = authority::Add { page, place: None, text: format!("- {text}"), author: None, sent: None };
        let number = self.wishes(What::Add(what));
        self.answer(number)
    }
    fn has_failed(&mut self, name: &str, why: &Failed) {
        self.until(|all| all.failed.contains(&(name.into(), why.clone())));
    }
}

// ---- What he gets

#[test]
fn a_press_and_its_change_are_one_step() {
    let mut all = Graph::new();
    all.switch_on("dates", BLOCK, notes_the_date());
    let press = all.presses("dates", Some(0));
    all.answer(press).unwrap();
    all.until(|all| all.says("a").starts_with("- DONE first\n  finished:: [["));
    all.undoes().unwrap();
    assert_eq!(all.says("a"), TEXT);
    assert_eq!(all.failed, []);
}

#[test]
fn each_of_several_presses_is_a_step_of_its_own() {
    let mut all = Graph::new();
    let program = at_a_press(|host, press| {
        for n in 0..3 {
            host.changes(press, &sets(press, &format!("p{n}"), "x")).unwrap();
        }
    });
    all.switch_on("three", BLOCK, program);
    all.presses("three", Some(0));
    all.presses("three", Some(1));
    all.until(|all| all.says("a").matches("p2:: x").count() == 2);
    all.undoes().unwrap();
    assert_eq!(all.says("a"), "- DONE first\n  p0:: x\n  p1:: x\n  p2:: x\n- second\n- third\n");
    all.undoes().unwrap();
    assert_eq!(all.says("a"), TEXT);
}

#[test]
fn if_nothing_comes_of_it_he_is_told_why() {
    let mut all = Graph::new();
    all.switch_on("dates", BLOCK, notes_the_date());
    let press = all.presses("dates", Some(1));
    all.has_failed("dates", &Failed::Nothing);
    all.answer(press).unwrap();
    all.switch_on("falls", BLOCK, {
        at_a_press(|host, _| drop(host.says.send(Said::Fault("Error: x\nat line 1".into()))))
    });
    all.presses("falls", Some(1));
    all.has_failed("falls", &Failed::Fault("Error: x".into()));
    all.switch_on("same", BLOCK, at_a_press(|host, press| drop(host.changes(press, &sets(press, "no name", "x")))));
    all.presses("same", Some(1));
    all.has_failed("same", &Failed::Refused);
    all.presses("same", None);
    all.has_failed("same", &Failed::Nowhere);
    assert!(all.undoes().is_err(), "none of it is a step");
}

#[test]
fn who_has_no_plugin_has_no_thread() {
    let all = Graph::new();
    let door = all.door();
    door.runs_now();
    door.switch_off("none");
    assert!(!door.has_a_thread());
    door.ends();
    assert!(!door.has_a_thread() && all.engine.1.load(Relaxed) == 0);
}

// ---- What it may

#[test]
fn it_reads_and_changes_what_it_may() {
    let all_of = [Reach::Nothing, Reach::Block, Reach::Page, Reach::All];
    for reach in all_of {
        let mut all = Graph::new();
        let (tell, told) = mpsc::channel();
        let (b, tell) = (serde_json::to_value(all.page("b").unwrap().id).unwrap(), Mutex::new(tell));
        let program = at_a_press(move |host, press| {
            let on = &press["on"];
            let read = [!on["says"].is_null(), !on["whole"].is_null()];
            let may = [&sets(press, "p", "x"), &adds(&on["page"], "- new"), &adds(&b, "- new")]
                .map(|what| host.changes(press, what).unwrap());
            tell.lock().unwrap().send((read, may)).unwrap();
        });
        all.switch_on("tries", Allowed { reads: reach, changes: reach }, program);
        all.presses("tries", Some(1));
        let (read, may) = told.recv_timeout(LONG).unwrap();
        assert_eq!(read, [reach >= Reach::Block, reach >= Reach::Page], "{reach:?}");
        for (may, least) in may.iter().zip([Reach::Block, Reach::Page, Reach::All]) {
            let refused = json!({ "Refused": { "number": 7, "why": "NotAllowed" } });
            let done = json!({ "Done": { "number": 7 } });
            assert_eq!(*may, if reach >= least { done } else { refused }, "{reach:?}, {least:?}");
        }
        assert_eq!(all.says("b").contains("new"), reach == Reach::All);
        if reach == Reach::Nothing {
            all.has_failed("tries", &Failed::NotAllowed);
            assert_eq!(all.says("a"), TEXT);
        }
    }
}

// ---- Foreign text

#[test]
fn what_makes_no_sense_changes_nothing_and_harms_nothing() {
    let mut all = Graph::new();
    let program = at_a_press(|host, press| {
        let good =
            json!({ "Change": { "number": 1, "press": press["press"], "what": sets(press, "p", "x"), "seen": null } });
        let gone = json!({ "Change": { "number": 1, "press": 99, "what": sets(press, "p", "gone"), "seen": null } });
        let mut more = good.clone();
        more["Change"]["who"] = json!("User");
        let many: Vec<Value> =
            (0..=limits::ENTRIES).map(|n| json!({ "Command": { "name": n.to_string(), "label": "x" } })).collect();
        for line in ["", "{", "null", "[1]", "{\"Ask\":{}}", "\u{0}", "{\"Change\":{\"number\":-1}}"] {
            host.says(line);
        }
        host.says("[".repeat(100_000));
        host.says(json!({ "Adds": many }));
        host.says(json!({ "Adds": [{ "Command": { "name": "go", "label": " " } }] }));
        let same = json!({ "Command": { "name": "go", "label": "x" } });
        host.says(json!({ "Adds": [same, same] }));
        host.says(gone);
        host.says(more);
        let long = host.changes(press, &adds(&press["on"]["page"], &"x".repeat(limits::CHANGE + 1)));
        assert_eq!(long.unwrap()["Refused"]["why"], "TooLong");
        let own = host.changes(press, &sets(press, "id", "x"));
        assert_eq!(own.unwrap()["Refused"]["why"], "NoName");
        let mut old = good.clone();
        old["Change"]["seen"] = json!({ "block": press["on"]["block"], "print": 1 });
        host.says(old);
        assert_eq!(host.hears_back().unwrap()["Refused"]["why"], "ChangedSince");
        host.says(good);
        assert_eq!(host.hears_back().unwrap(), json!({ "Done": { "number": 1 } }));
    });
    all.switch_on("talks", ALL, program);
    all.presses("talks", Some(1));
    all.until(|all| all.says("a") == "- DONE first\n- second\n  p:: x\n- third\n");
    assert_eq!((all.often, all.failed.len()), (1, 0));
}

/// He goes on, and so does another plugin, however long it lasts.
#[test]
fn a_flood_without_end_holds_up_nobody() {
    let mut all = Graph::new();
    let is_over = Arc::new(AtomicBool::new(false));
    let over = is_over.clone();
    let list = |label: &str| json!({ "Adds": [{ "Command": { "name": "go", "label": label } }] });
    let program = at_a_press(move |host, _| {
        while !over.load(Relaxed) && host.says("no line") && host.says(list("on the way")) {}
        host.says(list("through"));
    });
    all.switch_on("floods", ALL, program);
    all.switch_on("dates", BLOCK, notes_the_date());
    all.presses("floods", Some(1));
    for n in 0..20 {
        all.types(&format!("letter {n}")).unwrap();
    }
    all.presses("dates", Some(0));
    all.until(|all| all.says("a").contains("finished:: [["));
    is_over.store(true, Relaxed);
    all.until(|all| all.shown.iter().any(|one| one.commands[0].label == "through"));
    assert_eq!(all.often, 3, "the windows hear of it when it is through");
}

#[test]
fn a_press_without_end_has_one() {
    let mut all = Graph::new();
    let (tell, told) = mpsc::channel();
    let tell = Mutex::new(tell);
    let program = at_a_press(move |host, press| {
        let mut all = 0;
        loop {
            match host.changes(press, &sets(press, "p", "x")) {
                Some(answer) if answer["Done"].is_object() => all += 1,
                other => return tell.lock().unwrap().send((all, other)).unwrap(),
            }
        }
    });
    all.switch_on("goes on", BLOCK, program);
    all.presses("goes on", Some(1));
    all.types("meanwhile").unwrap();
    let (changes, over) = told.recv_timeout(LONG * 4).unwrap();
    assert_eq!((changes, &over.unwrap()["Over"]["why"]), (limits::CHANGES, &json!("TooMuch")));
}

// ---- Undo, ends

#[test]
fn undo_before_the_change_calls_it_off() {
    let mut all = Graph::new();
    let (go, goes) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel();
    let (goes, tell) = (Mutex::new(goes), Mutex::new(tell));
    let program = at_a_press(move |host, press| {
        if goes.lock().unwrap().recv().is_ok() {
            let over = host.hears_back().unwrap();
            host.says(json!({ "Change": { "number": 7, "press": press["press"], "what": sets(press, "p", "x"), "seen": null } }));
            tell.lock().unwrap().send(over).unwrap();
        }
    });
    all.switch_on("slow", BLOCK, program);
    let first = all.presses("slow", Some(1));
    let second = all.presses("slow", Some(0));
    all.undoes().unwrap();
    all.undoes().unwrap();
    go.send(()).unwrap();
    assert_eq!(told.recv_timeout(LONG).unwrap()["Over"]["why"], "TakenBack");
    assert!(all.types("x").is_ok());
    assert!(first < second && all.says("a") == TEXT);
    drop(go);
    // the plugin is free, and nobody is told that nothing came of what he took back himself
    all.presses("slow", Some(0));
    all.has_failed("slow", &Failed::Nothing);
    assert_eq!(all.failed.len(), 1);
}

#[test]
fn one_that_never_comes_to_an_end_is_ended_and_begins_anew() {
    let mut all = Graph::whose_plugins_have(Duration::from_millis(300));
    let has_looped = Arc::new(AtomicBool::new(false));
    let program = at_a_press(move |host, press| {
        host.changes(press, &sets(press, "p", "x"));
        if !has_looped.swap(true, Relaxed) {
            host.loops();
        }
    });
    all.switch_on("loops", BLOCK, program);
    let press = all.presses("loops", Some(1));
    let waits = all.presses("loops", Some(2));
    all.has_failed("loops", &Failed::Slow);
    all.answer(press).unwrap();
    all.answer(waits).unwrap();
    assert_eq!(all.says("a"), "- DONE first\n- second\n  p:: x\n- third\n", "what it did stays, as a step");
    all.undoes().unwrap();
    assert_eq!(all.says("a"), TEXT);
    all.presses("loops", Some(0));
    all.until(|all| all.says("a").contains("first\n  p:: x"));
}

#[test]
fn ended_in_the_middle_it_leaves_whole_acts_and_no_press() {
    for why in [Why::Died, Why::Ate, Why::NotBegun("x".into())] {
        let mut all = Graph::new();
        let ends = why.clone();
        let program = at_a_press(move |host, press| {
            host.changes(press, &sets(press, "p", "x"));
            host.says(json!({ "Change": { "number": 8, "press": press["press"], "what": sets(press, "q", "x"), "seen": null } }));
            host.ends(ends.clone());
            host.loops();
        });
        all.switch_on("ends", BLOCK, program);
        all.presses("ends", Some(0));
        let waits = all.presses("ends", Some(1));
        let told = match &why {
            Why::Died => Failed::Died,
            Why::Ate => Failed::Ate,
            _ => Failed::NotBegun("x".into()),
        };
        all.has_failed("ends", &told);
        all.answer(waits).unwrap();
        assert_eq!(all.says("a"), "- DONE first\n  p:: x\n  q:: x\n- second\n- third\n");
        all.undoes().unwrap();
        assert!(all.says("a") == TEXT && all.undoes().is_err(), "one step, and nothing waits");
        if why == Why::Ate {
            all.until(|all| all.sender("ends").is_none());
            all.switch_on("ends", BLOCK, notes_the_date());
            all.presses("ends", Some(0));
            all.until(|all| all.says("a").contains("finished::"));
        }
    }
}

#[test]
fn a_press_begins_one_that_rests() {
    let mut all = Graph::new();
    all.switch_on("dates", BLOCK, notes_the_date());
    all.door().plugins.end("dates");
    all.presses("dates", Some(0));
    all.until(|all| all.says("a").contains("finished:: [["));
    assert_eq!(all.engine.1.load(Relaxed), 2);
}

#[test]
fn switched_off_in_the_middle_it_does_nothing_more() {
    let mut all = Graph::new();
    let (tell, told) = mpsc::channel();
    let tell = Mutex::new(tell);
    let program = at_a_press(move |host, _| {
        tell.lock().unwrap().send(()).unwrap();
        host.loops();
    });
    all.switch_on("loops", BLOCK, program);
    let press = all.presses("loops", Some(0));
    told.recv_timeout(LONG).unwrap();
    all.door().switch_off("loops");
    all.until(|all| all.shown.is_empty());
    assert!(all.answer(press).is_err());
    assert!(all.undoes().is_err() && all.says("a") == TEXT);
    assert_eq!(all.failed, []);
}

#[test]
fn the_graph_closes_over_one_that_loops_and_one_that_floods() {
    let mut all = Graph::new();
    all.switch_on("loops", ALL, at_a_press(|host, _| host.loops()));
    all.switch_on(
        "floods",
        ALL,
        at_a_press(|host, press| while host.changes(press, &sets(press, "p", "x")).is_some() {}),
    );
    all.presses("loops", Some(0));
    all.presses("floods", Some(1));
    all.until(|all| all.says("a").contains("p:: x"));
    let began = Instant::now();
    all.door().pause();
    assert!(all.graph.before_the_end(LONG).is_saved(), "nothing changes any more");
    all.door().ends();
    assert!(all.graph.close(Duration::from_secs(2)) == authority::Closed::Saved);
    assert!(began.elapsed() < LONG, "{:?}", began.elapsed());
}

/// He has closed the last window, was asked, and goes back.
#[test]
fn after_a_pause_the_next_press_begins_it() {
    let mut all = Graph::new();
    all.switch_on("dates", BLOCK, notes_the_date());
    all.door().pause();
    all.presses("dates", Some(0));
    all.until(|all| all.says("a").contains("finished:: [["));
    assert_eq!((all.engine.1.load(Relaxed), all.failed.len()), (2, 0));
}
